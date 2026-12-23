//! 启动器专用公开 JSON API（`/api/launcher/*`）。
//!
//! 安全边界：
//! - 绝不返回或暴露任何 OpenMU API Key / 管理员凭据。
//! - `/api/launcher/bootstrap` 绝不含真实游戏服务器域名或端口。
//! - 游戏连接目标仅在 `POST /api/launcher/login` 认证成功后经 HTTPS + XOR/Base64 混淆下发。
//! - 登录接口免验证码，改用 IP 总限流（20 次 / 5 分钟）+ `(IP, login_name)` 仅计失败次数限流（8 次 / 5 分钟）。
//! - 注册接口保留一次性图形验证码与 `allow_registration` 开关。
//! - 网页端既有 `/login`、`/register` 路由与策略完全不受影响。

use axum::extract::{ConnectInfo, Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Component, Path as FsPath, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::handlers::{client_ip, AppState};
use crate::i18n::{class_name_zh, event_name_zh_with, server_name_zh};
use crate::openmu::{LoginOutcome, RegisterOutcome};
use crate::security::{validate_email, validate_login_name, validate_password};
use crate::views::captcha_data_uri;

const BOOTSTRAP_CACHE_TTL: Duration = Duration::from_secs(12);
const LOGIN_IP_LIMIT: usize = 20;
const LOGIN_FAIL_LIMIT: usize = 8;
const LOGIN_WINDOW: Duration = Duration::from_secs(300);
const REGISTER_IP_LIMIT: usize = 8;
const REGISTER_WINDOW: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Serialize)]
pub struct LauncherBootstrap {
    pub online_players: i64,
    pub servers: Vec<LauncherServerLine>,
    pub announcements: Vec<LauncherAnnouncement>,
    pub events: Vec<LauncherEvent>,
    pub top_characters: Vec<LauncherRankingEntry>,
    pub launcher_config: LauncherConfigInfo,
    pub fetched_at_utc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LauncherServerLine {
    pub id: i32,
    pub name: String,
    pub is_online: bool,
    pub players: i64,
    pub max_players: i64,
    pub load_percent: u8,
    pub load_level: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct LauncherAnnouncement {
    pub id: i64,
    pub title: String,
    pub content: String,
    pub category: String,
    pub pinned: bool,
    pub published_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LauncherEvent {
    pub server_id: i32,
    pub server_name: String,
    pub id: String,
    pub name: String,
    pub next_start_utc: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LauncherRankingEntry {
    pub rank: i32,
    pub name: String,
    pub class_name: String,
    pub level: i32,
    pub master_level: i32,
    pub resets: i32,
    pub guild_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LauncherConfigInfo {
    pub latest_version: String,
    pub min_version: String,
    pub manifest_url: Option<String>,
    pub download_url: Option<String>,
    pub register_enabled: bool,
    pub max_clients: u32,
}

#[derive(Serialize)]
pub struct LauncherCaptchaResp {
    pub id: String,
    pub svg_data_uri: String,
}

#[derive(Deserialize)]
pub struct LauncherLoginReq {
    pub login_name: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ObfuscatedTarget {
    pub encoded: String,
    pub mask: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlainLaunchTarget {
    pub server_host: String,
    pub server_port: u16,
    pub chat_server_port: u16,
    pub relay: String,
}

#[derive(Serialize)]
pub struct LauncherLoginResp {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<ObfuscatedTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Deserialize)]
pub struct LauncherRegisterReq {
    pub login_name: String,
    pub password: String,
    #[serde(default)]
    pub email: String,
    pub captcha_id: String,
    pub captcha_code: String,
}

#[derive(Serialize)]
pub struct LauncherRegisterResp {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn compute_load(is_online: bool, players: i64, max_players: i64) -> (u8, &'static str) {
    if !is_online {
        return (0, "offline");
    }
    if max_players <= 0 {
        return (0, "smooth");
    }
    let ratio = (players.max(0) as f64) / (max_players as f64);
    let pct = (ratio * 100.0).round().clamp(0.0, 100.0) as u8;
    let level = if ratio < 0.5 {
        "smooth"
    } else if ratio < 0.8 {
        "busy"
    } else {
        "crowded"
    };
    (pct, level)
}

pub fn encode_target(target: &PlainLaunchTarget) -> Result<ObfuscatedTarget, String> {
    let json = serde_json::to_vec(target).map_err(|e| e.to_string())?;
    let mut mask = [0u8; 16];
    rand::rng().fill(&mut mask);
    let xored: Vec<u8> = json
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ mask[i % mask.len()])
        .collect();
    Ok(ObfuscatedTarget {
        encoded: STANDARD.encode(xored),
        mask: STANDARD.encode(mask),
    })
}

#[cfg(test)]
pub fn decode_target(obf: &ObfuscatedTarget) -> Result<PlainLaunchTarget, String> {
    let xored = STANDARD.decode(&obf.encoded).map_err(|e| e.to_string())?;
    let mask = STANDARD.decode(&obf.mask).map_err(|e| e.to_string())?;
    if mask.is_empty() {
        return Err("empty mask".into());
    }
    let plain: Vec<u8> = xored
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ mask[i % mask.len()])
        .collect();
    serde_json::from_slice(&plain).map_err(|e| e.to_string())
}

pub fn resolve_safe_patch_path(root: &FsPath, requested: &str) -> Option<PathBuf> {
    let trimmed = requested.trim_start_matches('/');
    if trimmed.is_empty()
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.contains(':')
    {
        return None;
    }
    let rel = FsPath::new(trimmed);
    for comp in rel.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return None,
        }
    }
    let canon_root = root.canonicalize().ok()?;
    let candidate = canon_root.join(rel).canonicalize().ok()?;
    if !candidate.starts_with(&canon_root) || !candidate.is_file() {
        return None;
    }
    Some(candidate)
}

pub async fn bootstrap_get(State(state): State<Arc<AppState>>) -> Response {
    if let Some((cached, ts)) = state
        .launcher_cache
        .lock()
        .expect("launcher cache poisoned")
        .as_ref()
        .filter(|(_, ts)| ts.elapsed() < BOOTSTRAP_CACHE_TTL)
        .cloned()
    {
        let _ = ts;
        return (
            [(header::CACHE_CONTROL, "public, max-age=10")],
            Json(cached),
        )
            .into_response();
    }

    let settings = state.db.get_effective_settings(&state.cfg).await;
    let (status_res, events_res, announcements_res, top_res, overrides_res) = tokio::join!(
        state.openmu.status(),
        state.openmu.events(),
        state.db.list_public_announcements(10),
        state.openmu.ranking(3, None),
        state.db.load_i18n_override_map(),
    );

    let overrides = overrides_res.unwrap_or_default();
    let (online_players, servers, status_error) = match status_res {
        Ok(st) => {
            let lines = st
                .servers
                .into_iter()
                .map(|s| {
                    let (load_percent, load_level) =
                        compute_load(s.is_online, s.players, s.maximum_players);
                    LauncherServerLine {
                        id: s.id,
                        name: server_name_zh(&s.name),
                        is_online: s.is_online,
                        players: s.players,
                        max_players: s.maximum_players,
                        load_percent,
                        load_level,
                    }
                })
                .collect();
            (st.players, lines, None)
        }
        Err(e) => (0, Vec::new(), Some(e)),
    };

    let announcements = announcements_res
        .unwrap_or_default()
        .into_iter()
        .map(|a| LauncherAnnouncement {
            id: a.id,
            title: a.title,
            content: a.content,
            category: a.category,
            pinned: a.pinned != 0,
            published_at: a.updated_at,
        })
        .collect();

    let mut events = Vec::new();
    if let Ok(server_events) = events_res {
        for se in server_events {
            let sname = server_name_zh(&se.server_name);
            for ev in se.events {
                events.push(LauncherEvent {
                    server_id: se.server_id,
                    server_name: sname.clone(),
                    id: ev.id,
                    name: event_name_zh_with(&ev.name, &overrides),
                    next_start_utc: ev.next_start_utc,
                });
            }
        }
        events.sort_by(|a, b| a.next_start_utc.cmp(&b.next_start_utc));
    }

    let top_characters = top_res
        .unwrap_or_default()
        .into_iter()
        .map(|r| LauncherRankingEntry {
            rank: r.rank,
            name: r.name,
            class_name: class_name_zh(&r.class_name),
            level: r.level,
            master_level: r.master_level,
            resets: r.resets,
            guild_name: r.guild_name,
        })
        .collect();

    let manifest_url = state
        .cfg
        .launcher_patch_dir
        .as_ref()
        .map(|_| "/api/launcher/manifest".to_string());

    let payload = LauncherBootstrap {
        online_players,
        servers,
        announcements,
        events,
        top_characters,
        launcher_config: LauncherConfigInfo {
            latest_version: state.cfg.launcher_latest_version.clone(),
            min_version: state.cfg.launcher_min_version.clone(),
            manifest_url,
            download_url: state.cfg.launcher_download_url.clone(),
            register_enabled: settings.allow_registration,
            max_clients: state.cfg.launcher_max_clients,
        },
        fetched_at_utc: chrono::Utc::now().to_rfc3339(),
        status_error,
    };

    *state
        .launcher_cache
        .lock()
        .expect("launcher cache poisoned") = Some((payload.clone(), Instant::now()));

    (
        [(header::CACHE_CONTROL, "public, max-age=10")],
        Json(payload),
    )
        .into_response()
}

pub async fn captcha_get(State(state): State<Arc<AppState>>) -> Json<LauncherCaptchaResp> {
    let (id, svg) = state.captcha.create();
    Json(LauncherCaptchaResp {
        id,
        svg_data_uri: captcha_data_uri(&svg),
    })
}

pub async fn login_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<LauncherLoginReq>,
) -> Response {
    let ip = client_ip(&state, &headers, addr);
    if !state
        .limiter
        .allow(&format!("launcher_login_ip:{ip}"), LOGIN_IP_LIMIT, LOGIN_WINDOW)
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(LauncherLoginResp {
                ok: false,
                login_name: None,
                target: None,
                error: Some("登录尝试过于频繁，请 5 分钟后再试。".into()),
            }),
        )
            .into_response();
    }

