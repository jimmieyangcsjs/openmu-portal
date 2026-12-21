use axum::extract::{ConnectInfo, Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

use crate::catalog::{calculate_next_reset, estimate_total_reset_points};
use crate::db::EffectiveSettings;
use crate::handlers::{
    client_ip, get_player_session, make_ctx, redirect_with_msg, AppState,
};
use crate::i18n::{coin_type_label, format_number};
use crate::openmu::GrantOutcome;
use crate::pg::DeliveryTarget;
use crate::redeem::{confirm_batch_codes, preview_batch_codes, RedeemDeps};
use crate::security::constant_time_str_eq;
use crate::snapshots::compute_period_earnings;
use crate::stats::{
    compute_conservation_reset, compute_preset_apply, validate_batch_add, StatDelta,
};
use crate::views_player;

#[derive(Deserialize)]
pub struct RedeemPreviewReq {
    pub csrf: String,
    pub codes_raw: String,
}

#[derive(Deserialize)]
pub struct RedeemConfirmReq {
    pub csrf: String,
    pub codes: Vec<String>,
    #[serde(default)]
    pub target_kind: String,
    #[serde(default)]
    pub character_id: Option<String>,
    #[serde(default)]
    pub character_name: Option<String>,
}

pub async fn api_redeem_preview(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<RedeemPreviewReq>,
) -> Response {
    let Some(sess) = get_player_session(&state, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "ok": false, "message": "请先登录游戏账号。" })),
        )
            .into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &req.csrf) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "ok": false, "message": "页面校验已过期，请刷新页面后重试。" })),
        )
            .into_response();
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    if !settings.allow_redeem {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "ok": false, "message": "管理员暂时关闭了兑换码功能。" })),
        )
            .into_response();
    }
    let ip = client_ip(&state, &headers, addr);
    if !state
        .limiter
        .allow(&format!("rdm-pre:{ip}:{}", sess.login_name), 40, Duration::from_secs(300))
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "ok": false, "message": "预览请求过于频繁，请稍后再试。" })),
        )
            .into_response();
    }

    let catalog = state.catalog.snapshot();
    let resp = preview_batch_codes(
        RedeemDeps {
            db: &state.db,
            pg: state.pg.as_ref(),
            openmu: &state.openmu,
            catalog: &catalog,
        },
        &sess.login_name,
        &req.codes_raw,
    )
    .await;
    (StatusCode::OK, Json(resp)).into_response()
}

pub async fn api_redeem_confirm(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<RedeemConfirmReq>,
) -> Response {
    let Some(sess) = get_player_session(&state, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "ok": false, "message": "请先登录游戏账号。" })),
        )
            .into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &req.csrf) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "ok": false, "message": "页面校验已过期，请刷新页面后重试。" })),
        )
            .into_response();
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    if !settings.allow_redeem {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "ok": false, "message": "管理员暂时关闭了兑换码功能。" })),
        )
            .into_response();
    }
    let ip = client_ip(&state, &headers, addr);
    if !state
        .limiter
        .allow(&format!("rdm-ok:{ip}:{}", sess.login_name), 15, Duration::from_secs(300))
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "ok": false, "message": "兑换操作过于频繁，请 5 分钟后再试。" })),
        )
            .into_response();
    }

    let target = match req.target_kind.as_str() {
        "vault" => Some(DeliveryTarget::Vault),
        "character" => {
            let cid = req
                .character_id
                .as_deref()
                .and_then(|s| Uuid::parse_str(s.trim()).ok());
            match cid {
                Some(id) => Some(DeliveryTarget::Character {
                    id,
                    name: req.character_name.clone().unwrap_or_default(),
                }),
                None => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::json!({ "ok": false, "message": "请选择有效的目标角色。" })),
                    )
                        .into_response();
                }
            }
        }
        _ => None,
    };

    let catalog = state.catalog.snapshot();
    let resp = confirm_batch_codes(
        RedeemDeps {
            db: &state.db,
            pg: state.pg.as_ref(),
            openmu: &state.openmu,
            catalog: &catalog,
        },
        &sess.login_name,
        &req.codes,
        target,
    )
    .await;
    (StatusCode::OK, Json(resp)).into_response()
}

#[derive(Deserialize, Default)]
pub struct CharWorkbenchQuery {
    pub period: Option<String>,
    pub ok: Option<String>,
    pub err: Option<String>,
}

fn char_redirect_path(name: &str) -> String {
    format!("/account/characters/{}", urlencoding::encode(name))
}

