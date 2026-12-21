use axum::extract::{ConnectInfo, Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Json;
use serde::Deserialize;
use std::net::SocketAddr;
use std::sync::Arc;
use uuid::Uuid;

use crate::db::CreateBundleBatchParams;
use crate::handlers::{
    client_ip, get_admin_session, make_admin_ctx, redirect_with_msg, AppState, CsrfForm,
    FlashQuery,
};
use crate::i18n::class_name_zh;
use crate::openmu::GrantOutcome;
use crate::pg::DeliveryTarget;
use crate::redeem::{
    build_pg_item_specs, format_delivery_target_tag, merge_coin_progress, summarize_rewards_zh,
    validate_reward_entries, RewardEntry,
};
use crate::security::{constant_time_str_eq, validate_login_name};
use crate::views_admin_ext;

// === 1. Admin AJAX Catalog & Character APIs ===

#[derive(Deserialize, Default)]
pub struct CatalogSearchQuery {
    pub group: Option<i16>,
    pub q: Option<String>,
}

pub async fn admin_api_catalog_items(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<CatalogSearchQuery>,
) -> Response {
    if get_admin_session(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "未登录后台" }))).into_response();
    }
    // 若尚未同步且配置了 PG，首次按需同步一次
    if state.catalog.snapshot().items.is_empty() {
        if let Some(ref pg) = state.pg {
            let _ = state.catalog.refresh_from_pg(pg).await;
        }
    }
    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let items = catalog.search_items(q.group, q.q.as_deref().unwrap_or(""), &overrides, 60);
    (StatusCode::OK, Json(serde_json::json!({ "items": items, "total_catalog": catalog.items.len() }))).into_response()
}

pub async fn admin_api_catalog_item_detail(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id_str): Path<String>,
) -> Response {
    if get_admin_session(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "未登录后台" }))).into_response();
    }
    let Ok(id) = Uuid::parse_str(id_str.trim()) else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": "无效的道具 ID" }))).into_response();
    };
    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    match catalog.get_item_detail(id, &overrides) {
        Some(detail) => (StatusCode::OK, Json(detail)).into_response(),
        None => (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "未找到该道具定义" }))).into_response(),
    }
}

pub async fn admin_api_account_characters(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(login): Path<String>,
) -> Response {
    if get_admin_session(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "未登录后台" }))).into_response();
    }
    let Some(ref pg) = state.pg else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": "未配置 OPENMU_PG_URL", "characters": [] }))).into_response();
    };
    match pg.list_account_characters_for_player(login.trim()).await {
        Ok(list) => {
            let chars: Vec<_> = list
                .into_iter()
                .map(|c| {
                    serde_json::json!({
                        "id": c.id.to_string(),
                        "name": c.name,
                        "class_zh": class_name_zh(&c.class_name),
                        "level": c.level,
                        "resets": c.resets,
                    })
                })
                .collect();
            (StatusCode::OK, Json(serde_json::json!({ "characters": chars }))).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e, "characters": [] }))).into_response(),
    }
}

// === 2. 多物品 / 装备礼包兑换码批量生成 ===

#[derive(Deserialize)]
pub struct GenerateBundleCodesForm {
    pub csrf: String,
    pub reward_payload: String,
    pub quantity: usize,
    pub max_uses: i64,
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub expires_days: i64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub per_account_once: Option<String>,
    #[serde(default)]
    pub save_template_name: String,
}