    let login = req.login_name.trim();
    if login.is_empty() || req.password.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(LauncherLoginResp {
                ok: false,
                login_name: None,
                target: None,
                error: Some("请输入游戏账号和密码。".into()),
            }),
        )
            .into_response();
    }

    let fail_key = format!("launcher_login_fail:{ip}:{}", login.to_ascii_lowercase());
    if !state.limiter.check(&fail_key, LOGIN_FAIL_LIMIT, LOGIN_WINDOW) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(LauncherLoginResp {
                ok: false,
                login_name: None,
                target: None,
                error: Some("该账号密码错误次数过多，请 5 分钟后再试。".into()),
            }),
        )
            .into_response();
    }

    match state.openmu.login(login, &req.password).await {
        LoginOutcome::Succeeded(acc) => {
            let plain_target = PlainLaunchTarget {
                server_host: state.cfg.game_domain.clone(),
                server_port: state.cfg.game_port,
                chat_server_port: state.cfg.launcher_chat_port,
                relay: String::new(),
            };
            let target = match encode_target(&plain_target) {
                Ok(t) => t,
                Err(_) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(LauncherLoginResp {
                            ok: false,
                            login_name: None,
                            target: None,
                            error: Some("生成连接凭证失败，请稍后重试。".into()),
                        }),
                    )
                        .into_response()
                }
            };
            (
                StatusCode::OK,
                Json(LauncherLoginResp {
                    ok: true,
                    login_name: Some(acc.login_name),
                    target: Some(target),
                    error: None,
                }),
            )
                .into_response()
        }
        LoginOutcome::InvalidCredentials => {
            state.limiter.record(&fail_key, LOGIN_WINDOW);
            (
                StatusCode::UNAUTHORIZED,
                Json(LauncherLoginResp {
                    ok: false,
                    login_name: None,
                    target: None,
                    error: Some("账号不存在或密码错误。".into()),
                }),
            )
                .into_response()
        }
        LoginOutcome::LockedOut(secs) => {
            let msg = match secs {
                Some(s) => format!("密码错误次数过多，账号已临时锁定，请 {s} 秒后再试。"),
                None => "密码错误次数过多，账号已临时锁定，请稍后再试。".to_string(),
            };
            (
                StatusCode::TOO_MANY_REQUESTS,
                Json(LauncherLoginResp {
                    ok: false,
                    login_name: None,
                    target: None,
                    error: Some(msg),
                }),
            )
                .into_response()
        }
        LoginOutcome::Error(m) => (
            StatusCode::BAD_GATEWAY,
            Json(LauncherLoginResp {
                ok: false,
                login_name: None,
                target: None,
                error: Some(m),
            }),
        )
            .into_response(),
    }
}