/// 校验玩家离线（当配置了 Operator API 时强制拦截在线写入，防回档）
async fn ensure_player_offline(state: &AppState, login_name: &str) -> Result<(), String> {
    if state.openmu.has_operator_key() {
        if let Ok(true) = state.openmu.is_account_online(login_name).await {
            return Err("检测到您的游戏账号当前在线，为避免角色数据回档或异常，请先退出游戏角色后再执行此操作。".to_string());
        }
    }
    Ok(())
}

/// 辅助：若费用为商城币则先扣费，返回退款闭包信息；若为 Zen 则交给 PG 同事务扣除
async fn charge_coin_fee_if_needed(
    state: &AppState,
    login_name: &str,
    fee_type: &str,
    fee_amount: i32,
    reason: &str,
) -> Result<Option<(String, i32, String)>, String> {
    if fee_amount <= 0 || fee_type.eq_ignore_ascii_case("free") || fee_type.eq_ignore_ascii_case("Zen") {
        return Ok(None);
    }
    if !matches!(fee_type, "WCoinC" | "WCoinP" | "GoblinPoints") {
        return Err(format!("无效的扣费币种配置：{fee_type}"));
    }
    let ref_id = format!("portal-fee-{}", Uuid::new_v4().simple());
    match state
        .openmu
        .cash_shop_adjust_coins(login_name, fee_type, -fee_amount, reason, &ref_id)
        .await
    {
        GrantOutcome::Granted(_) | GrantOutcome::AlreadyGranted(_) => {
            Ok(Some((fee_type.to_string(), fee_amount, ref_id)))
        }
        GrantOutcome::Rejected(e) | GrantOutcome::Uncertain(e) => Err(format!(
            "扣除 {} {} 失败：{e}",
            format_number(fee_amount as i64),
            coin_type_label(fee_type)
        )),
    }
}

async fn refund_coin_fee(state: &AppState, login_name: &str, charged: Option<(String, i32, String)>) {
    if let Some((ct, amt, orig_ref)) = charged {
        let refund_ref = format!("{orig_ref}-refund");
        let _ = state
            .openmu
            .cash_shop_adjust_coins(login_name, &ct, amt, "自助操作失败自动退款", &refund_ref)
            .await;
    }
}

fn zen_fee_amount(fee_type: &str, fee_amount: i32) -> i32 {
    if fee_amount > 0 && fee_type.eq_ignore_ascii_case("Zen") {
        fee_amount
    } else {
        0
    }
}

async fn check_daily_reset_quota(
    state: &AppState,
    settings: &EffectiveSettings,
    login_name: &str,
    char_id: &str,
) -> Result<(), String> {
    if settings.daily_stat_reset_limit <= 0 {
        return Ok(());
    }
    let used = state
        .db
        .count_today_player_actions(login_name, char_id, &["stat_reset", "preset_apply"])
        .await?;
    if used >= settings.daily_stat_reset_limit as i64 {
        return Err(format!(
            "今日洗点/切换预设次数已达上限（{} 次/天，北京时间 00:00 重置）。",
            settings.daily_stat_reset_limit
        ));
    }
    Ok(())
}

