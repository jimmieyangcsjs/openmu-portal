use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Utc;
use hmac::{Hmac, Mac};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSession {
    pub login_name: String,
    pub csrf: String,
    pub exp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminSession {
    pub csrf: String,
    pub exp: i64,
}

pub fn sign_token<T: Serialize>(secret: &[u8], payload: &T) -> Result<String, String> {
    let json = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
    let b64 = URL_SAFE_NO_PAD.encode(json);
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|e| e.to_string())?;
    mac.update(b64.as_bytes());
    let sig = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(format!("{b64}.{sig}"))
}

pub fn verify_token<T: for<'de> Deserialize<'de>>(secret: &[u8], token: &str) -> Option<T> {
    let (b64, sig_b64) = token.split_once('.')?;
    let provided_sig = URL_SAFE_NO_PAD.decode(sig_b64).ok()?;
    let mut mac = HmacSha256::new_from_slice(secret).ok()?;
    mac.update(b64.as_bytes());
    let expected_sig = mac.finalize().into_bytes();
    if provided_sig.as_slice().ct_eq(expected_sig.as_slice()).unwrap_u8() != 1 {
        return None;
    }
    let json = URL_SAFE_NO_PAD.decode(b64).ok()?;
    serde_json::from_slice(&json).ok()
}

pub fn new_random_hex(byte_len: usize) -> String {
    let mut buf = vec![0u8; byte_len];
    rand::rng().fill(&mut buf[..]);
    hex::encode(buf)
}

pub fn constant_time_str_eq(a: &str, b: &str) -> bool {
    let ha = Sha256::digest(a.as_bytes());
    let hb = Sha256::digest(b.as_bytes());
    ha.as_slice().ct_eq(hb.as_slice()).unwrap_u8() == 1
}

/// 生成易读、高熵的兑换码（去掉 0/O/1/I/L 易混字符）
pub fn generate_redeem_code(prefix: &str, groups: usize, group_len: usize) -> String {
    const ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
    let mut rng = rand::rng();
    let mut parts = Vec::with_capacity(groups);
    for _ in 0..groups {
        let mut g = String::with_capacity(group_len);
        for _ in 0..group_len {
            let idx = rng.random_range(0..ALPHABET.len());
            g.push(ALPHABET[idx] as char);
        }
        parts.push(g);
    }
    let body = parts.join("-");
    let clean_prefix = prefix.trim().to_ascii_uppercase();
    if clean_prefix.is_empty() {
        body
    } else if clean_prefix.ends_with('-') {
        format!("{clean_prefix}{body}")
    } else {
        format!("{clean_prefix}-{body}")
    }
}

pub fn now_unix() -> i64 {
    Utc::now().timestamp()
}

/// 内存滑动窗口限流器（按 IP + 场景）
pub struct RateLimiter {
    buckets: Mutex<HashMap<String, Vec<Instant>>>,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn allow(&self, key: &str, max_hits: usize, window: Duration) -> bool {
        let now = Instant::now();
        let mut map = self.buckets.lock().expect("rate limiter mutex poisoned");
        if map.len() > 10_000 {
            map.retain(|_, hits| hits.iter().any(|t| now.duration_since(*t) < window));
        }
        let hits = map.entry(key.to_string()).or_default();
        hits.retain(|t| now.duration_since(*t) < window);
        if hits.len() >= max_hits {
            return false;
        }
        hits.push(now);
        true
    }

    /// 仅检查是否未超限，不计数（适合“仅计失败次数”的登录限流）
    pub fn check(&self, key: &str, max_hits: usize, window: Duration) -> bool {
        let now = Instant::now();
        let mut map = self.buckets.lock().expect("rate limiter mutex poisoned");
        let Some(hits) = map.get_mut(key) else {
            return true;
        };
        hits.retain(|t| now.duration_since(*t) < window);
        hits.len() < max_hits
    }

    /// 手动记录一次命中（如登录密码错误）
    pub fn record(&self, key: &str, window: Duration) {
        let now = Instant::now();
        let mut map = self.buckets.lock().expect("rate limiter mutex poisoned");
        if map.len() > 10_000 {
            map.retain(|_, hits| hits.iter().any(|t| now.duration_since(*t) < window));
        }
        let hits = map.entry(key.to_string()).or_default();
        hits.retain(|t| now.duration_since(*t) < window);
        hits.push(now);
    }
}

/// 纯 Rust 内存 SVG 图形验证码（无需外部依赖，一次性消费 + 过期自动清理）
pub struct CaptchaStore {
    entries: Mutex<HashMap<String, (String, Instant)>>,
    ttl: Duration,
}

