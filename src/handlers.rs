use axum::extract::{ConnectInfo, Form, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

use crate::catalog::CatalogCache;
use crate::config::Config;
use crate::db::{CodeFilter, CreateBatchParams, Db, EffectiveSettings};
use crate::live_map::LiveMapService;
use crate::openmu::{
    GrantOutcome, LoginOutcome, OpenMuClient, PasswordChangeOutcome, RegisterOutcome, WebsiteAccount,
};
use crate::pg::{
    AccountListFilter, OpenMuPg, PgCharacterStats, UpdateAccountParams, UpdateCharacterParams,
};
use crate::security::{
    constant_time_str_eq, new_random_hex, now_unix, sign_token, validate_email, validate_login_name,
    validate_password, verify_token, AdminSession, CaptchaStore, PlayerSession, RateLimiter,
};
use crate::snapshots::SnapshotCoordinator;
use crate::views::{self, captcha_data_uri, AdminCtx, LayoutCtx};

const PLAYER_COOKIE: &str = "mu_portal_session";
const ADMIN_COOKIE: &str = "mu_portal_admin";
const STYLE_CSS: &str = include_str!("../static/style.css");
const APP_JS: &str = include_str!("../static/app.js");

pub struct AppState {
    pub cfg: Config,
    pub db: Db,
    pub openmu: OpenMuClient,
    pub pg: Option<OpenMuPg>,
    pub catalog: CatalogCache,
    pub snapshots: SnapshotCoordinator,
    pub live_map: LiveMapService,
    pub limiter: RateLimiter,
    pub captcha: CaptchaStore,
    pub account_cache: Mutex<HashMap<String, (WebsiteAccount, Instant)>>,
    pub generated_cache: Mutex<HashMap<String, (Vec<String>, Instant)>>,
    pub launcher_cache: Mutex<Option<(crate::launcher_api::LauncherBootstrap, Instant)>>,
    pub settings_cache: Mutex<Option<(crate::settings_page::CachedSettingsPayload, Instant)>>,
}

impl AppState {
    pub fn store_account_snapshot(&self, login: &str, acc: WebsiteAccount) {
        let mut map = self.account_cache.lock().expect("account cache poisoned");
        let now = Instant::now();
        if map.len() > 2_000 {
            map.retain(|_, (_, exp)| *exp > now);
        }
        let ttl = Duration::from_secs((self.cfg.session_ttl_hours as u64).saturating_mul(3600));
        map.insert(login.to_ascii_lowercase(), (acc, now + ttl));
    }

    pub fn get_account_snapshot(&self, login: &str) -> Option<WebsiteAccount> {
        let mut map = self.account_cache.lock().expect("account cache poisoned");
        let key = login.to_ascii_lowercase();
        if let Some((acc, exp)) = map.get(&key) {
            if *exp > Instant::now() {
                return Some(acc.clone());
            }
            map.remove(&key);
        }
        None
    }

    pub fn clear_account_snapshot(&self, login: &str) {
        let mut map = self.account_cache.lock().expect("account cache poisoned");
        map.remove(&login.to_ascii_lowercase());
    }

    pub(crate) fn store_generated(&self, codes: Vec<String>) -> String {
        let key = new_random_hex(12);
        let mut map = self.generated_cache.lock().expect("generated cache poisoned");
        let now = Instant::now();
        map.retain(|_, (_, exp)| *exp > now);
        map.insert(key.clone(), (codes, now + Duration::from_secs(600)));
        key
    }

    pub(crate) fn take_generated(&self, key: &str) -> Option<Vec<String>> {
        let mut map = self.generated_cache.lock().expect("generated cache poisoned");
        map.remove(key).and_then(|(v, exp)| (exp > Instant::now()).then_some(v))
    }
}

pub async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

pub async fn static_css() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        STYLE_CSS,
    )
}

pub async fn static_js() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        APP_JS,
    )
}

#[derive(Serialize)]
pub struct CaptchaJson {
    id: String,
    svg_data_uri: String,
}

pub async fn captcha_json(State(state): State<Arc<AppState>>) -> Json<CaptchaJson> {
    let (id, svg) = state.captcha.create();
    Json(CaptchaJson {
        id,
        svg_data_uri: captcha_data_uri(&svg),
    })
}

fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    for val in headers.get_all(header::COOKIE) {
        let Ok(s) = val.to_str() else { continue };
        for pair in s.split(';') {
            let trimmed = pair.trim();
            if let Some((k, v)) = trimmed.split_once('=') {
                if k.trim() == name {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

fn set_cookie_header(name: &str, value: &str, max_age_secs: i64, secure: bool) -> HeaderValue {
    let sec = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{sec}"
    ))
    .expect("valid cookie header")
}

fn clear_cookie_header(name: &str, secure: bool) -> HeaderValue {
    set_cookie_header(name, "", 0, secure)
}

pub(crate) fn get_player_session(state: &AppState, headers: &HeaderMap) -> Option<PlayerSession> {
    let raw = read_cookie(headers, PLAYER_COOKIE)?;
    let sess: PlayerSession = verify_token(&state.cfg.session_secret, &raw)?;
    if sess.exp <= now_unix() {
        return None;
    }
    Some(sess)
}

pub(crate) fn get_admin_session(state: &AppState, headers: &HeaderMap) -> Option<AdminSession> {
    let raw = read_cookie(headers, ADMIN_COOKIE)?;
    let sess: AdminSession = verify_token(&state.cfg.session_secret, &raw)?;
    if sess.exp <= now_unix() {
        return None;
    }
    Some(sess)
}

pub(crate) fn client_ip(state: &AppState, headers: &HeaderMap, addr: SocketAddr) -> String {
    if state.cfg.trust_proxy {
        if let Some(ip) = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(',').next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return ip.to_string();
        }
        if let Some(ip) = headers
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return ip.to_string();
        }
    }
    addr.ip().to_string()
}

fn safe_next(next: &str) -> &str {
    if next.starts_with('/') && !next.starts_with("//") && !next.contains('\\') {
        next
    } else {
        "/account"
    }
}

pub(crate) fn redirect_with_msg(path: &str, key: &str, msg: &str) -> Response {
    let sep = if path.contains('?') { '&' } else { '?' };
    let target = format!("{path}{sep}{key}={}", urlencoding::encode(msg));
    Redirect::to(&target).into_response()
}

pub(crate) fn make_ctx<'a>(
    settings: &'a EffectiveSettings,
    active: &'a str,
    title: &'a str,
    sess: Option<&'a PlayerSession>,
) -> LayoutCtx<'a> {
    LayoutCtx {
        settings,
        active,
        player_login: sess.map(|s| s.login_name.as_str()),
        player_csrf: sess.map(|s| s.csrf.as_str()),
        title,
    }
}

pub(crate) fn make_admin_ctx<'a>(
    state: &AppState,
    settings: &'a EffectiveSettings,
    active: &'a str,
    title: &'a str,
    csrf: &'a str,
    uncertain_count: i64,
) -> AdminCtx<'a> {
    AdminCtx {
        settings,
        active,
        title,
        csrf,
        uncertain_count,
        has_cashshop_key: state.openmu.has_cashshop_balance_key(),
        has_operator_key: state.openmu.has_operator_key(),
        has_pg: state.pg.is_some(),
    }
}

#[derive(Deserialize, Default)]
pub struct FlashQuery {
    pub ok: Option<String>,
    pub err: Option<String>,
    pub next: Option<String>,
}

// === 玩家前台 ===

pub async fn home(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Html<String> {
    let sess = get_player_session(&state, &headers);
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let ctx = make_ctx(&settings, "home", "首页", sess.as_ref());
    let (status_res, events_res, announcements, top_res, overrides_res) = tokio::join!(
        state.openmu.status(),
        state.openmu.events(),
        state.db.list_public_announcements(10),
        state.openmu.ranking(3, None),
        state.db.load_i18n_override_map(),
    );
    let pg_stats = if let Some(ref pg) = state.pg {
        pg.get_stats().await.ok()
    } else {
        None
    };
    let top_chars = top_res.unwrap_or_default();
    let overrides = overrides_res.unwrap_or_default();
    Html(views::home_page(
        &ctx,
        status_res.as_ref().map_err(|s| s.as_str()),
        events_res.as_deref().map_err(|s| s.as_str()),
        &announcements.unwrap_or_default(),
        &top_chars,
        pg_stats.as_ref(),
        &overrides,
    ))
}

pub async fn register_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlashQuery>,
) -> Html<String> {
    let sess = get_player_session(&state, &headers);
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let ctx = make_ctx(&settings, "register", "注册账号", sess.as_ref());
    let (cid, svg) = state.captcha.create();
    Html(views::register_page(
        &ctx,
        &cid,
        &svg,
        q.ok.as_deref(),
        q.err.as_deref(),
        "",
        "",
    ))
}

#[derive(Deserialize)]
pub struct RegisterForm {
    pub login_name: String,
    pub password: String,
    pub confirm_password: String,
    #[serde(default)]
    pub email: String,
    pub captcha_id: String,
    pub captcha_code: String,
}