pub async fn admin_codes_generate_bundle_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<GenerateBundleCodesForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/codes", "err", "请求校验失败。");
    }
    if form.quantity == 0 || form.quantity > 500 {
        return redirect_with_msg("/admin/codes", "err", "单次生成数量必须在 1～500 之间。");
    }
    if form.max_uses <= 0 || form.max_uses > 100_000 {
        return redirect_with_msg("/admin/codes", "err", "每码可用次数必须在 1～100000 之间。");
    }

    let entries: Vec<RewardEntry> = match serde_json::from_str(&form.reward_payload) {
        Ok(v) => v,
        Err(e) => return redirect_with_msg("/admin/codes", "err", &format!("礼包内容 JSON 无效：{e}")),
    };
    let catalog = state.catalog.snapshot();
    if let Err(e) = validate_reward_entries(&entries, &catalog) {
        return redirect_with_msg("/admin/codes", "err", &e);
    }

    let payload_norm = serde_json::to_string(&entries).unwrap_or_default();
    let mut template_id = None;
    let tpl_name = form.save_template_name.trim();
    if !tpl_name.is_empty() {
        match state
            .db
            .create_template(tpl_name, form.note.trim(), &payload_norm)
            .await
        {
            Ok(tid) => template_id = Some(tid),
            Err(e) => {
                return redirect_with_msg(
                    "/admin/codes",
                    "err",
                    &format!("保存模板「{tpl_name}」失败（未生成兑换码，请更换模板名或留空）：{e}"),
                );
            }
        }
    }

    let (coin_type, amount, reward_kind) = if entries.len() == 1 {
        match &entries[0] {
            RewardEntry::Coin { coin_type, amount } => {
                (coin_type.clone(), *amount as i64, "coin".to_string())
            }
            RewardEntry::Zen { amount } => ("Zen".to_string(), *amount as i64, "bundle".to_string()),
            RewardEntry::Item { .. } => ("Item".to_string(), 0, "bundle".to_string()),
        }
    } else {
        ("Bundle".to_string(), 0, "bundle".to_string())
    };

    let prefix: String = form
        .prefix
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(10)
        .collect::<String>()
        .to_ascii_uppercase();
    let note = form.note.trim().chars().take(100).collect::<String>();

    let params = CreateBundleBatchParams {
        reward_kind,
        coin_type,
        amount,
        reward_payload: payload_norm,
        template_id,
        quantity: form.quantity,
        max_uses: form.max_uses,
        per_account_once: form.per_account_once.is_some(),
        prefix,
        expires_days: (form.expires_days > 0).then_some(form.expires_days.min(3650)),
        note: note.clone(),
    };

    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let summary = summarize_rewards_zh(&entries, &catalog, &overrides);
    let ip = client_ip(&state, &headers, addr);

    match state.db.create_bundle_codes_batch(params).await {
        Ok(codes) => {
            let count = codes.len();
            let gen_key = state.store_generated(codes);
            state
                .db
                .log_audit(
                    "生成多物品礼包兑换码",
                    &format!("{count} 个"),
                    &format!("{summary} · 备注={note}"),
                    &ip,
                )
                .await;
            let url = format!(
                "/admin/codes?gen={}&ok={}",
                urlencoding::encode(&gen_key),
                urlencoding::encode(&format!("已成功生成 {count} 个礼包兑换码（{summary}）！"))
            );
            Redirect::to(&url).into_response()
        }
        Err(e) => redirect_with_msg("/admin/codes", "err", &e),
    }
}

// === 3. B1 礼包模板库 ===

pub async fn admin_templates_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlashQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let (settings, stats_res, templates_res, ov_res) = tokio::join!(
        state.db.get_effective_settings(&state.cfg),
        state.db.get_stats(),
        state.db.list_templates(),
        state.db.load_i18n_override_map(),
    );
    let stats = stats_res.unwrap_or_default();
    let ctx = make_admin_ctx(
        &state,
        &settings,
        "templates",
        "礼包模板库",
        &admin_sess.csrf,
        stats.uncertain_logs,
    );
    let catalog = state.catalog.snapshot();
    Html(views_admin_ext::admin_templates_page(
        &ctx,
        &templates_res.unwrap_or_default(),
        &catalog,
        &ov_res.unwrap_or_default(),
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

#[derive(Deserialize)]
pub struct SaveTemplateForm {
    pub csrf: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub reward_payload: String,
}

pub async fn admin_templates_save_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<SaveTemplateForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/templates", "err", "请求校验失败。");
    }
    let name = form.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return redirect_with_msg("/admin/templates", "err", "模板名称需为 1～60 个字符。");
    }
    let entries: Vec<RewardEntry> = match serde_json::from_str(&form.reward_payload) {
        Ok(v) => v,
        Err(e) => return redirect_with_msg("/admin/templates", "err", &format!("模板奖励格式无效：{e}")),
    };
    let catalog = state.catalog.snapshot();
    if let Err(e) = validate_reward_entries(&entries, &catalog) {
        return redirect_with_msg("/admin/templates", "err", &e);
    }
    let payload_norm = serde_json::to_string(&entries).unwrap_or_default();
    let ip = client_ip(&state, &headers, addr);
    match state
        .db
        .create_template(name, form.description.trim(), &payload_norm)
        .await
    {
        Ok(_) => {
            state
                .db
                .log_audit("新建礼包模板", name, &format!("{} 项奖励", entries.len()), &ip)
                .await;
            redirect_with_msg("/admin/templates", "ok", &format!("已保存礼包模板「{name}」。"))
        }
        Err(e) => redirect_with_msg("/admin/templates", "err", &e),
    }
}