impl Default for CaptchaStore {
    fn default() -> Self {
        Self::new(Duration::from_secs(300))
    }
}

impl CaptchaStore {
    pub fn new(ttl: Duration) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            ttl,
        }
    }

    pub fn create(&self) -> (String, String) {
        const CHARS: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
        let mut rng = rand::rng();
        let mut answer = String::with_capacity(4);
        for _ in 0..4 {
            answer.push(CHARS[rng.random_range(0..CHARS.len())] as char);
        }
        let id = new_random_hex(12);
        let svg = render_captcha_svg(&answer);

        let now = Instant::now();
        let mut map = self.entries.lock().expect("captcha mutex poisoned");
        if map.len() > 4_000 {
            map.retain(|_, (_, exp)| *exp > now);
        }
        map.insert(id.clone(), (answer, now + self.ttl));
        (id, svg)
    }

    /// 校验并立即销毁验证码（防重放）
    pub fn verify_and_consume(&self, id: &str, input: &str) -> bool {
        let mut map = self.entries.lock().expect("captcha mutex poisoned");
        let Some((expected, exp)) = map.remove(id.trim()) else {
            return false;
        };
        if Instant::now() > exp {
            return false;
        }
        let normalized = input.trim().to_ascii_uppercase();
        constant_time_str_eq(&expected, &normalized)
    }
}

fn render_captcha_svg(text: &str) -> String {
    let mut rng = rand::rng();
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="132" height="44" viewBox="0 0 132 44">"#,
    );
    svg.push_str(r##"<rect width="132" height="44" rx="6" fill="#171922" stroke="#3a3322"/>"##);

    // 干扰线
    for _ in 0..5 {
        let x1 = rng.random_range(0..132);
        let y1 = rng.random_range(0..44);
        let x2 = rng.random_range(0..132);
        let y2 = rng.random_range(0..44);
        let colors = ["#6b5426", "#4b3b68", "#2d5d5a", "#5f3a2e"];
        let color = colors[rng.random_range(0..colors.len())];
        svg.push_str(&format!(
            r#"<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{color}" stroke-width="1.2" opacity="0.65"/>"#
        ));
    }
    // 噪点
    for _ in 0..18 {
        let cx = rng.random_range(4..128);
        let cy = rng.random_range(4..40);
        svg.push_str(&format!(
            r##"<circle cx="{cx}" cy="{cy}" r="1" fill="#d8b468" opacity="0.35"/>"##
        ));
    }
    // 字符
    let colors = ["#f2d28b", "#e8b95c", "#f5e3ba", "#d9a441"];
    for (i, ch) in text.chars().enumerate() {
        let x = 18 + (i as i32) * 27 + rng.random_range(-3..=3);
        let y = 30 + rng.random_range(-4..=4);
        let rot = rng.random_range(-18..=18);
        let color = colors[rng.random_range(0..colors.len())];
        svg.push_str(&format!(
            r#"<text x="{x}" y="{y}" fill="{color}" font-family="monospace,sans-serif" font-size="24" font-weight="700" transform="rotate({rot} {x} {y})">{ch}</text>"#
        ));
    }
    svg.push_str("</svg>");
    svg
}

/// 严格对齐 OpenMU AccountRegistration 规则
pub fn validate_login_name(name: &str) -> Result<(), &'static str> {
    let bytes = name.as_bytes();
    if bytes.len() < 3 || bytes.len() > 10 {
        return Err("账号长度必须为 3～10 个字符。");
    }
    if !bytes.iter().all(|b| (0x21..=0x7E).contains(b)) {
        return Err("账号只能包含英文字母、数字和可见英文符号（不含空格和中文）。");
    }
    Ok(())
}

pub fn validate_password(pwd: &str) -> Result<(), &'static str> {
    let bytes = pwd.as_bytes();
    if bytes.len() < 3 || bytes.len() > 20 {
        return Err("密码长度必须为 3～20 个字符。");
    }
    if !bytes.iter().all(|b| (0x20..=0x7E).contains(b)) {
        return Err("密码只能包含可见英文字符、数字和符号（不含中文）。");
    }
    Ok(())
}

pub fn validate_email(email: &str) -> Result<(), &'static str> {
    let e = email.trim();
    if e.is_empty() {
        return Ok(());
    }
    if e.len() > 120 || !e.contains('@') || !e.contains('.') || e.contains(' ') {
        return Err("邮箱格式不正确。");
    }
    Ok(())
}