pub async fn register_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<RegisterForm>,
) -> Response {
    let sess = get_player_session(&state, &headers);
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let ctx = make_ctx(&settings, "register", "注册账号", sess.as_ref());
    let render_err = |msg: &str| {
        let (cid, svg) = state.captcha.create();
        Html(views::register_page(
            &ctx,
            &cid,
            &svg,
            None,
            Some(msg),
            form.login_name.trim(),
            form.email.trim(),
        ))
        .into_response()
    };

    if !settings.allow_registration {
        return render_err(&settings.register_closed_message);
    }

    let ip = client_ip(&state, &headers, addr);
    if !state.limiter.allow(&format!("reg:{ip}"), 8, Duration::from_secs(600)) {
        return render_err("注册操作过于频繁，请 10 分钟后再试。");
    }

    if !state.captcha.verify_and_consume(&form.captcha_id, &form.captcha_code) {
        return render_err("验证码错误或已过期，请重新输入。");
    }

    let login = form.login_name.trim();
    if let Err(e) = validate_login_name(login) {
        return render_err(e);
    }
    if let Err(e) = validate_password(&form.password) {
        return render_err(e);
    }
    if form.password != form.confirm_password {
        return render_err("两次输入的密码不一致。");
    }
    if let Err(e) = validate_email(&form.email) {
        return render_err(e);
    }

    match state.openmu.register(login, &form.password, Some(&form.email)).await {
        RegisterOutcome::Created => redirect_with_msg("/login", "ok", "注册成功！请使用新账号登录。"),
        RegisterOutcome::Conflict => render_err("该游戏账号已被注册，请换一个账号名。"),
        RegisterOutcome::Invalid(m) => render_err(&m),
        RegisterOutcome::Error(m) => render_err(&m),
    }
}

pub async fn login_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlashQuery>,
) -> Response {
    if get_player_session(&state, &headers).is_some() {
        return Redirect::to("/account").into_response();
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let ctx = make_ctx(&settings, "login", "登录", None);
    let (cid, svg) = state.captcha.create();
    let next = safe_next(q.next.as_deref().unwrap_or("/account"));
    Html(views::login_page(
        &ctx,
        &cid,
        &svg,
        q.ok.as_deref(),
        q.err.as_deref(),
        "",
        next,
    ))
    .into_response()
}

#[derive(Deserialize)]
pub struct LoginForm {
    pub login_name: String,
    pub password: String,
    #[serde(default)]
    pub next: String,
    pub captcha_id: String,
    pub captcha_code: String,
}

pub async fn login_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Response {
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let ctx = make_ctx(&settings, "login", "登录", None);
    let next = safe_next(&form.next).to_string();
    let render_err = |msg: &str| {
        let (cid, svg) = state.captcha.create();
        Html(views::login_page(
            &ctx,
            &cid,
            &svg,
            None,
            Some(msg),
            form.login_name.trim(),
            &next,
        ))
        .into_response()
    };

    let ip = client_ip(&state, &headers, addr);
    if !state.limiter.allow(&format!("login:{ip}"), 20, Duration::from_secs(300)) {
        return render_err("登录尝试过于频繁，请稍后再试。");
    }

    if !state.captcha.verify_and_consume(&form.captcha_id, &form.captcha_code) {
        return render_err("验证码错误或已过期，请重新输入。");
    }

    let login = form.login_name.trim();
    if login.is_empty() || form.password.is_empty() {
        return render_err("请输入游戏账号和密码。");
    }

    match state.openmu.login(login, &form.password).await {
        LoginOutcome::Succeeded(acc) => {
            let real_login = acc.login_name.clone();
            state.store_account_snapshot(&real_login, acc);
            let ttl = state.cfg.session_ttl_hours * 3600;
            let session = PlayerSession {
                login_name: real_login,
                csrf: new_random_hex(16),
                exp: now_unix() + ttl,
            };
            let token = match sign_token(&state.cfg.session_secret, &session) {
                Ok(t) => t,
                Err(_) => return render_err("创建会话失败，请稍后重试。"),
            };
            let mut resp = Redirect::to(&next).into_response();
            resp.headers_mut().append(
                header::SET_COOKIE,
                set_cookie_header(PLAYER_COOKIE, &token, ttl, state.cfg.cookie_secure),
            );
            resp
        }
        LoginOutcome::InvalidCredentials => render_err("账号不存在或密码错误。"),
        LoginOutcome::LockedOut(secs) => match secs {
            Some(s) => render_err(&format!("密码错误次数过多，账号已临时锁定，请 {s} 秒后再试。")),
            None => render_err("密码错误次数过多，账号已临时锁定，请稍后再试。"),
        },
        LoginOutcome::Error(m) => render_err(&m),
    }
}

#[derive(Deserialize)]
pub struct CsrfForm {
    pub csrf: String,
}

pub async fn logout_post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    if let Some(sess) = get_player_session(&state, &headers) {
        if constant_time_str_eq(&sess.csrf, &form.csrf) {
            state.clear_account_snapshot(&sess.login_name);
        } else {
            return redirect_with_msg("/account", "err", "请求校验失败，请刷新页面重试。");
        }
    }
    let mut resp = Redirect::to("/").into_response();
    resp.headers_mut().append(
        header::SET_COOKIE,
        clear_cookie_header(PLAYER_COOKIE, state.cfg.cookie_secure),
    );
    resp
}