pub async fn character_workbench_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Query(q): Query<CharWorkbenchQuery>,
) -> Response {
    let Some(sess) = get_player_session(&state, &headers) else {
        let next = char_redirect_path(&name);
        return Redirect::to(&format!("/login?next={}", urlencoding::encode(&next))).into_response();
    };
    let Some(ref pg) = state.pg else {
        return redirect_with_msg(
            "/account",
            "err",
            "服务器未配置 OPENMU_PG_URL，暂不可使用角色自助工作台。",
        );
    };

    // 访问触发 10 分钟防抖快照采集
    state
        .snapshots
        .maybe_capture_for_account(&state.db, pg, &sess.login_name)
        .await;

    let settings = state.db.get_effective_settings(&state.cfg).await;
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let catalog = state.catalog.snapshot();

    let ch = match pg
        .get_player_character_detail(&sess.login_name, &name, &catalog, &overrides)
        .await
    {
        Ok(Some(c)) => c,
        Ok(None) => {
            return redirect_with_msg("/account", "err", "未找到该角色或该角色不属于当前登录账号。");
        }
        Err(e) => {
            return redirect_with_msg("/account", "err", &format!("读取角色详情失败：{e}"));
        }
    };

    let days: i64 = match q.period.as_deref() {
        Some("1d") => 1,
        Some("30d") => 30,
        _ => 7,
    };
    let since_dt = Utc::now() - chrono::Duration::days(days);
    let since_utc = since_dt.to_rfc3339();
    let char_id_str = ch.id.to_string();

    let (snaps_res, mg_res, logs_res, presets_res, today_used_res) = tokio::join!(
        state.db.list_character_snapshots_since(&char_id_str, &since_utc),
        pg.query_minigame_period_stats(ch.id, since_dt),
        state.db.list_logs_for_player(&sess.login_name, 100),
        state.db.list_stat_presets(&sess.login_name, &char_id_str),
        state.db.count_today_player_actions(
            &sess.login_name,
            &char_id_str,
            &["stat_reset", "preset_apply"],
        )
    );

    let snaps = snaps_res.unwrap_or_default();
    let mgs = mg_res.unwrap_or_default();
    let logs = logs_res.unwrap_or_default();
    let presets = presets_res.unwrap_or_default();
    let today_used = today_used_res.unwrap_or(0);

    let earnings = compute_period_earnings(&snaps, &mgs, &logs, days, Utc::now());
    let class_meta = catalog.class_meta_for(&ch.class_name);
    let est_reset_pts = estimate_total_reset_points(catalog.reset_config.as_ref(), ch.stats.resets);
    let next_reset = catalog
        .reset_config
        .as_ref()
        .filter(|rc| rc.enabled)
        .map(|rc| calculate_next_reset(rc, ch.stats.resets));

    let title = format!("角色管理 - {}", ch.name);
    let ctx = make_ctx(&settings, "account", &title, Some(&sess));
    Html(views_player::character_workbench_page(
        &ctx,
        &sess.csrf,
        &ch,
        &class_meta,
        &earnings,
        &presets,
        today_used,
        est_reset_pts,
        next_reset.as_ref(),
        &overrides,
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

#[derive(Deserialize)]
pub struct SimpleCsrfForm {
    pub csrf: String,
}

pub async fn character_reset_stats_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(form): Form<SimpleCsrfForm>,
) -> Response {
    let back = char_redirect_path(&name);
    let Some(sess) = get_player_session(&state, &headers) else {
        return Redirect::to("/login?next=/account").into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败，请刷新页面后重试。");
    }
    let ip = client_ip(&state, &headers, addr);
    if !state
        .limiter
        .allow(&format!("c-rst:{ip}:{}", sess.login_name), 10, Duration::from_secs(300))
    {
        return redirect_with_msg(&back, "err", "操作过于频繁，请稍后再试。");
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    if !settings.allow_stat_reset {
        return redirect_with_msg(&back, "err", "管理员当前已关闭自助洗点功能。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg(&back, "err", "服务器未配置 OPENMU_PG_URL。");
    };
    if let Err(e) = ensure_player_offline(&state, &sess.login_name).await {
        return redirect_with_msg(&back, "err", &e);
    }

    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let ch = match pg
        .get_player_character_detail(&sess.login_name, &name, &catalog, &overrides)
        .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return redirect_with_msg("/account", "err", "未找到该角色。"),
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };
    let char_id_str = ch.id.to_string();
    if let Err(e) = check_daily_reset_quota(&state, &settings, &sess.login_name, &char_id_str).await {
        return redirect_with_msg(&back, "err", &e);
    }

    let class_meta = catalog.class_meta_for(&ch.class_name);
    let plan = compute_conservation_reset(&class_meta, &ch.stats);
    if plan.reclaimed_points <= 0 {
        return redirect_with_msg(&back, "err", "当前角色所有属性均已在职业初始值，无需洗点。");
    }

    let mut after_stats = ch.stats.clone();
    after_stats.strength = plan.new_strength;
    after_stats.agility = plan.new_agility;
    after_stats.vitality = plan.new_vitality;
    after_stats.energy = plan.new_energy;
    after_stats.leadership = plan.new_leadership;
    after_stats.level_up_points = plan.new_level_up_points;

    let coin_charged = match charge_coin_fee_if_needed(
        &state,
        &sess.login_name,
        &settings.stat_reset_fee_type,
        settings.stat_reset_fee_amount,
        &format!("角色洗点 {}", ch.name),
    )
    .await
    {
        Ok(c) => c,
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };

    let zen_fee = zen_fee_amount(&settings.stat_reset_fee_type, settings.stat_reset_fee_amount);
    if let Err(e) = pg
        .apply_character_stats_atomic(ch.id, &after_stats, zen_fee)
        .await
    {
        refund_coin_fee(&state, &sess.login_name, coin_charged).await;
        return redirect_with_msg(&back, "err", &format!("洗点失败：{e}"));
    }

    let _ = state
        .db
        .log_player_action(
            &sess.login_name,
            &char_id_str,
            "stat_reset",
            &format!("reclaimed=+{}, free={}", plan.reclaimed_points, plan.new_level_up_points),
        )
        .await;
    redirect_with_msg(
        &back,
        "ok",
        &format!(
            "洗点成功！已精准回收 +{} 点，当前可用自由点为 {} 点。",
            format_number(plan.reclaimed_points as i64),
            format_number(plan.new_level_up_points as i64)
        ),
    )
}

#[derive(Deserialize)]
pub struct BatchAddStatsForm {
    pub csrf: String,
    #[serde(default)]
    pub add_strength: i32,
    #[serde(default)]
    pub add_agility: i32,
    #[serde(default)]
    pub add_vitality: i32,
    #[serde(default)]
    pub add_energy: i32,
    #[serde(default)]
    pub add_leadership: i32,
}

pub async fn character_add_stats_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(form): Form<BatchAddStatsForm>,
) -> Response {
    let back = char_redirect_path(&name);
    let Some(sess) = get_player_session(&state, &headers) else {
        return Redirect::to("/login?next=/account").into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败，请刷新页面后重试。");
    }
    let ip = client_ip(&state, &headers, addr);
    if !state
        .limiter
        .allow(&format!("c-add:{ip}:{}", sess.login_name), 20, Duration::from_secs(300))
    {
        return redirect_with_msg(&back, "err", "加点操作过于频繁，请稍后再试。");
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    if !settings.allow_batch_add_stats {
        return redirect_with_msg(&back, "err", "管理员当前已关闭自助批量加点功能。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg(&back, "err", "服务器未配置 OPENMU_PG_URL。");
    };
    if let Err(e) = ensure_player_offline(&state, &sess.login_name).await {
        return redirect_with_msg(&back, "err", &e);
    }

    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let ch = match pg
        .get_player_character_detail(&sess.login_name, &name, &catalog, &overrides)
        .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return redirect_with_msg("/account", "err", "未找到该角色。"),
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };

    let class_meta = catalog.class_meta_for(&ch.class_name);
    let delta = StatDelta {
        strength: form.add_strength,
        agility: form.add_agility,
        vitality: form.add_vitality,
        energy: form.add_energy,
        leadership: form.add_leadership,
    };
    let next_stats = match validate_batch_add(&class_meta, &ch.stats, &delta) {
        Ok(s) => s,
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };

    if let Err(e) = pg.apply_character_stats_atomic(ch.id, &next_stats, 0).await {
        return redirect_with_msg(&back, "err", &format!("批量加点失败：{e}"));
    }

    let spent = ch.stats.level_up_points - next_stats.level_up_points;
    let _ = state
        .db
        .log_player_action(
            &sess.login_name,
            &ch.id.to_string(),
            "batch_add",
            &format!("spent={spent}, remain={}", next_stats.level_up_points),
        )
        .await;
    redirect_with_msg(
        &back,
        "ok",
        &format!(
            "批量加点成功！本次分配 {} 点，剩余自由点 {} 点。",
            format_number(spent as i64),
            format_number(next_stats.level_up_points as i64)
        ),
    )
}

#[derive(Deserialize)]
pub struct SavePresetForm {
    pub csrf: String,
    pub name: String,
    pub strength: i32,
    pub agility: i32,
    pub vitality: i32,
    pub energy: i32,
    #[serde(default)]
    pub leadership: i32,
}

pub async fn character_preset_save_post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(form): Form<SavePresetForm>,
) -> Response {
    let back = char_redirect_path(&name);
    let Some(sess) = get_player_session(&state, &headers) else {
        return Redirect::to("/login?next=/account").into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败，请刷新页面后重试。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg(&back, "err", "服务器未配置 OPENMU_PG_URL。");
    };
    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let ch = match pg
        .get_player_character_detail(&sess.login_name, &name, &catalog, &overrides)
        .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return redirect_with_msg("/account", "err", "未找到该角色。"),
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };

    let class_meta = catalog.class_meta_for(&ch.class_name);
    let preset_name = form.name.trim();
    if preset_name.is_empty() || preset_name.chars().count() > 30 {
        return redirect_with_msg(&back, "err", "预设名称长度需在 1～30 个字符之间。");
    }

    let str_v = form.strength.clamp(class_meta.base_strength, 65_535);
    let agi_v = form.agility.clamp(class_meta.base_agility, 65_535);
    let vit_v = form.vitality.clamp(class_meta.base_vitality, 65_535);
    let ene_v = form.energy.clamp(class_meta.base_energy, 65_535);
    let cmd_v = if class_meta.leadership_increasable {
        form.leadership.clamp(class_meta.base_leadership, 65_535)
    } else {
        class_meta.base_leadership
    };

    match state
        .db
        .save_stat_preset(
            &sess.login_name,
            &ch.id.to_string(),
            preset_name,
            "",
            str_v,
            agi_v,
            vit_v,
            ene_v,
            cmd_v,
        )
        .await
    {
        Ok(_) => redirect_with_msg(&back, "ok", &format!("已保存加点预设「{preset_name}」。")),
        Err(e) => redirect_with_msg(&back, "err", &e),
    }
}

pub async fn character_preset_apply_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path((name, preset_id)): Path<(String, i64)>,
    Form(form): Form<SimpleCsrfForm>,
) -> Response {
    let back = char_redirect_path(&name);
    let Some(sess) = get_player_session(&state, &headers) else {
        return Redirect::to("/login?next=/account").into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败，请刷新页面后重试。");
    }
    let ip = client_ip(&state, &headers, addr);
    if !state
        .limiter
        .allow(&format!("c-pre:{ip}:{}", sess.login_name), 10, Duration::from_secs(300))
    {
        return redirect_with_msg(&back, "err", "操作过于频繁，请稍后再试。");
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    if !settings.allow_stat_reset {
        return redirect_with_msg(&back, "err", "管理员当前已关闭洗点与一键切换预设功能。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg(&back, "err", "服务器未配置 OPENMU_PG_URL。");
    };
    if let Err(e) = ensure_player_offline(&state, &sess.login_name).await {
        return redirect_with_msg(&back, "err", &e);
    }

    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let ch = match pg
        .get_player_character_detail(&sess.login_name, &name, &catalog, &overrides)
        .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return redirect_with_msg("/account", "err", "未找到该角色。"),
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };
    let char_id_str = ch.id.to_string();
    if let Err(e) = check_daily_reset_quota(&state, &settings, &sess.login_name, &char_id_str).await {
        return redirect_with_msg(&back, "err", &e);
    }

    let presets = state
        .db
        .list_stat_presets(&sess.login_name, &char_id_str)
        .await
        .unwrap_or_default();
    let Some(preset) = presets.into_iter().find(|p| p.id == preset_id) else {
        return redirect_with_msg(&back, "err", "未找到目标加点预设。");
    };

    let class_meta = catalog.class_meta_for(&ch.class_name);
    let target_delta = StatDelta {
        strength: preset.strength,
        agility: preset.agility,
        vitality: preset.vitality,
        energy: preset.energy,
        leadership: preset.leadership,
    };
    let next_stats = match compute_preset_apply(&class_meta, &ch.stats, &target_delta) {
        Ok(s) => s,
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };

    let coin_charged = match charge_coin_fee_if_needed(
        &state,
        &sess.login_name,
        &settings.stat_reset_fee_type,
        settings.stat_reset_fee_amount,
        &format!("切换预设 {} ({})", ch.name, preset.name),
    )
    .await
    {
        Ok(c) => c,
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };

    let zen_fee = zen_fee_amount(&settings.stat_reset_fee_type, settings.stat_reset_fee_amount);
    if let Err(e) = pg
        .apply_character_stats_atomic(ch.id, &next_stats, zen_fee)
        .await
    {
        refund_coin_fee(&state, &sess.login_name, coin_charged).await;
        return redirect_with_msg(&back, "err", &format!("应用预设失败：{e}"));
    }

    let _ = state
        .db
        .log_player_action(
            &sess.login_name,
            &char_id_str,
            "preset_apply",
            &format!("preset={}, free={}", preset.name, next_stats.level_up_points),
        )
        .await;
    redirect_with_msg(
        &back,
        "ok",
        &format!(
            "已成功切换至预设「{}」，剩余自由点数 {} 点。",
            preset.name,
            format_number(next_stats.level_up_points as i64)
        ),
    )
}

pub async fn character_preset_delete_post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((name, preset_id)): Path<(String, i64)>,
    Form(form): Form<SimpleCsrfForm>,
) -> Response {
    let back = char_redirect_path(&name);
    let Some(sess) = get_player_session(&state, &headers) else {
        return Redirect::to("/login?next=/account").into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败，请刷新页面后重试。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg(&back, "err", "服务器未配置 OPENMU_PG_URL。");
    };
    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let ch = match pg
        .get_player_character_detail(&sess.login_name, &name, &catalog, &overrides)
        .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return redirect_with_msg("/account", "err", "未找到该角色。"),
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };
    match state
        .db
        .delete_stat_preset(preset_id, &sess.login_name, &ch.id.to_string())
        .await
    {
        Ok(()) => redirect_with_msg(&back, "ok", "已删除该加点预设。"),
        Err(e) => redirect_with_msg(&back, "err", &e),
    }
}