pub async fn admin_templates_delete_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<CsrfForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/templates", "err", "请求校验失败。");
    }
    let ip = client_ip(&state, &headers, addr);
    match state.db.delete_template(id).await {
        Ok(()) => {
            state.db.log_audit("删除礼包模板", &format!("ID #{id}"), "", &ip).await;
            redirect_with_msg("/admin/templates", "ok", "已删除礼包模板。")
        }
        Err(e) => redirect_with_msg("/admin/templates", "err", &e),
    }
}

// === 4. B2 GM 直发游戏内道具 / 礼包 / 金币 ===

#[derive(Deserialize)]
pub struct GmGrantBundleForm {
    pub csrf: String,
    pub login_name: String,
    pub target_kind: String,
    #[serde(default)]
    pub character_id: String,
    #[serde(default)]
    pub character_name: String,
    pub reward_payload: String,
    #[serde(default)]
    pub reason: String,
}

pub async fn admin_grant_bundle_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<GmGrantBundleForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/grants", "err", "请求校验失败。");
    }
    let login = form.login_name.trim();
    if let Err(e) = validate_login_name(login) {
        return redirect_with_msg("/admin/grants", "err", e);
    }
    let entries: Vec<RewardEntry> = match serde_json::from_str(&form.reward_payload) {
        Ok(v) => v,
        Err(e) => return redirect_with_msg("/admin/grants", "err", &format!("直发礼包内容无效：{e}")),
    };
    let catalog = state.catalog.snapshot();
    if let Err(e) = validate_reward_entries(&entries, &catalog) {
        return redirect_with_msg("/admin/grants", "err", &e);
    }
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let summary = summarize_rewards_zh(&entries, &catalog, &overrides);
    let (total_zen, pg_items) = match build_pg_item_specs(&entries, &catalog, &overrides) {
        Ok(v) => v,
        Err(e) => return redirect_with_msg("/admin/grants", "err", &e),
    };
    let needs_pg = total_zen > 0 || !pg_items.is_empty();

    let target = if needs_pg {
        match form.target_kind.as_str() {
            "character" => {
                let Ok(cid) = Uuid::parse_str(form.character_id.trim()) else {
                    return redirect_with_msg("/admin/grants", "err", "请先加载并选择目标角色。");
                };
                Some(DeliveryTarget::Character {
                    id: cid,
                    name: form.character_name.trim().to_string(),
                })
            }
            _ => Some(DeliveryTarget::Vault),
        }
    } else {
        None
    };

    if needs_pg {
        let Some(ref pg) = state.pg else {
            return redirect_with_msg("/admin/grants", "err", "未配置 OPENMU_PG_URL，无法直发游戏内道具或金币。");
        };
        if state.openmu.has_operator_key() {
            match state.openmu.is_account_online(login).await {
                Ok(true) => {
                    return redirect_with_msg(
                        "/admin/grants",
                        "err",
                        "目标玩家当前在线！请先到「账号与角色管理」或「各地图监控」将其踢下线后再直发道具。",
                    );
                }
                Ok(false) => {}
                Err(e) => {
                    return redirect_with_msg(
                        "/admin/grants",
                        "err",
                        &format!("无法确认目标玩家离线状态（Operator API 异常：{e}），为防回档已中止直发。"),
                    );
                }
            }
        }
        let tgt = target.as_ref().expect("checked");
        if let Err(e) = pg
            .deliver_bundle_pg(
                login,
                tgt,
                total_zen.min(i32::MAX as i64) as i32,
                &pg_items,
                &catalog,
            )
            .await
        {
            return redirect_with_msg("/admin/grants", "err", &format!("道具/金币写入失败：{e}"));
        }
    }

    let base_ref = format!("gm-bundle-{}", Uuid::new_v4().simple());
    let reason = if form.reason.trim().is_empty() {
        "管理员直发礼包".to_string()
    } else {
        form.reason.trim().to_string()
    };
    let mut coin_progress = merge_coin_progress(&entries, &base_ref, "");
    let mut coin_errs = Vec::new();
    for cp in &mut coin_progress {
        match state
            .openmu
            .grant_coins(login, &cp.coin_type, cp.amount, &reason, &cp.reference)
            .await
        {
            GrantOutcome::Granted(gid) | GrantOutcome::AlreadyGranted(gid) => {
                cp.status = "succeeded".to_string();
                cp.grant_id = gid;
                cp.error = None;
            }
            GrantOutcome::Rejected(err) => {
                cp.status = "rejected".to_string();
                cp.error = Some(err.clone());
                coin_errs.push(format!("{}: {err}", cp.coin_type));
            }
            GrantOutcome::Uncertain(err) => {
                cp.status = "uncertain".to_string();
                cp.error = Some(err.clone());
                coin_errs.push(format!("{}: {err}", cp.coin_type));
            }
        }
    }

    let coin_progress_json = serde_json::to_string(&coin_progress).unwrap_or_default();
    let target_tag = format_delivery_target_tag(target.as_ref());
    let payload_norm = serde_json::to_string(&entries).unwrap_or_default();
    let status = if coin_errs.is_empty() { "succeeded" } else { "uncertain" };
    let err_joined = if coin_errs.is_empty() {
        None
    } else {
        Some(coin_errs.join("；"))
    };
    let _ = state
        .db
        .record_manual_bundle_grant(
            login,
            &summary,
            &payload_norm,
            &target_tag,
            true,
            &coin_progress_json,
            &base_ref,
            status,
            err_joined.as_deref(),
        )
        .await;

    let ip = client_ip(&state, &headers, addr);
    state
        .db
        .log_audit(
            "GM直发礼包道具",
            login,
            &format!("{summary} -> {target_tag} ({reason})"),
            &ip,
        )
        .await;

    if let Some(err) = err_joined {
        redirect_with_msg(
            "/admin/grants",
            "err",
            &format!("游戏内道具已发放，但部分商城币未确认：{err}"),
        )
    } else {
        redirect_with_msg(
            "/admin/grants",
            "ok",
            &format!("已成功向 {login}（{target_tag}）直发：{summary}！"),
        )
    }
}