pub async fn account_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlashQuery>,
) -> Response {
    let Some(sess) = get_player_session(&state, &headers) else {
        return Redirect::to("/login?next=/account").into_response();
    };
    if let Some(ref pg) = state.pg {
        state
            .snapshots
            .maybe_capture_for_account(&state.db, pg, &sess.login_name)
            .await;
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let snapshot = state.get_account_snapshot(&sess.login_name);
    let (cash_shop_res, logs_res, overrides_res) = tokio::join!(
        state.openmu.cash_shop_summary(&sess.login_name),
        state.db.list_logs_for_player(&sess.login_name, 50),
        state.db.load_i18n_override_map(),
    );
    let overrides = overrides_res.unwrap_or_default();
    let (pg_chars, assets) = if let Some(ref pg) = state.pg {
        let (c_res, a_res) = tokio::join!(
            pg.list_account_characters_for_player(&sess.login_name),
            pg.get_account_asset_overview(&sess.login_name, &overrides)
        );
        (c_res.ok(), a_res.ok().flatten())
    } else {
        (None, None)
    };
    let cash_shop = cash_shop_res.ok().flatten();
    let logs = logs_res.unwrap_or_default();

    let ctx = make_ctx(&settings, "account", "个人中心", Some(&sess));
    Html(views::account_page(
        &ctx,
        &sess.csrf,
        &sess.login_name,
        snapshot.as_ref(),
        pg_chars.as_deref(),
        assets.as_ref(),
        cash_shop.as_ref(),
        state.openmu.has_cashshop_balance_key(),
        &logs,
        &overrides,
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

#[derive(Deserialize)]
pub struct PasswordChangeForm {
    pub csrf: String,
    pub current_password: String,
    pub new_password: String,
    pub confirm_password: String,
}

pub async fn account_password_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<PasswordChangeForm>,
) -> Response {
    let Some(sess) = get_player_session(&state, &headers) else {
        return Redirect::to("/login?next=/account").into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &form.csrf) {
        return redirect_with_msg("/account", "err", "请求校验失败，请刷新页面后重试。");
    }
    let ip = client_ip(&state, &headers, addr);
    if !state.limiter.allow(&format!("pwd:{ip}"), 10, Duration::from_secs(300)) {
        return redirect_with_msg("/account", "err", "修改密码过于频繁，请稍后再试。");
    }
    if form.new_password != form.confirm_password {
        return redirect_with_msg("/account", "err", "两次输入的新密码不一致。");
    }
    if let Err(e) = validate_password(&form.new_password) {
        return redirect_with_msg("/account", "err", e);
    }

    match state
        .openmu
        .change_password(&sess.login_name, &form.current_password, &form.new_password)
        .await
    {
        PasswordChangeOutcome::Changed => {
            redirect_with_msg("/account", "ok", "密码修改成功！下次登录游戏请使用新密码。")
        }
        PasswordChangeOutcome::AccountOnline => {
            redirect_with_msg("/account", "err", "您的账号当前正在游戏中，请先退出游戏再修改密码。")
        }
        PasswordChangeOutcome::OfflineLeveling => {
            redirect_with_msg("/account", "err", "您的角色正在离线挂机中，请先结束离线挂机再修改密码。")
        }
        PasswordChangeOutcome::InvalidCredentials => {
            redirect_with_msg("/account", "err", "当前密码不正确。")
        }
        PasswordChangeOutcome::LockedOut(s) => {
            let msg = match s {
                Some(sec) => format!("尝试次数过多，请 {sec} 秒后再试。"),
                None => "尝试次数过多，请稍后再试。".to_string(),
            };
            redirect_with_msg("/account", "err", &msg)
        }
        PasswordChangeOutcome::Invalid(m) => redirect_with_msg("/account", "err", &m),
        PasswordChangeOutcome::Unavailable => {
            redirect_with_msg("/account", "err", "游戏服务器暂时无法校验在线状态，请稍后再试。")
        }
        PasswordChangeOutcome::Error(m) => redirect_with_msg("/account", "err", &m),
    }
}

pub async fn redeem_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlashQuery>,
) -> Html<String> {
    let sess = get_player_session(&state, &headers);
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let ctx = make_ctx(&settings, "redeem", "兑换码中心", sess.as_ref());
    Html(views::redeem_page(
        &ctx,
        sess.as_ref().map(|s| s.csrf.as_str()),
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
}

#[derive(Deserialize)]
pub struct RedeemForm {
    pub csrf: String,
    pub code: String,
    #[serde(default)]
    pub from: String,
}

pub async fn redeem_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<RedeemForm>,
) -> Response {
    let back = if form.from == "account" { "/account" } else { "/redeem" };
    let Some(sess) = get_player_session(&state, &headers) else {
        return Redirect::to("/login?next=/redeem").into_response();
    };
    if !constant_time_str_eq(&sess.csrf, &form.csrf) {
        return redirect_with_msg(back, "err", "请求校验失败，请刷新页面后重试。");
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    if !settings.allow_redeem {
        return redirect_with_msg(back, "err", "管理员暂时关闭了兑换码功能，请稍后再试。");
    }
    let ip = client_ip(&state, &headers, addr);
    if !state.limiter.allow(&format!("rdm:{ip}:{}", sess.login_name), 15, Duration::from_secs(300)) {
        return redirect_with_msg(back, "err", "兑换操作过于频繁，请 5 分钟后再试。");
    }

    let reservation = match state.db.reserve_redeem(&form.code, &sess.login_name).await {
        Ok(r) => r,
        Err(e) => return redirect_with_msg(back, "err", &e.to_string()),
    };

    let reason = if reservation.note.is_empty() {
        format!("兑换码 {}", reservation.code_text)
    } else {
        format!("兑换码 {} ({})", reservation.code_text, reservation.note)
    };

    match state
        .openmu
        .grant_coins(
            &sess.login_name,
            &reservation.coin_type,
            reservation.amount,
            &reason,
            &reservation.reference,
        )
        .await
    {
        GrantOutcome::Granted(gid) | GrantOutcome::AlreadyGranted(gid) => {
            let _ = state.db.mark_redeem_succeeded(reservation.log_id, gid.as_deref()).await;
            let msg = format!(
                "兑换成功！已发放 +{} {}，下次打开游戏内商城（按 X 键）自动到账。",
                reservation.amount,
                crate::i18n::coin_type_label(&reservation.coin_type)
            );
            redirect_with_msg(back, "ok", &msg)
        }
        GrantOutcome::Rejected(err_msg) => {
            let _ = state
                .db
                .rollback_redeem_failed(reservation.log_id, Some(reservation.code_id), &err_msg)
                .await;
            redirect_with_msg(back, "err", &format!("兑换失败：{err_msg}"))
        }
        GrantOutcome::Uncertain(err_msg) => {
            let _ = state.db.mark_redeem_uncertain(reservation.log_id, &err_msg).await;
            redirect_with_msg(
                back,
                "err",
                "与游戏服务器通信超时，该笔兑换已登记为“待核对”，请勿重复操作，稍后联系服主在后台核对重试。",
            )
        }
    }
}

#[derive(Deserialize, Default)]
pub struct RankingQuery {
    pub tab: Option<String>,
    pub class: Option<u8>,
    #[serde(rename = "type")]
    pub mg_type: Option<String>,
    pub days: Option<i32>,
}

pub async fn ranking_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<RankingQuery>,
) -> Html<String> {
    let sess = get_player_session(&state, &headers);
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let ctx = make_ctx(&settings, "ranking", "排行榜", sess.as_ref());
    let tab = q.tab.as_deref().unwrap_or("level");
    let mg_days = q.days.filter(|d| *d > 0);

    if tab == "minigame" {
        let mg = state
            .openmu
            .minigame_ranking(q.mg_type.as_deref(), mg_days)
            .await;
        let empty_chars: Vec<crate::openmu::RankingEntry> = Vec::new();
        Html(views::ranking_page(
            &ctx,
            "minigame",
            None,
            Ok(&empty_chars),
            q.mg_type.as_deref(),
            mg_days,
            mg.as_ref().map_err(|s| s.as_str()),
        ))
    } else {
        let chars = state.openmu.ranking(100, q.class).await;
        let empty_mg = crate::openmu::MiniGameRanking {
            mini_game_type: None,
            available_types: vec![],
            days: None,
            entries: vec![],
        };
        Html(views::ranking_page(
            &ctx,
            "level",
            q.class,
            chars.as_deref().map_err(|s| s.as_str()),
            None,
            None,
            Ok(&empty_mg),
        ))
    }
}

pub async fn character_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Html<String> {
    let sess = get_player_session(&state, &headers);
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let title = format!("角色档案 - {name}");
    let ctx = make_ctx(&settings, "ranking", &title, sess.as_ref());
    let (res, ov) = tokio::join!(
        state.openmu.character(&name),
        state.db.load_i18n_override_map()
    );
    Html(views::character_page(
        &ctx,
        &name,
        res.as_ref().map(|o| o.as_ref()).map_err(|s| s.as_str()),
        &ov.unwrap_or_default(),
    ))
}

pub async fn events_get(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Html<String> {
    let sess = get_player_session(&state, &headers);
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let ctx = make_ctx(&settings, "events", "活动预告", sess.as_ref());
    let (res, ov) = tokio::join!(state.openmu.events(), state.db.load_i18n_override_map());
    Html(views::events_page(
        &ctx,
        res.as_deref().map_err(|s| s.as_str()),
        &ov.unwrap_or_default(),
    ))
}

// === 管理员后台 ===

pub async fn admin_login_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlashQuery>,
) -> Response {
    if get_admin_session(&state, &headers).is_some() {
        return Redirect::to("/admin").into_response();
    }
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let ctx = make_ctx(&settings, "admin", "管理后台登录", None);
    Html(views::admin_login_page(&ctx, q.err.as_deref())).into_response()
}

#[derive(Deserialize)]
pub struct AdminLoginForm {
    pub password: String,
}

pub async fn admin_login_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<AdminLoginForm>,
) -> Response {
    let ip = client_ip(&state, &headers, addr);
    if !state.limiter.allow(&format!("adm:{ip}"), 8, Duration::from_secs(600)) {
        state.db.log_audit("后台登录拦截", "管理后台", "尝试过于频繁", &ip).await;
        return redirect_with_msg("/admin/login", "err", "密码错误次数过多，请 10 分钟后再试。");
    }
    if !constant_time_str_eq(&form.password, &state.cfg.admin_password) {
        state.db.log_audit("后台登录失败", "管理后台", "密码错误", &ip).await;
        return redirect_with_msg("/admin/login", "err", "管理员密码错误。");
    }
    let ttl = 8 * 3600;
    let sess = AdminSession {
        csrf: new_random_hex(16),
        exp: now_unix() + ttl,
    };
    let Ok(token) = sign_token(&state.cfg.session_secret, &sess) else {
        return redirect_with_msg("/admin/login", "err", "创建后台会话失败。");
    };
    state.db.log_audit("管理员登录", "管理后台", "登录成功", &ip).await;
    let mut resp = Redirect::to("/admin").into_response();
    resp.headers_mut().append(
        header::SET_COOKIE,
        set_cookie_header(ADMIN_COOKIE, &token, ttl, state.cfg.cookie_secure),
    );
    resp
}

pub async fn admin_logout_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    let ip = client_ip(&state, &headers, addr);
    if let Some(sess) = get_admin_session(&state, &headers) {
        if !constant_time_str_eq(&sess.csrf, &form.csrf) {
            return redirect_with_msg("/admin", "err", "请求校验失败。");
        }
        state.db.log_audit("管理员登出", "管理后台", "主动退出登录", &ip).await;
    }
    let mut resp = Redirect::to("/").into_response();
    resp.headers_mut().append(
        header::SET_COOKIE,
        clear_cookie_header(ADMIN_COOKIE, state.cfg.cookie_secure),
    );
    resp
}

// 1. 数据总览
pub async fn admin_overview_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlashQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let (settings, stats_res, trend, server_status, recent_logs, recent_audit) = tokio::join!(
        state.db.get_effective_settings(&state.cfg),
        state.db.get_stats(),
        state.db.daily_redemption_trend(7),
        state.openmu.status(),
        state.db.list_logs_filtered("", "", 8),
        state.db.list_audit_logs("", 8)
    );
    let stats = stats_res.unwrap_or_default();
    let ctx = make_admin_ctx(&state, &settings, "overview", "数据总览", &admin_sess.csrf, stats.uncertain_logs);
    Html(views::admin_overview_page(
        &ctx,
        &stats,
        &trend,
        server_status.as_ref().map_err(|s| s.as_str()),
        &recent_logs.unwrap_or_default(),
        &recent_audit.unwrap_or_default(),
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

// 2. 兑换码管理
#[derive(Deserialize, Default)]
pub struct AdminCodesQuery {
    pub q: Option<String>,
    pub status: Option<String>,
    pub coin: Option<String>,
    pub note: Option<String>,
    pub gen: Option<String>,
    pub tpl_id: Option<i64>,
    pub ok: Option<String>,
    pub err: Option<String>,
}

pub async fn admin_codes_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<AdminCodesQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let filter = CodeFilter {
        search: q.q.as_deref().unwrap_or(""),
        status: q.status.as_deref().unwrap_or(""),
        coin_type: q.coin.as_deref().unwrap_or(""),
        note: q.note.as_deref().unwrap_or(""),
    };
    let (settings, stats_res, codes_res, notes_res, batches_res, templates_res, ov_res) = tokio::join!(
        state.db.get_effective_settings(&state.cfg),
        state.db.get_stats(),
        state.db.list_codes_filtered(&filter, 300),
        state.db.list_distinct_notes(),
        state.db.list_batch_summaries(),
        state.db.list_templates(),
        state.db.load_i18n_override_map(),
    );
    let stats = stats_res.unwrap_or_default();
    let templates = templates_res.unwrap_or_default();
    let prefill_payload = q
        .tpl_id
        .and_then(|tid| templates.iter().find(|t| t.id == tid).map(|t| t.reward_payload.as_str()))
        .unwrap_or("[]");
    let generated = q.gen.as_deref().and_then(|k| state.take_generated(k));
    let catalog = state.catalog.snapshot();
    let overrides = ov_res.unwrap_or_default();
    let ctx = make_admin_ctx(&state, &settings, "codes", "兑换码管理", &admin_sess.csrf, stats.uncertain_logs);
    Html(views::admin_codes_page(
        &ctx,
        &codes_res.unwrap_or_default(),
        &notes_res.unwrap_or_default(),
        &batches_res.unwrap_or_default(),
        &templates,
        prefill_payload,
        &catalog,
        &overrides,
        &filter,
        generated.as_deref(),
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

#[derive(Deserialize)]
pub struct GenerateCodesForm {
    pub csrf: String,
    pub coin_type: String,
    pub amount: i32,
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
}

pub async fn admin_generate_codes_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<GenerateCodesForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/codes", "err", "请求校验失败，请刷新页面重试。");
    }
    if form.coin_type != "GoblinPoints" {
        return redirect_with_msg("/admin/codes", "err", "全服已统一为「小霸王币」（GoblinPoints），不再支持生成 WCoinC / WCoinP 兑换码。");
    }
    if form.amount <= 0 || form.amount > 10_000_000 {
        return redirect_with_msg("/admin/codes", "err", "单次奖励数量必须在 1～10000000 之间。");
    }
    if form.quantity == 0 || form.quantity > 500 {
        return redirect_with_msg("/admin/codes", "err", "单次生成数量必须在 1～500 之间。");
    }
    if form.max_uses <= 0 || form.max_uses > 100_000 {
        return redirect_with_msg("/admin/codes", "err", "每码可用次数必须在 1～100000 之间。");
    }
    let clean_prefix: String = form
        .prefix
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(10)
        .collect();
    let coin_type = form.coin_type.clone();
    let amount = form.amount;
    let note_clean: String = form.note.trim().chars().take(100).collect();
    let ip = client_ip(&state, &headers, addr);

    let params = CreateBatchParams {
        coin_type: form.coin_type,
        amount: form.amount,
        quantity: form.quantity,
        max_uses: form.max_uses,
        per_account_once: form.per_account_once.is_some(),
        prefix: clean_prefix,
        expires_days: (form.expires_days > 0).then_some(form.expires_days.clamp(1, 3650)),
        note: note_clean.clone(),
    };

    match state.db.create_codes_batch(params).await {
        Ok(codes) => {
            let count = codes.len();
            state
                .db
                .log_audit(
                    "批量生成兑换码",
                    &format!("{count} 个 {}", crate::i18n::coin_type_label(&coin_type)),
                    &format!("单次面额 {amount}，备注：{}", if note_clean.is_empty() { "-" } else { &note_clean }),
                    &ip,
                )
                .await;
            let gen_key = state.store_generated(codes);
            let msg = format!("成功生成 {count} 个兑换码。");
            Redirect::to(&format!(
                "/admin/codes?gen={gen_key}&ok={}",
                urlencoding::encode(&msg)
            ))
            .into_response()
        }
        Err(e) => redirect_with_msg("/admin/codes", "err", &e),
    }
}

#[derive(Deserialize)]
pub struct BatchCodesForm {
    pub csrf: String,
    pub ids: String,
    pub action: String,
}

pub async fn admin_batch_codes_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<BatchCodesForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/codes", "err", "请求校验失败。");
    }
    let ids: Vec<i64> = form
        .ids
        .split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .filter(|id| *id > 0)
        .take(500)
        .collect();
    if ids.is_empty() {
        return redirect_with_msg("/admin/codes", "err", "未选择任何兑换码。");
    }
    let ip = client_ip(&state, &headers, addr);

    match form.action.as_str() {
        "enable" => match state.db.batch_set_enabled(&ids, true).await {
            Ok(n) => {
                state.db.log_audit("批量启用兑换码", &format!("{n} 项"), "", &ip).await;
                redirect_with_msg("/admin/codes", "ok", &format!("已批量启用 {n} 个兑换码。"))
            }
            Err(e) => redirect_with_msg("/admin/codes", "err", &e),
        },
        "disable" => match state.db.batch_set_enabled(&ids, false).await {
            Ok(n) => {
                state.db.log_audit("批量停用兑换码", &format!("{n} 项"), "", &ip).await;
                redirect_with_msg("/admin/codes", "ok", &format!("已批量停用 {n} 个兑换码。"))
            }
            Err(e) => redirect_with_msg("/admin/codes", "err", &e),
        },
        "delete" => match state.db.batch_delete_unused(&ids).await {
            Ok(n) => {
                state
                    .db
                    .log_audit("批量删除兑换码", &format!("请求 {} 项", ids.len()), &format!("实际删除未使用 {n} 项"), &ip)
                    .await;
                redirect_with_msg(
                    "/admin/codes",
                    "ok",
                    &format!("已删除 {n} 个未使用兑换码（已使用过的自动保留）。"),
                )
            }
            Err(e) => redirect_with_msg("/admin/codes", "err", &e),
        },
        _ => redirect_with_msg("/admin/codes", "err", "未知的批量操作。"),
    }
}

pub async fn admin_disable_code_post(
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
        return redirect_with_msg("/admin/codes", "err", "请求校验失败。");
    }
    let _ = state.db.toggle_code_enabled(id, false).await;
    let ip = client_ip(&state, &headers, addr);
    state.db.log_audit("停用兑换码", &format!("ID #{id}"), "", &ip).await;
    redirect_with_msg("/admin/codes", "ok", "已停用该兑换码。")
}