/// 严格对齐 OpenMU-YANG ChineseLocalizationSupport.cs & mu-client-zh 0005-support-zh-cn-names 规则：
/// - 不可包含空白、控制字符或 U+FFFD；
/// - UTF-8 总字节数 ≤ 10（汉字占 3 字节，最多 3 个汉字）；
/// - 纯英文/数字需 3～10 个字符；
/// - 含中文时需 2～10 个字符，仅允许中英文字母与数字，且至少包含 1 个简体/CJK 汉字（U+4E00..=U+9FFF）。
pub fn validate_character_name_zh(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("角色名不能为空。");
    }
    if name.contains('\u{FFFD}') || name.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("角色名不可包含空格或控制字符。");
    }
    if name.len() > 10 {
        return Err("角色名过长：UTF-8 总长度不可超过 10 字节（最多 3 个汉字，或混合总计 ≤10 字节）。");
    }
    let is_cjk = |c: char| ('\u{4E00}'..='\u{9FFF}').contains(&c);
    let is_ascii_alnum = |c: char| c.is_ascii_alphanumeric();
    if !name.chars().all(|c| is_ascii_alnum(c) || is_cjk(c)) {
        return Err("角色名仅允许使用简体汉字（U+4E00~U+9FFF）、英文字母和数字，不可包含标点或特殊符号。");
    }
    let char_count = name.chars().count();
    let has_cjk = name.chars().any(is_cjk);
    if has_cjk {
        if !(2..=10).contains(&char_count) {
            return Err("含中文的角色名至少需要 2 个字符（最多 3 个汉字）。");
        }
    } else if !(3..=10).contains(&char_count) {
        return Err("纯英文/数字角色名长度需为 3～10 个字符。");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_roundtrip_and_tamper_rejected() {
        let secret = b"0123456789abcdef0123456789abcdef";
        let s = PlayerSession {
            login_name: "hero01".into(),
            csrf: "abc".into(),
            exp: now_unix() + 60,
        };
        let tok = sign_token(secret, &s).unwrap();
        let parsed: PlayerSession = verify_token(secret, &tok).unwrap();
        assert_eq!(parsed.login_name, "hero01");
        assert!(verify_token::<PlayerSession>(b"wrongwrongwrongwrongwrongwrong!!", &tok).is_none());
        let tampered = format!("{tok}x");
        assert!(verify_token::<PlayerSession>(secret, &tampered).is_none());
    }

    #[test]
    fn captcha_consumes_once() {
        let store = CaptchaStore::default();
        let (id, svg) = store.create();
        assert!(svg.starts_with("<svg"));
        let expected = store.entries.lock().unwrap().get(&id).unwrap().0.clone();
        assert!(store.verify_and_consume(&id, &expected.to_ascii_lowercase()));
        assert!(!store.verify_and_consume(&id, &expected));
    }

    #[test]
    fn failed_only_limiter_tracks_records_without_blocking_checks() {
        let limiter = RateLimiter::new();
        let win = Duration::from_secs(60);
        for _ in 0..8 {
            assert!(limiter.check("1.2.3.4:hero", 8, win));
        }
        for _ in 0..8 {
            limiter.record("1.2.3.4:hero", win);
        }
        assert!(!limiter.check("1.2.3.4:hero", 8, win));
        assert!(limiter.check("1.2.3.4:other", 8, win));
        assert!(limiter.check("5.6.7.8:hero", 8, win));
    }

    #[test]
    fn validate_character_name_zh_matches_openmu_utf8_rules() {
        assert!(validate_character_name_zh("小霸王").is_ok()); // 9 bytes, 3 chars
        assert!(validate_character_name_zh("勇者").is_ok()); // 6 bytes, 2 chars
        assert!(validate_character_name_zh("王1").is_ok()); // 4 bytes, 2 chars
        assert!(validate_character_name_zh("剑神999").is_ok()); // 9 bytes
        assert!(validate_character_name_zh("Hero01").is_ok());
        assert!(validate_character_name_zh("ABCDEFGHIJ").is_ok());

        assert!(validate_character_name_zh("小霸王啊").is_err()); // 12 bytes > 10
        assert!(validate_character_name_zh("小霸王12").is_err()); // 11 bytes > 10
        assert!(validate_character_name_zh("王").is_err()); // 1 char
        assert!(validate_character_name_zh("ab").is_err()); // 2 ASCII chars < 3
        assert!(validate_character_name_zh("Abcdefghijk").is_err()); // 11 ASCII > 10
        assert!(validate_character_name_zh("勇者 1").is_err()); // space
        assert!(validate_character_name_zh("勇者!").is_err()); // symbol
    }
}