// === 5. B3 道具目录同步与简体中文覆盖管理 ===

pub async fn admin_catalog_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlashQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if state.catalog.snapshot().items.is_empty() {
        if let Some(ref pg) = state.pg {
            let _ = state.catalog.refresh_from_pg(pg).await;
        }
    }
    let (settings, stats_res, ov_rows_res, ov_map_res) = tokio::join!(
        state.db.get_effective_settings(&state.cfg),
        state.db.get_stats(),
        state.db.list_i18n_overrides(),
        state.db.load_i18n_override_map(),
    );
    let stats = stats_res.unwrap_or_default();
    let catalog = state.catalog.snapshot();
    let ov_map = ov_map_res.unwrap_or_default();
    let untranslated = catalog.list_untranslated(&ov_map, 60);

    let ctx = make_admin_ctx(
        &state,
        &settings,
        "catalog",
        "道具目录与汉化",
        &admin_sess.csrf,
        stats.uncertain_logs,
    );
    Html(views_admin_ext::admin_catalog_page(
        &ctx,
        &catalog,
        &ov_rows_res.unwrap_or_default(),
        &untranslated,
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

pub async fn admin_catalog_refresh_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/catalog", "err", "请求校验失败。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg("/admin/catalog", "err", "未配置 OPENMU_PG_URL，无法同步目录。");
    };
    let ip = client_ip(&state, &headers, addr);
    match state.catalog.refresh_from_pg(pg).await {
        Ok(cat) => {
            state
                .db
                .log_audit(
                    "同步OpenMU道具目录",
                    "Catalog",
                    &format!("{} 道具 / {} 职业 / {} 地图", cat.items.len(), cat.classes_by_id.len(), cat.maps.len()),
                    &ip,
                )
                .await;
            redirect_with_msg(
                "/admin/catalog",
                "ok",
                &format!(
                    "同步成功！共加载 {} 个道具定义、{} 个职业公式、{} 张地图。",
                    cat.items.len(),
                    cat.classes_by_id.len(),
                    cat.maps.len()
                ),
            )
        }
        Err(e) => redirect_with_msg("/admin/catalog", "err", &format!("同步失败：{e}")),
    }
}