pub async fn admin_enable_code_post(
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
        return redirect_with_msg("/admin/codes", "err", "请求校验失败。");
    }
    let _ = state.db.toggle_code_enabled(id, true).await;
    let ip = client_ip(&state, &headers, addr);
    state.db.log_audit("启用兑换码", &format!("ID #{id}"), "", &ip).await;
    redirect_with_msg("/admin/codes", "ok", "已重新启用该兑换码。")
}

pub async fn admin_delete_code_post(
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
        return redirect_with_msg("/admin/codes", "err", "请求校验失败。");
    }
    let ip = client_ip(&state, &headers, addr);
    match state.db.delete_unused_code(id).await {
        Ok(true) => {
            state.db.log_audit("删除兑换码", &format!("ID #{id}"), "未使用码已删除", &ip).await;
            redirect_with_msg("/admin/codes", "ok", "已删除未使用的兑换码。")
        }
        Ok(false) => redirect_with_msg("/admin/codes", "err", "该兑换码已被使用过，无法删除（可停用）。"),
        Err(e) => redirect_with_msg("/admin/codes", "err", &e),
    }
}

pub async fn admin_export_csv_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<AdminCodesQuery>,
) -> Response {
    if get_admin_session(&state, &headers).is_none() {
        return Redirect::to("/admin/login").into_response();
    }
    let filter = CodeFilter {
        search: q.q.as_deref().unwrap_or(""),
        status: q.status.as_deref().unwrap_or(""),
        coin_type: q.coin.as_deref().unwrap_or(""),
        note: q.note.as_deref().unwrap_or(""),
    };
    let catalog = state.catalog.snapshot();
    let overrides = state.db.load_i18n_override_map().await.unwrap_or_default();
    match state.db.export_codes_csv(&filter, &catalog, &overrides).await {
        Ok(csv) => (
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"openmu-redeem-codes.csv\"",
                ),
            ],
            csv,
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

pub async fn admin_export_txt_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<AdminCodesQuery>,
) -> Response {
    if get_admin_session(&state, &headers).is_none() {
        return Redirect::to("/admin/login").into_response();
    }
    let filter = CodeFilter {
        search: q.q.as_deref().unwrap_or(""),
        status: q.status.as_deref().unwrap_or(""),
        coin_type: q.coin.as_deref().unwrap_or(""),
        note: q.note.as_deref().unwrap_or(""),
    };
    match state.db.export_codes_txt(&filter).await {
        Ok(txt) => (
            [
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"openmu-redeem-codes.txt\"",
                ),
            ],
            txt,
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

// 3. 核销与发放日志
#[derive(Deserialize, Default)]
pub struct AdminLogsQuery {
    pub q: Option<String>,
    pub status: Option<String>,
    pub ok: Option<String>,
    pub err: Option<String>,
}

pub async fn admin_logs_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<AdminLogsQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let search = q.q.as_deref().unwrap_or("");
    let status = q.status.as_deref().unwrap_or("");
    let (settings, stats_res, logs_res) = tokio::join!(
        state.db.get_effective_settings(&state.cfg),
        state.db.get_stats(),
        state.db.list_logs_filtered(search, status, 300)
    );
    let stats = stats_res.unwrap_or_default();
    let ctx = make_admin_ctx(&state, &settings, "logs", "核销与发放日志", &admin_sess.csrf, stats.uncertain_logs);
    Html(views::admin_logs_page(
        &ctx,
        &logs_res.unwrap_or_default(),
        search,
        status,
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

pub async fn admin_export_logs_csv_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<AdminLogsQuery>,
) -> Response {
    if get_admin_session(&state, &headers).is_none() {
        return Redirect::to("/admin/login").into_response();
    }
    let search = q.q.as_deref().unwrap_or("");
    let status = q.status.as_deref().unwrap_or("");
    match state.db.export_logs_csv(search, status).await {
        Ok(csv) => (
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"openmu-redeem-logs.csv\"",
                ),
            ],
            csv,
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

pub async fn admin_retry_log_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(log_id): Path<i64>,
    Form(form): Form<CsrfForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/logs", "err", "请求校验失败。");
    }
    let Some(log) = state.db.get_log_by_id(log_id).await.ok().flatten() else {
        return redirect_with_msg("/admin/logs", "err", "未找到该日志记录。");
    };
    if log.status != "uncertain" && log.status != "pending" {
        return redirect_with_msg("/admin/logs", "err", "仅支持重试“待核对/处理中”状态的记录。");
    }
    let ip = client_ip(&state, &headers, addr);
    let catalog = state.catalog.snapshot();
    match crate::redeem::retry_redeem_log_idempotent(
        crate::redeem::RedeemDeps {
            db: &state.db,
            pg: state.pg.as_ref(),
            openmu: &state.openmu,
            catalog: &catalog,
        },
        &log,
    )
    .await
    {
        Ok(msg) => {
            state
                .db
                .log_audit("幂等重试发放成功", &log.login_name, &format!("流水 {} ({msg})", log.reference), &ip)
                .await;
            redirect_with_msg("/admin/logs", "ok", &msg)
        }
        Err(err) => {
            state
                .db
                .log_audit("幂等重试未完成", &log.login_name, &err, &ip)
                .await;
            redirect_with_msg("/admin/logs", "err", &err)
        }
    }
}

// 4. 资产发放与查询
#[derive(Deserialize, Default)]
pub struct AdminGrantsQuery {
    pub prefill: Option<String>,
    pub login: Option<String>,
    pub tpl_id: Option<i64>,
    pub ok: Option<String>,
    pub err: Option<String>,
}

pub async fn admin_grants_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<AdminGrantsQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let (settings, stats_res, templates_res) = tokio::join!(
        state.db.get_effective_settings(&state.cfg),
        state.db.get_stats(),
        state.db.list_templates(),
    );
    let stats = stats_res.unwrap_or_default();
    let templates = templates_res.unwrap_or_default();
    let prefill_payload = q
        .tpl_id
        .and_then(|tid| templates.iter().find(|t| t.id == tid).map(|t| t.reward_payload.as_str()))
        .unwrap_or("[]");
    let prefill_login = q.prefill.as_deref().unwrap_or("").trim();
    let lookup_login = q.login.as_deref().or(q.prefill.as_deref()).unwrap_or("").trim();
    let lookup_res = if !lookup_login.is_empty() && state.openmu.has_cashshop_balance_key() {
        Some(state.openmu.cash_shop_summary(lookup_login).await)
    } else {
        None
    };
    let ctx = make_admin_ctx(
        &state,
        &settings,
        "grants",
        "资产发放与查询",
        &admin_sess.csrf,
        stats.uncertain_logs,
    );
    Html(views::admin_grants_page(
        &ctx,
        prefill_login,
        lookup_login,
        lookup_res.as_ref().map(|r| r.as_ref().map(|o| o.as_ref()).map_err(|s| s.as_str())),
        &templates,
        prefill_payload,
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

#[derive(Deserialize)]
pub struct ManualGrantForm {
    pub csrf: String,
    #[serde(default)]
    pub mode: String,
    pub login_name: String,
    pub coin_type: String,
    pub amount: i32,
    #[serde(default)]
    pub reason: String,
}

pub async fn admin_manual_grant_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<ManualGrantForm>,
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
    if form.coin_type != "GoblinPoints" {
        return redirect_with_msg("/admin/grants", "err", "全服已统一为「小霸王币」（GoblinPoints），不再支持直发或扣除 WCoinC / WCoinP。");
    }
    if form.amount <= 0 || form.amount > 10_000_000 {
        return redirect_with_msg("/admin/grants", "err", "变动数量必须在 1～10000000 之间。");
    }
    let is_deduct = form.mode == "deduct";
    let signed_amount = if is_deduct { -form.amount } else { form.amount };
    let default_reason = if is_deduct { "管理员手动扣除" } else { "管理员手动发放" };
    let reason = if form.reason.trim().is_empty() {
        default_reason
    } else {
        form.reason.trim()
    };
    let reference = format!(
        "{}-{}",
        if is_deduct { "deduct" } else { "manual" },
        Uuid::new_v4().simple()
    );
    let ip = client_ip(&state, &headers, addr);
    let audit_action = if is_deduct { "管理员扣除资产" } else { "管理员直发资产" };

    match state
        .openmu
        .grant_coins(login, &form.coin_type, signed_amount, reason, &reference)
        .await
    {
        GrantOutcome::Granted(gid) | GrantOutcome::AlreadyGranted(gid) => {
            let _ = state
                .db
                .record_manual_grant(login, &form.coin_type, signed_amount, &reference, gid.as_deref(), "succeeded", None)
                .await;
            let label = crate::i18n::coin_type_label(&form.coin_type);
            state
                .db
                .log_audit(audit_action, login, &format!("{signed_amount:+} {label} ({reason})"), &ip)
                .await;
            let verb = if is_deduct { "扣除" } else { "发放" };
            redirect_with_msg(
                "/admin/grants",
                "ok",
                &format!("已成功向 {login} {verb} {} {label}。", form.amount),
            )
        }
        GrantOutcome::Rejected(err) => {
            let _ = state
                .db
                .record_manual_grant(login, &form.coin_type, signed_amount, &reference, None, "failed", Some(&err))
                .await;
            redirect_with_msg("/admin/grants", "err", &format!("操作失败：{err}"))
        }
        GrantOutcome::Uncertain(err) => {
            let _ = state
                .db
                .record_manual_grant(login, &form.coin_type, signed_amount, &reference, None, "uncertain", Some(&err))
                .await;
            redirect_with_msg(
                "/admin/grants",
                "err",
                &format!("通信超时，已记为待核对，请勿重复提交，可前往「核销与发放日志」点幂等重试：{err}"),
            )
        }
    }
}

// 5. 玩家与实时运维
#[derive(Deserialize, Default)]
pub struct AdminPlayersQuery {
    #[serde(rename = "char")]
    pub char_name: Option<String>,
    pub online: Option<String>,
    pub ok: Option<String>,
    pub err: Option<String>,
}

pub async fn admin_players_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<AdminPlayersQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let (settings, stats_res, ranking, server_status) = tokio::join!(
        state.db.get_effective_settings(&state.cfg),
        state.db.get_stats(),
        state.openmu.ranking(30, None),
        state.openmu.status()
    );
    let stats = stats_res.unwrap_or_default();

    let char_q = q.char_name.as_deref().unwrap_or("").trim();
    let char_res = if !char_q.is_empty() {
        Some(state.openmu.character(char_q).await)
    } else {
        None
    };

    let online_q = q.online.as_deref().unwrap_or("").trim();
    let online_res = if !online_q.is_empty() && state.openmu.has_operator_key() {
        Some(state.openmu.is_account_online(online_q).await)
    } else {
        None
    };

    let ctx = make_admin_ctx(
        &state,
        &settings,
        "players",
        "玩家与实时运维",
        &admin_sess.csrf,
        stats.uncertain_logs,
    );
    Html(views::admin_players_page(
        &ctx,
        char_q,
        char_res.as_ref().map(|r| r.as_ref().map(|o| o.as_ref()).map_err(|s| s.as_str())),
        online_q,
        online_res
            .as_ref()
            .map(|r| r.as_ref().copied().map_err(|s| s.as_str())),
        ranking.as_deref().map_err(|s| s.as_str()),
        server_status.as_ref().map_err(|s| s.as_str()),
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

#[derive(Deserialize)]
pub struct BroadcastForm {
    pub csrf: String,
    pub server_id: i32,
    pub message: String,
}

pub async fn admin_broadcast_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<BroadcastForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/players", "err", "请求校验失败。");
    }
    let msg = form.message.trim();
    if msg.is_empty() || msg.chars().count() > 120 {
        return redirect_with_msg("/admin/players", "err", "公告内容需为 1～120 个字符。");
    }
    let ip = client_ip(&state, &headers, addr);
    match state.openmu.send_global_message(form.server_id, msg).await {
        Ok(()) => {
            state
                .db
                .log_audit("推送全服公告", &format!("Server {}", form.server_id), msg, &ip)
                .await;
            redirect_with_msg("/admin/players", "ok", "全服金色公告已推送！")
        }
        Err(e) => redirect_with_msg("/admin/players", "err", &e),
    }
}

#[derive(Deserialize)]
pub struct PlayerStateForm {
    pub csrf: String,
    pub login_name: String,
    pub state: String,
    pub reason: String,
}

pub async fn admin_player_state_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<PlayerStateForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/players", "err", "请求校验失败。");
    }
    let login = form.login_name.trim();
    if let Err(e) = validate_login_name(login) {
        return redirect_with_msg("/admin/players", "err", e);
    }
    if !matches!(form.state.as_str(), "Normal" | "Banned" | "TemporarilyBanned") {
        return redirect_with_msg("/admin/players", "err", "无效的账号状态。");
    }
    let reason = form.reason.trim();
    if reason.is_empty() {
        return redirect_with_msg("/admin/players", "err", "请填写修改状态的原因。");
    }
    let ip = client_ip(&state, &headers, addr);
    match state.openmu.set_account_state(login, &form.state, reason).await {
        Ok(()) => {
            state
                .db
                .log_audit("修改账号状态", login, &format!("{} ({reason})", form.state), &ip)
                .await;
            redirect_with_msg("/admin/players", "ok", &format!("已将账号 {login} 状态更新为 {}。", form.state))
        }
        Err(e) => redirect_with_msg("/admin/players", "err", &e),
    }
}

#[derive(Deserialize)]
pub struct PlayerResetPwdForm {
    pub csrf: String,
    pub login_name: String,
    pub new_password: String,
}

pub async fn admin_player_reset_pwd_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<PlayerResetPwdForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/players", "err", "请求校验失败。");
    }
    let login = form.login_name.trim();
    if let Err(e) = validate_login_name(login) {
        return redirect_with_msg("/admin/players", "err", e);
    }
    if let Err(e) = validate_password(&form.new_password) {
        return redirect_with_msg("/admin/players", "err", e);
    }
    let ip = client_ip(&state, &headers, addr);
    match state
        .openmu
        .admin_reset_password(login, &form.new_password, "门户管理员重置")
        .await
    {
        Ok(()) => {
            state.db.log_audit("管理员重置密码", login, "已重置离线账号密码", &ip).await;
            redirect_with_msg("/admin/players", "ok", &format!("已成功重置账号 {login} 的游戏密码。"))
        }
        Err(e) => redirect_with_msg("/admin/players", "err", &e),
    }
}

