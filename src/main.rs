mod catalog;
mod config;
mod db;
mod drops;
mod grid;
mod handlers;
mod handlers_admin_ext;
mod handlers_player;
mod i18n;
mod i18n_data;
mod icons;
mod launcher_api;
mod live_map;
mod openmu;
mod pg;
mod redeem;
mod security;
mod settings_page;
mod snapshots;
mod stats;
mod views;
mod views_admin_ext;
mod views_player;

use axum::http::header;
use axum::http::HeaderValue;
use axum::routing::{get, post};
use axum::Router;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tower_http::compression::CompressionLayer;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use crate::catalog::CatalogCache;
use crate::config::Config;
use crate::db::Db;
use crate::handlers::AppState;
use crate::live_map::LiveMapService;
use crate::openmu::OpenMuClient;
use crate::pg::OpenMuPg;
use crate::security::{CaptchaStore, RateLimiter};
use crate::snapshots::SnapshotCoordinator;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,tower_http=info")),
        )
        .init();

    let cfg = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("配置错误：{e}");
            std::process::exit(1);
        }
    };

    let db = match Db::open(&cfg.database_path).await {
        Ok(d) => d,
        Err(e) => {
            tracing::error!("数据库初始化失败：{e}");
            std::process::exit(1);
        }
    };

    let openmu = match OpenMuClient::new(&cfg) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("OpenMU 客户端初始化失败：{e}");
            std::process::exit(1);
        }
    };

    let pg = match cfg.openmu_pg_url.as_deref() {
        Some(url) => match OpenMuPg::connect_lazy(url) {
            Ok(p) => Some(p),
            Err(e) => {
                tracing::error!("OpenMU PostgreSQL 连接池初始化失败：{e}");
                None
            }
        },
        None => None,
    };

    let listen_addr = cfg.listen_addr;
    tracing::info!(
        "OpenMU 玩家门户启动中：监听 {listen_addr}，对接 {}，余额密钥={}，运维密钥={}，数据库直连={}",
        cfg.openmu_api_base,
        if openmu.has_cashshop_balance_key() { "已启用" } else { "未配置" },
        if openmu.has_operator_key() { "已启用" } else { "未配置" },
        if pg.is_some() { "已启用" } else { "未配置" }
    );

    let state = Arc::new(AppState {
        cfg,
        db,
        openmu,
        pg,
        catalog: CatalogCache::new(),
        snapshots: SnapshotCoordinator::new(),
        live_map: LiveMapService::new(),
        limiter: RateLimiter::new(),
        captcha: CaptchaStore::default(),
        account_cache: Mutex::new(HashMap::new()),
        generated_cache: Mutex::new(HashMap::new()),
        launcher_cache: Mutex::new(None),
        settings_cache: Mutex::new(None),
    });

    // 启动后台任务：首次同步 OpenMU 动态道具/职业/转生目录 + 每 60 分钟采集一次角色周期收益快照
    if state.pg.is_some() {
        let bg_state = Arc::clone(&state);
        tokio::spawn(async move {
            if let Some(ref pg) = bg_state.pg {
                match bg_state.catalog.refresh_from_pg(pg).await {
                    Ok(cat) => tracing::info!(
                        "OpenMU 目录初始同步完成：{} 道具 / {} 职业 / {} 地图",
                        cat.items.len(),
                        cat.classes_by_id.len(),
                        cat.maps.len()
                    ),
                    Err(e) => tracing::warn!("OpenMU 目录初始同步失败（可在后台手动重试）：{e}"),
                }
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(3600));
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    ticker.tick().await;
                    SnapshotCoordinator::collect_recent_once(&bg_state.db, pg).await;
                }
            }
        });
    }

    let app = Router::new()
        // 静态资源与健康检查
        .route("/healthz", get(handlers::healthz))
        .route("/static/style.css", get(handlers::static_css))
        .route("/static/app.js", get(handlers::static_js))
        .route("/static/drops.js", get(drops::drops_js_get))
        .route("/static/drops_data.json", get(drops::drops_data_get))
        .route("/static/settings.js", get(settings_page::settings_js_get))
        .route("/api/settings/current", get(settings_page::settings_data_get))
        .route("/captcha.json", get(handlers::captcha_json))
        // 启动器公开 JSON API（零 API 密钥，登录免验证码，注册保留验证码）
        .route("/api/launcher/bootstrap", get(launcher_api::bootstrap_get))
        .route("/api/launcher/captcha", get(launcher_api::captcha_get))
        .route("/api/launcher/login", post(launcher_api::login_post))
        .route("/api/launcher/register", post(launcher_api::register_post))
        .route("/api/launcher/manifest", get(launcher_api::manifest_get))
        .route("/api/launcher/files/{*path}", get(launcher_api::file_get))
        // 玩家前台
        .route("/", get(handlers::home))
        .route("/register", get(handlers::register_get).post(handlers::register_post))
        .route("/login", get(handlers::login_get).post(handlers::login_post))
        .route("/logout", post(handlers::logout_post))
        .route("/account", get(handlers::account_get))
        .route("/account/password", post(handlers::account_password_post))
        .route("/account/characters/{name}", get(handlers_player::character_workbench_get))
        .route("/account/characters/{name}/reset-stats", post(handlers_player::character_reset_stats_post))
        .route("/account/characters/{name}/add-stats", post(handlers_player::character_add_stats_post))
        .route("/account/characters/{name}/presets/save", post(handlers_player::character_preset_save_post))
        .route("/account/characters/{name}/presets/{id}/apply", post(handlers_player::character_preset_apply_post))
        .route("/account/characters/{name}/presets/{id}/delete", post(handlers_player::character_preset_delete_post))
        .route("/account/characters/{name}/rename", post(handlers_player::character_rename_post))
        .route("/account/characters/{name}/unstuck", post(handlers_player::character_unstuck_post))
        .route("/account/characters/{name}/clear-pk", post(handlers_player::character_clear_pk_post))
        .route("/redeem", get(handlers::redeem_get).post(handlers::redeem_post))
        .route("/api/redeem/preview", post(handlers_player::api_redeem_preview))
        .route("/api/redeem/confirm", post(handlers_player::api_redeem_confirm))
        .route("/ranking", get(handlers::ranking_get))
        .route("/characters/{name}", get(handlers::character_get))
        .route("/events", get(handlers::events_get))
        .route("/drops", get(drops::drops_page_get))
        .route("/settings", get(settings_page::settings_page_get))
        // 管理后台登录 / 退出
        .route("/admin/login", get(handlers::admin_login_get).post(handlers::admin_login_post))
        .route("/admin/logout", post(handlers::admin_logout_post))
        // 1. 数据总览
        .route("/admin", get(handlers::admin_overview_get))
        // 2. 兑换码管理与多物品礼包生成
        .route("/admin/codes", get(handlers::admin_codes_get))
        .route("/admin/codes/generate", post(handlers::admin_generate_codes_post))
        .route("/admin/codes/generate-bundle", post(handlers_admin_ext::admin_codes_generate_bundle_post))
        .route("/admin/codes/batch", post(handlers::admin_batch_codes_post))
        .route("/admin/codes/export", get(handlers::admin_export_csv_get))
        .route("/admin/codes/export-txt", get(handlers::admin_export_txt_get))
        .route("/admin/codes/{id}/disable", post(handlers::admin_disable_code_post))
        .route("/admin/codes/{id}/enable", post(handlers::admin_enable_code_post))
        .route("/admin/codes/{id}/delete", post(handlers::admin_delete_code_post))
        // 2b. B1 礼包模板库 & 目录 AJAX API
        .route("/admin/templates", get(handlers_admin_ext::admin_templates_get))
        .route("/admin/templates/save", post(handlers_admin_ext::admin_templates_save_post))
        .route("/admin/templates/{id}/delete", post(handlers_admin_ext::admin_templates_delete_post))
        .route("/admin/api/catalog/items", get(handlers_admin_ext::admin_api_catalog_items))
        .route("/admin/api/catalog/item/{id}", get(handlers_admin_ext::admin_api_catalog_item_detail))
        .route("/admin/api/accounts/{login}/characters", get(handlers_admin_ext::admin_api_account_characters))
        // 3. 核销与发放日志
        .route("/admin/logs", get(handlers::admin_logs_get))
        .route("/admin/logs/export", get(handlers::admin_export_logs_csv_get))
        .route("/admin/logs/{id}/retry", post(handlers::admin_retry_log_post))
        // 4. 资产发放与查询（含 B2 GM 直发道具）
        .route("/admin/grants", get(handlers::admin_grants_get))
        .route("/admin/grant", post(handlers::admin_manual_grant_post))
        .route("/admin/grant-bundle", post(handlers_admin_ext::admin_grant_bundle_post))
        // 4b. 各地图在线玩家实时监控 & B3 目录汉化
        .route("/admin/live-map", get(handlers_admin_ext::admin_live_map_get))
        .route("/admin/api/live-map", get(handlers_admin_ext::admin_api_live_map_get))
        .route("/admin/catalog", get(handlers_admin_ext::admin_catalog_get))
        .route("/admin/catalog/refresh", post(handlers_admin_ext::admin_catalog_refresh_post))
        .route("/admin/catalog/override", post(handlers_admin_ext::admin_catalog_override_post))
        .route("/admin/catalog/override/{id}/delete", post(handlers_admin_ext::admin_catalog_override_delete_post))
        // 5. 账号与角色深度管理（需 OPENMU_PG_URL）
        .route("/admin/accounts", get(handlers::admin_accounts_get))
        .route("/admin/accounts/batch", post(handlers::admin_accounts_batch_post))
        .route("/admin/accounts/{login}", get(handlers::admin_account_detail_get))
        .route("/admin/accounts/{login}/update", post(handlers::admin_account_update_post))
        .route("/admin/accounts/{login}/disconnect", post(handlers::admin_account_disconnect_post))
        .route("/admin/accounts/{login}/reset-password", post(handlers::admin_account_reset_pwd_post))
        .route("/admin/accounts/{login}/delete", post(handlers::admin_account_delete_post))
        .route("/admin/characters/{id}", get(handlers::admin_character_edit_get))
        .route("/admin/characters/{id}/update", post(handlers::admin_character_update_post))
        .route("/admin/characters/{id}/clear-pk", post(handlers::admin_character_clear_pk_post))
        .route("/admin/characters/{id}/move-lorencia", post(handlers::admin_character_move_lorencia_post))
        .route("/admin/characters/{id}/delete", post(handlers::admin_character_delete_post))
        .route("/admin/guilds/{id}/disband", post(handlers::admin_guild_disband_post))
        // 6. 玩家与实时运维
        .route("/admin/players", get(handlers::admin_players_get))
        .route("/admin/players/broadcast", post(handlers::admin_broadcast_post))
        .route("/admin/players/state", post(handlers::admin_player_state_post))
        .route("/admin/players/reset-password", post(handlers::admin_player_reset_pwd_post))
        // 6. 公告与站点设置
        .route("/admin/announcements", get(handlers::admin_announcements_get))
        .route("/admin/announcements/create", post(handlers::admin_announcement_create_post))
        .route("/admin/announcements/{id}/update", post(handlers::admin_announcement_update_post))
        .route("/admin/announcements/{id}/delete", post(handlers::admin_announcement_delete_post))
        .route("/admin/settings", post(handlers::admin_settings_post))
        // 7. 操作审计日志
        .route("/admin/audit", get(handlers::admin_audit_get))
        .with_state(state)
        .layer(CompressionLayer::new())
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("strict-origin-when-cross-origin"),
        ))
        .layer(TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(listen_addr)
        .await
        .expect("绑定监听地址失败");

    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("HTTP 服务异常退出");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        let _ = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("register SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("收到停止信号，正在优雅关闭门户服务…");
}