pub async fn character_unstuck_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(form): Form<SimpleCsrfForm>,
) -> Response {
    let back = char_redirect_path(&name);
    let Some(sess) = get_player_session(&state, &headers) else {
        return Redirect::to("/login?next=/account").into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败，请刷新页面后重试。");
    }
    let ip = client_ip(&state, &headers, addr);
    if !state
        .limiter
        .allow(&format!("c-unstuck:{ip}:{}", sess.login_name), 6, Duration::from_secs(300))
    {
        return redirect_with_msg(&back, "err", "脱离卡死操作过于频繁，请稍后再试。");
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    if !settings.allow_self_unstuck {
        return redirect_with_msg(&back, "err", "管理员当前未开放自助脱离卡死功能。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg(&back, "err", "服务器未配置 OPENMU_PG_URL。");
    };
    if let Err(e) = ensure_player_offline(&state, &sess.login_name).await {
        return redirect_with_msg(&back, "err", &e);
    }

    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let ch = match pg
        .get_player_character_detail(&sess.login_name, &name, &catalog, &overrides)
        .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return redirect_with_msg("/account", "err", "未找到该角色。"),
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };

    match pg.move_character_to_lorencia(ch.id).await {
        Ok(_) => {
            let _ = state
                .db
                .log_player_action(&sess.login_name, &ch.id.to_string(), "unstuck", "Lorencia(125,125)")
                .await;
            redirect_with_msg(&back, "ok", "已将角色安全传送回勇者大陆 (125, 125)，现在可以登录游戏。")
        }
        Err(e) => redirect_with_msg(&back, "err", &format!("脱离卡死失败：{e}")),
    }
}

pub async fn character_clear_pk_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(form): Form<SimpleCsrfForm>,
) -> Response {
    let back = char_redirect_path(&name);
    let Some(sess) = get_player_session(&state, &headers) else {
        return Redirect::to("/login?next=/account").into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败，请刷新页面后重试。");
    }
    let ip = client_ip(&state, &headers, addr);
    if !state
        .limiter
        .allow(&format!("c-pk:{ip}:{}", sess.login_name), 6, Duration::from_secs(300))
    {
        return redirect_with_msg(&back, "err", "洗红操作过于频繁，请稍后再试。");
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    if !settings.allow_self_clear_pk {
        return redirect_with_msg(&back, "err", "管理员当前未开放自助洗红功能。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg(&back, "err", "服务器未配置 OPENMU_PG_URL。");
    };
    if let Err(e) = ensure_player_offline(&state, &sess.login_name).await {
        return redirect_with_msg(&back, "err", &e);
    }

    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    let ch = match pg
        .get_player_character_detail(&sess.login_name, &name, &catalog, &overrides)
        .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return redirect_with_msg("/account", "err", "未找到该角色。"),
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };
    if ch.hero_state <= 3 && ch.pk_count <= 0 {
        return redirect_with_msg(&back, "err", "该角色当前非红名状态，无需洗红。");
    }

    let coin_charged = match charge_coin_fee_if_needed(
        &state,
        &sess.login_name,
        &settings.clear_pk_fee_type,
        settings.clear_pk_fee_amount,
        &format!("自助洗红 {}", ch.name),
    )
    .await
    {
        Ok(c) => c,
        Err(e) => return redirect_with_msg(&back, "err", &e),
    };
    let zen_fee = zen_fee_amount(&settings.clear_pk_fee_type, settings.clear_pk_fee_amount);
    if let Err(e) = pg.player_clear_pk_atomic(ch.id, zen_fee).await {
        refund_coin_fee(&state, &sess.login_name, coin_charged).await;
        return redirect_with_msg(&back, "err", &format!("洗红失败：{e}"));
    }

    let _ = state
        .db
        .log_player_action(&sess.login_name, &ch.id.to_string(), "clear_pk", "cleared")
        .await;
    redirect_with_msg(&back, "ok", "洗红成功！角色已恢复为正常状态。")
}