// 6. 公告与站点设置
pub async fn admin_announcements_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlashQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let (settings, stats_res, announcements_res) = tokio::join!(
        state.db.get_effective_settings(&state.cfg),
        state.db.get_stats(),
        state.db.list_all_announcements()
    );
    let stats = stats_res.unwrap_or_default();
    let ctx = make_admin_ctx(
        &state,
        &settings,
        "announcements",
        "公告与站点设置",
        &admin_sess.csrf,
        stats.uncertain_logs,
    );
    Html(views::admin_announcements_page(
        &ctx,
        &announcements_res.unwrap_or_default(),
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

#[derive(Deserialize)]
pub struct AnnouncementForm {
    pub csrf: String,
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub pinned: Option<String>,
    #[serde(default)]
    pub enabled: Option<String>,
}

fn sanitize_ann_category(cat: &str) -> &'static str {
    match cat {
        "event" => "event",
        "update" => "update",
        "maintenance" => "maintenance",
        _ => "notice",
    }
}

pub async fn admin_announcement_create_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<AnnouncementForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/announcements", "err", "请求校验失败。");
    }
    let title = form.title.trim();
    let content = form.content.trim();
    if title.is_empty() || content.is_empty() {
        return redirect_with_msg("/admin/announcements", "err", "公告标题和正文不能为空。");
    }
    let cat = sanitize_ann_category(&form.category);
    let pinned = form.pinned.is_some();
    let enabled = form.enabled.is_some();
    let ip = client_ip(&state, &headers, addr);
    match state.db.create_announcement(title, content, cat, pinned, enabled).await {
        Ok(id) => {
            state.db.log_audit("发布公告", &format!("ID #{id}"), title, &ip).await;
            redirect_with_msg("/admin/announcements", "ok", "公告已发布。")
        }
        Err(e) => redirect_with_msg("/admin/announcements", "err", &e),
    }
}