#[derive(Deserialize)]
pub struct SaveOverrideForm {
    pub csrf: String,
    pub category: String,
    pub key: String,
    pub zh_name: String,
}

pub async fn admin_catalog_override_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<SaveOverrideForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/catalog", "err", "请求校验失败。");
    }
    let cat = form.category.trim();
    if !matches!(cat, "item" | "event" | "map" | "ancient_set" | "option") {
        return redirect_with_msg("/admin/catalog", "err", "不支持的词条分类。");
    }
    let key = form.key.trim();
    let zh = form.zh_name.trim();
    if key.is_empty() || zh.is_empty() {
        return redirect_with_msg("/admin/catalog", "err", "原始键和简体中文译名不能为空。");
    }
    let ip = client_ip(&state, &headers, addr);
    match state.db.upsert_i18n_override(cat, key, zh).await {
        Ok(()) => {
            state
                .db
                .log_audit("更新中文汉化词条", &format!("{cat}:{key}"), zh, &ip)
                .await;
            redirect_with_msg("/admin/catalog", "ok", &format!("已保存译名「{key} → {zh}」。"))
        }
        Err(e) => redirect_with_msg("/admin/catalog", "err", &e),
    }
}

pub async fn admin_catalog_override_delete_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<CsrfForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/catalog", "err", "请求校验失败。");
    }
    let ip = client_ip(&state, &headers, addr);
    match state.db.delete_i18n_override(id).await {
        Ok(()) => {
            state.db.log_audit("删除中文汉化覆盖", &format!("ID #{id}"), "", &ip).await;
            redirect_with_msg("/admin/catalog", "ok", "已删除该自定义覆盖词条。")
        }
        Err(e) => redirect_with_msg("/admin/catalog", "err", &e),
    }
}

// === 6. 各地图在线玩家实时监控 ===

pub async fn admin_live_map_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlashQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if state.catalog.snapshot().maps.is_empty() {
        if let Some(ref pg) = state.pg {
            let _ = state.catalog.refresh_from_pg(pg).await;
        }
    }
    let (settings, stats_res, ov_res) = tokio::join!(
        state.db.get_effective_settings(&state.cfg),
        state.db.get_stats(),
        state.db.load_i18n_override_map(),
    );
    let stats = stats_res.unwrap_or_default();
    let catalog = state.catalog.snapshot();
    let overrides = ov_res.unwrap_or_default();

    let (snap, err_msg) = match state
        .live_map
        .get_snapshot(&state.openmu, state.pg.as_ref(), &catalog, &overrides, false)
        .await
    {
        Ok(s) => (s, q.err),
        Err(e) => (
            crate::live_map::LiveMapSnapshot {
                fetched_at_bj: "-".to_string(),
                fetched_at_unix: 0,
                source: "error".to_string(),
                source_label_zh: "读取失败".to_string(),
                total_online: 0,
                maps: vec![],
                players: vec![],
                throttled: false,
                cooldown_remaining_secs: 0,
                note: Some(e.clone()),
            },
            Some(e),
        ),
    };

    let ctx = make_admin_ctx(
        &state,
        &settings,
        "live_map",
        "各地图实时在线监控",
        &admin_sess.csrf,
        stats.uncertain_logs,
    );
    Html(views_admin_ext::admin_live_map_page(
        &ctx,
        &snap,
        q.ok.as_deref(),
        err_msg.as_deref(),
    ))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct LiveMapApiQuery {
    #[serde(default)]
    pub force: Option<String>,
}

pub async fn admin_api_live_map_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<LiveMapApiQuery>,
) -> Response {
    if get_admin_session(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "未登录后台" }))).into_response();
    }
    let force = matches!(q.force.as_deref(), Some("1" | "true"));
    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    match state
        .live_map
        .get_snapshot(&state.openmu, state.pg.as_ref(), &catalog, &overrides, force)
        .await
    {
        Ok(snap) => (StatusCode::OK, Json(snap)).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, Json(serde_json::json!({ "error": e }))).into_response(),
    }
}