pub async fn register_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<LauncherRegisterReq>,
) -> Response {
    let settings = state.db.get_effective_settings(&state.cfg).await;
    if !settings.allow_registration {
        return (
            StatusCode::FORBIDDEN,
            Json(LauncherRegisterResp {
                ok: false,
                message: None,
                error: Some(settings.register_closed_message),
            }),
        )
            .into_response();
    }

    let ip = client_ip(&state, &headers, addr);
    if !state
        .limiter
        .allow(&format!("reg:{ip}"), REGISTER_IP_LIMIT, REGISTER_WINDOW)
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(LauncherRegisterResp {
                ok: false,
                message: None,
                error: Some("注册操作过于频繁，请 10 分钟后再试。".into()),
            }),
        )
            .into_response();
    }

    if !state
        .captcha
        .verify_and_consume(&req.captcha_id, &req.captcha_code)
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(LauncherRegisterResp {
                ok: false,
                message: None,
                error: Some("验证码错误或已过期，请刷新后重试。".into()),
            }),
        )
            .into_response();
    }

    let login = req.login_name.trim();
    if let Err(e) = validate_login_name(login) {
        return bad_reg(StatusCode::BAD_REQUEST, e);
    }
    if let Err(e) = validate_password(&req.password) {
        return bad_reg(StatusCode::BAD_REQUEST, e);
    }
    if let Err(e) = validate_email(&req.email) {
        return bad_reg(StatusCode::BAD_REQUEST, e);
    }

    match state
        .openmu
        .register(login, &req.password, Some(&req.email))
        .await
    {
        RegisterOutcome::Created => (
            StatusCode::OK,
            Json(LauncherRegisterResp {
                ok: true,
                message: Some("注册成功！请使用新账号登录。".into()),
                error: None,
            }),
        )
            .into_response(),
        RegisterOutcome::Conflict => {
            bad_reg(StatusCode::CONFLICT, "该游戏账号已被注册，请换一个账号名。")
        }
        RegisterOutcome::Invalid(m) => bad_reg(StatusCode::BAD_REQUEST, &m),
        RegisterOutcome::Error(m) => bad_reg(StatusCode::BAD_GATEWAY, &m),
    }
}