pub async fn admin_announcement_update_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<AnnouncementForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/announcements", "err", "请求校验失败。");
    }
    let title = form.title.trim();
    let content = form.content.trim();
    if title.is_empty() || content.is_empty() {
        return redirect_with_msg("/admin/announcements", "err", "公告标题和正文不能为空。");
    }
    let cat = sanitize_ann_category(&form.category);
    let ip = client_ip(&state, &headers, addr);
    match state
        .db
        .update_announcement(id, title, content, cat, form.pinned.is_some(), form.enabled.is_some())
        .await
    {
        Ok(()) => {
            state.db.log_audit("更新公告", &format!("ID #{id}"), title, &ip).await;
            redirect_with_msg("/admin/announcements", "ok", "公告已更新。")
        }
        Err(e) => redirect_with_msg("/admin/announcements", "err", &e),
    }
}

pub async fn admin_announcement_delete_post(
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
        return redirect_with_msg("/admin/announcements", "err", "请求校验失败。");
    }
    let ip = client_ip(&state, &headers, addr);
    match state.db.delete_announcement(id).await {
        Ok(()) => {
            state.db.log_audit("删除公告", &format!("ID #{id}"), "", &ip).await;
            redirect_with_msg("/admin/announcements", "ok", "公告已删除。")
        }
        Err(e) => redirect_with_msg("/admin/announcements", "err", &e),
    }
}

#[derive(Deserialize)]
pub struct SiteSettingsForm {
    pub csrf: String,
    pub site_title: String,
    #[serde(default)]
    pub client_version: String,
    pub game_domain: String,
    pub game_port: u16,
    #[serde(default)]
    pub client_download_url: String,
    #[serde(default)]
    pub banner_notice: String,
    #[serde(default)]
    pub register_closed_message: String,
    #[serde(default)]
    pub allow_registration: Option<String>,
    #[serde(default)]
    pub allow_redeem: Option<String>,
    #[serde(default)]
    pub show_home_highlights: Option<String>,
    #[serde(default)]
    pub allow_stat_reset: Option<String>,
    #[serde(default)]
    pub daily_stat_reset_limit: i32,
    #[serde(default)]
    pub stat_reset_fee_type: String,
    #[serde(default)]
    pub stat_reset_fee_amount: i32,
    #[serde(default)]
    pub allow_batch_add_stats: Option<String>,
    #[serde(default)]
    pub allow_self_unstuck: Option<String>,
    #[serde(default)]
    pub allow_self_clear_pk: Option<String>,
    #[serde(default)]
    pub clear_pk_fee_type: String,
    #[serde(default)]
    pub clear_pk_fee_amount: i32,
    #[serde(default)]
    pub live_map_refresh_secs: i32,
}

pub async fn admin_settings_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<SiteSettingsForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/announcements", "err", "请求校验失败。");
    }
    let site_title = form.site_title.trim();
    let game_domain = form.game_domain.trim();
    if site_title.is_empty() || game_domain.is_empty() {
        return redirect_with_msg("/admin/announcements", "err", "站点标题和游戏域名不能为空。");
    }
    if form.game_port == 0 {
        return redirect_with_msg("/admin/announcements", "err", "游戏端口无效。");
    }
    let dl = form.client_download_url.trim();
    if !dl.is_empty() && !dl.starts_with("http://") && !dl.starts_with("https://") {
        return redirect_with_msg("/admin/announcements", "err", "客户端下载地址必须以 http:// 或 https:// 开头。");
    }
    let port_str = form.game_port.to_string();
    let allow_reg = if form.allow_registration.is_some() { "true" } else { "false" };
    let allow_rdm = if form.allow_redeem.is_some() { "true" } else { "false" };
    let show_hl = if form.show_home_highlights.is_some() { "true" } else { "false" };
    let allow_rst = if form.allow_stat_reset.is_some() { "true" } else { "false" };
    let allow_add = if form.allow_batch_add_stats.is_some() { "true" } else { "false" };
    let allow_unstuck = if form.allow_self_unstuck.is_some() { "true" } else { "false" };
    let allow_pk = if form.allow_self_clear_pk.is_some() { "true" } else { "false" };
    let rst_lim = form.daily_stat_reset_limit.clamp(0, 999).to_string();
    let rst_ft = match form.stat_reset_fee_type.as_str() {
        "Zen" | "WCoinC" | "WCoinP" | "GoblinPoints" => form.stat_reset_fee_type.as_str(),
        _ => "free",
    };
    let rst_fa = form.stat_reset_fee_amount.clamp(0, 2_000_000_000).to_string();
    let pk_ft = match form.clear_pk_fee_type.as_str() {
        "Zen" | "WCoinC" | "GoblinPoints" => form.clear_pk_fee_type.as_str(),
        _ => "free",
    };
    let pk_fa = form.clear_pk_fee_amount.clamp(0, 2_000_000_000).to_string();
    let map_sec = form.live_map_refresh_secs.clamp(0, 600).to_string();

    let pairs = [
        ("site_title", site_title),
        ("client_version", form.client_version.trim()),
        ("game_domain", game_domain),
        ("game_port", port_str.as_str()),
        ("client_download_url", dl),
        ("banner_notice", form.banner_notice.trim()),
        ("register_closed_message", form.register_closed_message.trim()),
        ("allow_registration", allow_reg),
        ("allow_redeem", allow_rdm),
        ("show_home_highlights", show_hl),
        ("allow_stat_reset", allow_rst),
        ("daily_stat_reset_limit", rst_lim.as_str()),
        ("stat_reset_fee_type", rst_ft),
        ("stat_reset_fee_amount", rst_fa.as_str()),
        ("allow_batch_add_stats", allow_add),
        ("allow_self_unstuck", allow_unstuck),
        ("allow_self_clear_pk", allow_pk),
        ("clear_pk_fee_type", pk_ft),
        ("clear_pk_fee_amount", pk_fa.as_str()),
        ("live_map_refresh_secs", map_sec.as_str()),
    ];
    let ip = client_ip(&state, &headers, addr);
    match state.db.save_settings(&pairs).await {
        Ok(()) => {
            state
                .db
                .log_audit(
                    "更新站点与自助规则设置",
                    site_title,
                    &format!("注册={allow_reg}, 兑换={allow_rdm}, 洗点上限={rst_lim}/天({rst_ft}:{rst_fa}), 地图刷新={map_sec}s"),
                    &ip,
                )
                .await;
            redirect_with_msg("/admin/announcements", "ok", "站点设置已保存并立即生效。")
        }
        Err(e) => redirect_with_msg("/admin/announcements", "err", &e),
    }
}

// 7. 操作审计日志
#[derive(Deserialize, Default)]
pub struct AdminAuditQuery {
    pub q: Option<String>,
}

pub async fn admin_audit_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<AdminAuditQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let search = q.q.as_deref().unwrap_or("");
    let (settings, stats_res, logs_res) = tokio::join!(
        state.db.get_effective_settings(&state.cfg),
        state.db.get_stats(),
        state.db.list_audit_logs(search, 300)
    );
    let stats = stats_res.unwrap_or_default();
    let ctx = make_admin_ctx(
        &state,
        &settings,
        "audit",
        "操作审计日志",
        &admin_sess.csrf,
        stats.uncertain_logs,
    );
    Html(views::admin_audit_page(&ctx, &logs_res.unwrap_or_default(), search)).into_response()
}

// === 8. 游戏账号与角色深度管理（需配置 OPENMU_PG_URL） ===

fn safe_admin_back(back: &str, fallback: &str) -> String {
    if back.starts_with("/admin/") && !back.starts_with("//") && !back.contains('\\') {
        back.to_string()
    } else {
        fallback.to_string()
    }
}

#[derive(Deserialize, Default)]
pub struct AdminAccountsQuery {
    pub q: Option<String>,
    pub state: Option<String>,
    pub sort: Option<String>,
    pub page: Option<i64>,
    pub ok: Option<String>,
    pub err: Option<String>,
}

pub async fn admin_accounts_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<AdminAccountsQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let (settings, db_stats_res) =
        tokio::join!(state.db.get_effective_settings(&state.cfg), state.db.get_stats());
    let db_stats = db_stats_res.unwrap_or_default();
    let ctx = make_admin_ctx(
        &state,
        &settings,
        "accounts",
        "账号与角色管理",
        &admin_sess.csrf,
        db_stats.uncertain_logs,
    );
    let Some(ref pg) = state.pg else {
        return Html(views::admin_accounts_setup_page(&ctx, q.err.as_deref())).into_response();
    };

    let search = q.q.as_deref().unwrap_or("");
    let state_filter = q.state.as_deref().unwrap_or("");
    let sort = q.sort.as_deref().unwrap_or("reg_desc");
    let page = q.page.unwrap_or(1).max(1);
    let page_size = 25i64;
    let filter = AccountListFilter {
        search,
        state_filter,
        sort,
        page,
        page_size,
    };

    let (pg_stats_res, list_res) = tokio::join!(pg.get_stats(), pg.list_accounts(&filter));
    let mut err_msg = q.err.clone();
    let (rows, total) = match list_res {
        Ok(v) => v,
        Err(e) => {
            if err_msg.is_none() {
                err_msg = Some(e);
            }
            (vec![], 0)
        }
    };
    Html(views::admin_accounts_page(
        &ctx,
        pg_stats_res.ok().as_ref(),
        &rows,
        total,
        search,
        state_filter,
        sort,
        page,
        page_size,
        q.ok.as_deref(),
        err_msg.as_deref(),
    ))
    .into_response()
}

pub async fn admin_accounts_batch_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<BatchCodesForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/accounts", "err", "请求校验失败。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg("/admin/accounts", "err", "未配置 OPENMU_PG_URL。");
    };
    let ids: Vec<Uuid> = form
        .ids
        .split(',')
        .filter_map(|s| Uuid::parse_str(s.trim()).ok())
        .take(200)
        .collect();
    if ids.is_empty() {
        return redirect_with_msg("/admin/accounts", "err", "请先勾选至少一个账号。");
    }
    let (new_state, label) = match form.action.as_str() {
        "unban" => (0i32, "解封"),
        "ban" => (4i32, "永久封禁"),
        "tempban" => (5i32, "临时封禁"),
        _ => return redirect_with_msg("/admin/accounts", "err", "未知的批量操作。"),
    };
    let ip = client_ip(&state, &headers, addr);
    match pg.batch_set_account_state(&ids, new_state).await {
        Ok(n) => {
            state
                .db
                .log_audit(&format!("批量{label}账号"), &format!("{n} 个账号"), "", &ip)
                .await;
            redirect_with_msg("/admin/accounts", "ok", &format!("已批量{label} {n} 个账号。"))
        }
        Err(e) => redirect_with_msg("/admin/accounts", "err", &e),
    }
}

pub async fn admin_account_detail_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(login): Path<String>,
    Query(q): Query<FlashQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let (settings, db_stats_res) =
        tokio::join!(state.db.get_effective_settings(&state.cfg), state.db.get_stats());
    let db_stats = db_stats_res.unwrap_or_default();
    let title = format!("账号管理 - {login}");
    let ctx = make_admin_ctx(
        &state,
        &settings,
        "accounts",
        &title,
        &admin_sess.csrf,
        db_stats.uncertain_logs,
    );
    let Some(ref pg) = state.pg else {
        return Html(views::admin_accounts_setup_page(&ctx, None)).into_response();
    };
    let detail = match pg.get_account_detail(&login).await {
        Ok(Some(v)) => v,
        Ok(None) => return redirect_with_msg("/admin/accounts", "err", &format!("未找到账号 {login}。")),
        Err(e) => return redirect_with_msg("/admin/accounts", "err", &e),
    };
    let online_res = if state.openmu.has_operator_key() {
        Some(state.openmu.is_account_online(&detail.0.login_name).await)
    } else {
        None
    };
    Html(views::admin_account_detail_page(
        &ctx,
        &detail.0,
        &detail.1,
        online_res.as_ref().map(|r| r.as_ref().copied().map_err(|s| s.as_str())),
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

#[derive(Deserialize)]
pub struct UpdateAccountForm {
    pub csrf: String,
    pub state: i32,
    #[serde(default)]
    pub chat_ban_action: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub language_iso_code: String,
    #[serde(default)]
    pub security_code: String,
    #[serde(default)]
    pub vault_password: String,
    #[serde(default)]
    pub vault_money: String,
    #[serde(default)]
    pub is_vault_extended: Option<String>,
}

pub async fn admin_account_update_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(login): Path<String>,
    Form(form): Form<UpdateAccountForm>,
) -> Response {
    let enc = urlencoding::encode(&login);
    let back = format!("/admin/accounts/{enc}");
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg("/admin/accounts", "err", "未配置 OPENMU_PG_URL。");
    };
    if !(0..=5).contains(&form.state) {
        return redirect_with_msg(&back, "err", "无效的账号状态值。");
    }
    let vault_money = if form.vault_money.trim().is_empty() {
        None
    } else {
        match form.vault_money.trim().parse::<i32>() {
            Ok(v) if (0..=2_000_000_000).contains(&v) => Some(v),
            _ => return redirect_with_msg(&back, "err", "仓库金币需在 0～2000000000 之间。"),
        }
    };
    let lang = if form.language_iso_code.trim().is_empty() {
        "zh"
    } else {
        form.language_iso_code.trim()
    };
    let params = UpdateAccountParams {
        email: &form.email,
        language_iso_code: lang,
        security_code: &form.security_code,
        vault_password: &form.vault_password,
        is_vault_extended: form.is_vault_extended.is_some(),
        state: form.state,
        vault_money,
        chat_ban_action: &form.chat_ban_action,
    };
    let ip = client_ip(&state, &headers, addr);
    match pg.update_account(&login, &params).await {
        Ok(exact) => {
            state.clear_account_snapshot(&exact);
            state
                .db
                .log_audit(
                    "修改账号属性",
                    &exact,
                    &format!(
                        "状态={} 扩展仓={} 禁言={}",
                        crate::i18n::account_state_code_label(form.state),
                        params.is_vault_extended,
                        form.chat_ban_action
                    ),
                    &ip,
                )
                .await;
            redirect_with_msg(&back, "ok", "账号属性已保存。")
        }
        Err(e) => redirect_with_msg(&back, "err", &e),
    }
}

#[derive(Deserialize)]
pub struct DisconnectAccountForm {
    pub csrf: String,
    #[serde(default)]
    pub back: String,
}

pub async fn admin_account_disconnect_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(login): Path<String>,
    Form(form): Form<DisconnectAccountForm>,
) -> Response {
    let enc = urlencoding::encode(&login);
    let back = safe_admin_back(&form.back, &format!("/admin/accounts/{enc}"));
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败。");
    }
    let ip = client_ip(&state, &headers, addr);
    match state.openmu.disconnect_account(&login).await {
        Ok(true) => {
            state.db.log_audit("强制踢下线", &login, "已断开在线游戏连接", &ip).await;
            redirect_with_msg(&back, "ok", &format!("已将账号 {login} 踢下线。"))
        }
        Ok(false) => redirect_with_msg(&back, "ok", &format!("账号 {login} 当前未在线。")),
        Err(e) => redirect_with_msg(&back, "err", &e),
    }
}

#[derive(Deserialize)]
pub struct AccountResetPwdForm {
    pub csrf: String,
    pub new_password: String,
}

pub async fn admin_account_reset_pwd_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(login): Path<String>,
    Form(form): Form<AccountResetPwdForm>,
) -> Response {
    let enc = urlencoding::encode(&login);
    let back = format!("/admin/accounts/{enc}");
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败。");
    }
    if let Err(e) = validate_password(&form.new_password) {
        return redirect_with_msg(&back, "err", e);
    }
    let ip = client_ip(&state, &headers, addr);
    match state
        .openmu
        .admin_reset_password(&login, &form.new_password, "门户账号详情页重置")
        .await
    {
        Ok(()) => {
            state.db.log_audit("管理员重置密码", &login, "已重置离线账号密码", &ip).await;
            redirect_with_msg(&back, "ok", &format!("已重置账号 {login} 的密码。"))
        }
        Err(e) => redirect_with_msg(&back, "err", &e),
    }
}

#[derive(Deserialize)]
pub struct ConfirmDeleteForm {
    pub csrf: String,
    #[serde(default)]
    pub confirm_name: String,
    #[serde(default)]
    pub back: String,
}

pub async fn admin_account_delete_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(login): Path<String>,
    Form(form): Form<ConfirmDeleteForm>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg("/admin/accounts", "err", "请求校验失败。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg("/admin/accounts", "err", "未配置 OPENMU_PG_URL。");
    };
    if form.confirm_name.trim() != login.trim() {
        return redirect_with_msg(
            &format!("/admin/accounts/{}", urlencoding::encode(&login)),
            "err",
            "确认名称与目标账号不一致，已取消删除。",
        );
    }
    if state.openmu.has_operator_key() {
        if let Ok(true) = state.openmu.is_account_online(&login).await {
            return redirect_with_msg(
                &format!("/admin/accounts/{}", urlencoding::encode(&login)),
                "err",
                "该账号当前正在游戏中在线！请先点击「强制踢下线」再删除。",
            );
        }
    }
    let ip = client_ip(&state, &headers, addr);
    match pg.delete_account(&login).await {
        Ok((exact, char_count)) => {
            state.clear_account_snapshot(&exact);
            state
                .db
                .log_audit("永久删除游戏账号", &exact, &format!("连带删除 {char_count} 个角色与仓库/背包"), &ip)
                .await;
            redirect_with_msg(
                "/admin/accounts",
                "ok",
                &format!("已永久删除账号 {exact} 及其名下 {char_count} 个角色。"),
            )
        }
        Err(e) => redirect_with_msg(&format!("/admin/accounts/{}", urlencoding::encode(&login)), "err", &e),
    }
}