fn bad_reg(code: StatusCode, msg: &str) -> Response {
    (
        code,
        Json(LauncherRegisterResp {
            ok: false,
            message: None,
            error: Some(msg.to_string()),
        }),
    )
        .into_response()
}

pub async fn manifest_get(State(state): State<Arc<AppState>>) -> Response {
    let Some(ref dir) = state.cfg.launcher_patch_dir else {
        return (StatusCode::NOT_FOUND, "manifest not configured").into_response();
    };
    let Some(file) = resolve_safe_patch_path(dir, "manifest.json") else {
        return (StatusCode::NOT_FOUND, "manifest not found").into_response();
    };
    match tokio::fs::read(&file).await {
        Ok(bytes) => (
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json; charset=utf-8"),
                ),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("no-cache"),
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "manifest unreadable").into_response(),
    }
}

pub async fn file_get(
    State(state): State<Arc<AppState>>,
    Path(rel_path): Path<String>,
) -> Response {
    let Some(ref dir) = state.cfg.launcher_patch_dir else {
        return (StatusCode::NOT_FOUND, "patch dir not configured").into_response();
    };
    if rel_path.eq_ignore_ascii_case("manifest.json") {
        return (StatusCode::NOT_FOUND, "use /api/launcher/manifest").into_response();
    }
    let Some(file) = resolve_safe_patch_path(dir, &rel_path) else {
        return (StatusCode::NOT_FOUND, "file not found").into_response();
    };
    match tokio::fs::read(&file).await {
        Ok(bytes) => (
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/octet-stream"),
                ),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=300"),
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "file unreadable").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_server_load_levels() {
        assert_eq!(compute_load(false, 10, 100), (0, "offline"));
        assert_eq!(compute_load(true, 0, 0), (0, "smooth"));
        assert_eq!(compute_load(true, 20, 100), (20, "smooth"));
        assert_eq!(compute_load(true, 49, 100), (49, "smooth"));
        assert_eq!(compute_load(true, 50, 100), (50, "busy"));
        assert_eq!(compute_load(true, 79, 100), (79, "busy"));
        assert_eq!(compute_load(true, 80, 100), (80, "crowded"));
        assert_eq!(compute_load(true, 120, 100), (100, "crowded"));
    }

    #[test]
    fn target_obfuscation_roundtrips_without_plaintext_leak() {
        let plain = PlainLaunchTarget {
            server_host: "game.example.invalid".into(),
            server_port: 44406,
            chat_server_port: 45980,
            relay: String::new(),
        };
        let obf = encode_target(&plain).unwrap();
        assert!(!obf.encoded.contains("game.example.invalid"));
        assert!(!obf.encoded.contains("44406"));
        let decoded = decode_target(&obf).unwrap();
        assert_eq!(decoded, plain);
    }

    #[test]
    fn patch_path_resolver_blocks_traversal_and_allows_nested_file() {
        let base = std::env::temp_dir().join(format!("mu-portal-patch-{}", uuid::Uuid::new_v4()));
        let nested = base.join("Override").join("Data");
        std::fs::create_dir_all(&nested).unwrap();
        let file = nested.join("test.json");
        std::fs::write(&file, b"{}").unwrap();

        assert!(resolve_safe_patch_path(&base, "Override/Data/test.json").is_some());
        assert!(resolve_safe_patch_path(&base, "../secret.txt").is_none());
        assert!(resolve_safe_patch_path(&base, "Override/../../secret.txt").is_none());
        assert!(resolve_safe_patch_path(&base, "Override\\Data\\test.json").is_none());
        assert!(resolve_safe_patch_path(&base, "C:/Windows/win.ini").is_none());
        assert!(resolve_safe_patch_path(&base, "Override/Data").is_none());
        assert!(resolve_safe_patch_path(&base, "").is_none());

        let _ = std::fs::remove_dir_all(&base);
    }
}