pub async fn admin_character_edit_get(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id_str): Path<String>,
    Query(q): Query<FlashQuery>,
) -> Response {
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    let (settings, db_stats_res) =
        tokio::join!(state.db.get_effective_settings(&state.cfg), state.db.get_stats());
    let db_stats = db_stats_res.unwrap_or_default();
    let ctx = make_admin_ctx(
        &state,
        &settings,
        "accounts",
        "角色管理",
        &admin_sess.csrf,
        db_stats.uncertain_logs,
    );
    let Some(ref pg) = state.pg else {
        return Html(views::admin_accounts_setup_page(&ctx, None)).into_response();
    };
    let Ok(char_id) = Uuid::parse_str(&id_str) else {
        return redirect_with_msg("/admin/accounts", "err", "无效的角色 ID。");
    };
    let data = match pg.get_character_detail(char_id).await {
        Ok(Some(v)) => v,
        Ok(None) => return redirect_with_msg("/admin/accounts", "err", "未找到该角色。"),
        Err(e) => return redirect_with_msg("/admin/accounts", "err", &e),
    };
    let online_res = if state.openmu.has_operator_key() && !data.0.login_name.is_empty() {
        Some(state.openmu.is_account_online(&data.0.login_name).await)
    } else {
        None
    };
    Html(views::admin_character_edit_page(
        &ctx,
        &data.0,
        &data.1,
        &data.2,
        online_res.as_ref().map(|r| r.as_ref().copied().map_err(|s| s.as_str())),
        q.ok.as_deref(),
        q.err.as_deref(),
    ))
    .into_response()
}

#[derive(Deserialize)]
pub struct UpdateCharacterForm {
    pub csrf: String,
    pub character_status: i32,
    pub hero_state: i32,
    pub pk_count: i32,
    pub level_up_points: i32,
    pub master_level_up_points: i32,
    pub inventory_extensions: i32,
    #[serde(default)]
    pub current_map_id: String,
    pub position_x: i16,
    pub position_y: i16,
    #[serde(default)]
    pub money: String,
    pub level: i32,
    pub master_level: i32,
    pub resets: i32,
    pub strength: i32,
    pub agility: i32,
    pub vitality: i32,
    pub energy: i32,
    pub leadership: i32,
}

pub async fn admin_character_update_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id_str): Path<String>,
    Form(form): Form<UpdateCharacterForm>,
) -> Response {
    let back = format!("/admin/characters/{id_str}");
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg("/admin/accounts", "err", "未配置 OPENMU_PG_URL。");
    };
    let Ok(char_id) = Uuid::parse_str(&id_str) else {
        return redirect_with_msg("/admin/accounts", "err", "无效的角色 ID。");
    };
    if !matches!(form.character_status, 0 | 1 | 32) {
        return redirect_with_msg(&back, "err", "无效的角色状态。");
    }
    if !(0..=6).contains(&form.hero_state) {
        return redirect_with_msg(&back, "err", "无效的红名状态。");
    }
    if state.openmu.has_operator_key() {
        if let Ok(Some((_, owner))) = pg.get_character_owner(char_id).await {
            if !owner.is_empty() {
                if let Ok(true) = state.openmu.is_account_online(&owner).await {
                    return redirect_with_msg(&back, "err", "该角色所属账号当前在线！请先踢下线后再修改属性。");
                }
            }
        }
    }
    let money = if form.money.trim().is_empty() {
        None
    } else {
        match form.money.trim().parse::<i32>() {
            Ok(v) if (0..=2_000_000_000).contains(&v) => Some(v),
            _ => return redirect_with_msg(&back, "err", "背包金币需在 0～2000000000 之间。"),
        }
    };
    let map_id = Uuid::parse_str(form.current_map_id.trim()).ok();
    let params = UpdateCharacterParams {
        character_status: form.character_status,
        hero_state: form.hero_state,
        pk_count: form.pk_count,
        level_up_points: form.level_up_points,
        master_level_up_points: form.master_level_up_points,
        inventory_extensions: form.inventory_extensions,
        current_map_id: map_id,
        position_x: form.position_x,
        position_y: form.position_y,
        money,
        stats: PgCharacterStats {
            level: form.level,
            master_level: form.master_level,
            resets: form.resets,
            strength: form.strength,
            agility: form.agility,
            vitality: form.vitality,
            energy: form.energy,
            leadership: form.leadership,
        },
    };
    let ip = client_ip(&state, &headers, addr);
    match pg.update_character(char_id, &params).await {
        Ok((cname, owner)) => {
            if !owner.is_empty() {
                state.clear_account_snapshot(&owner);
            }
            state
                .db
                .log_audit(
                    "编辑游戏角色",
                    &cname,
                    &format!("账号={owner} Lv={} M={} {}转 Zen={}", form.level, form.master_level, form.resets, form.money),
                    &ip,
                )
                .await;
            redirect_with_msg(&back, "ok", &format!("角色 {cname} 的属性与坐标已保存。"))
        }
        Err(e) => redirect_with_msg(&back, "err", &e),
    }
}

#[derive(Deserialize)]
pub struct CharQuickForm {
    pub csrf: String,
    #[serde(default)]
    pub back: String,
}

pub async fn admin_character_clear_pk_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id_str): Path<String>,
    Form(form): Form<CharQuickForm>,
) -> Response {
    let back = safe_admin_back(&form.back, &format!("/admin/characters/{id_str}"));
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg("/admin/accounts", "err", "未配置 OPENMU_PG_URL。");
    };
    let Ok(char_id) = Uuid::parse_str(&id_str) else {
        return redirect_with_msg(&back, "err", "无效的角色 ID。");
    };
    let ip = client_ip(&state, &headers, addr);
    match pg.clear_character_pk(char_id).await {
        Ok((cname, owner)) => {
            state.db.log_audit("一键洗红名", &cname, &format!("账号={owner}"), &ip).await;
            redirect_with_msg(&back, "ok", &format!("已将角色 {cname} 洗白（PK 清零）。"))
        }
        Err(e) => redirect_with_msg(&back, "err", &e),
    }
}

pub async fn admin_character_move_lorencia_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id_str): Path<String>,
    Form(form): Form<CharQuickForm>,
) -> Response {
    let back = safe_admin_back(&form.back, &format!("/admin/characters/{id_str}"));
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg("/admin/accounts", "err", "未配置 OPENMU_PG_URL。");
    };
    let Ok(char_id) = Uuid::parse_str(&id_str) else {
        return redirect_with_msg(&back, "err", "无效的角色 ID。");
    };
    let ip = client_ip(&state, &headers, addr);
    match pg.move_character_to_lorencia(char_id).await {
        Ok((cname, owner)) => {
            state.db.log_audit("角色回城传送", &cname, &format!("账号={owner} -> 勇者大陆 (125,125)"), &ip).await;
            redirect_with_msg(&back, "ok", &format!("已将角色 {cname} 传送至勇者大陆 (125,125)。"))
        }
        Err(e) => redirect_with_msg(&back, "err", &e),
    }
}

pub async fn admin_character_delete_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id_str): Path<String>,
    Form(form): Form<ConfirmDeleteForm>,
) -> Response {
    let back_err = format!("/admin/characters/{id_str}");
    let back_ok = safe_admin_back(&form.back, "/admin/accounts");
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg(&back_ok, "err", "请求校验失败。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg("/admin/accounts", "err", "未配置 OPENMU_PG_URL。");
    };
    let Ok(char_id) = Uuid::parse_str(&id_str) else {
        return redirect_with_msg(&back_ok, "err", "无效的角色 ID。");
    };
    let Ok(Some((char_name, owner))) = pg.get_character_owner(char_id).await else {
        return redirect_with_msg(&back_ok, "err", "未找到该角色。");
    };
    if form.confirm_name.trim() != char_name.trim() {
        return redirect_with_msg(&back_err, "err", "确认名称与角色名不一致，已取消删除。");
    }
    if state.openmu.has_operator_key() && !owner.is_empty() {
        if let Ok(true) = state.openmu.is_account_online(&owner).await {
            return redirect_with_msg(&back_ok, "err", "所属账号当前在线！请先踢下线再删除角色。");
        }
    }
    let ip = client_ip(&state, &headers, addr);
    match pg.delete_character(char_id).await {
        Ok((deleted_name, owner_login)) => {
            if !owner_login.is_empty() {
                state.clear_account_snapshot(&owner_login);
            }
            state
                .db
                .log_audit("永久删除游戏角色", &deleted_name, &format!("所属账号={owner_login}"), &ip)
                .await;
            redirect_with_msg(&back_ok, "ok", &format!("已永久删除角色「{deleted_name}」。"))
        }
        Err(e) => redirect_with_msg(&back_err, "err", &e),
    }
}

pub async fn admin_guild_disband_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id_str): Path<String>,
    Form(form): Form<ConfirmDeleteForm>,
) -> Response {
    let back = safe_admin_back(&form.back, "/admin/accounts");
    let Some(admin_sess) = get_admin_session(&state, &headers) else {
        return Redirect::to("/admin/login").into_response();
    };
    if !constant_time_str_eq(&admin_sess.csrf, &form.csrf) {
        return redirect_with_msg(&back, "err", "请求校验失败。");
    }
    let Some(ref pg) = state.pg else {
        return redirect_with_msg("/admin/accounts", "err", "未配置 OPENMU_PG_URL。");
    };
    let Ok(guild_id) = Uuid::parse_str(&id_str) else {
        return redirect_with_msg(&back, "err", "无效的战盟 ID。");
    };
    let ip = client_ip(&state, &headers, addr);
    match pg.disband_guild(guild_id, &form.confirm_name).await {
        Ok(gname) => {
            state.db.log_audit("解散战盟", &gname, "管理员强制解散", &ip).await;
            redirect_with_msg(&back, "ok", &format!("已解散战盟「{gname}」，现在可删除原盟主角色。"))
        }
        Err(e) => redirect_with_msg(&back, "err", &e),
    }
}
