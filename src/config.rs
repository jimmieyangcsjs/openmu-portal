use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Config {
    pub listen_addr: SocketAddr,
    pub site_title: String,
    pub game_domain: String,
    pub game_port: u16,
    pub client_download_url: Option<String>,
    pub announcement: Option<String>,

    /// OpenMU 网站接口基础地址，例如 http://openmu-server:8080/api/website
    pub openmu_api_base: String,
    /// OpenMU 根地址（自动从 openmu_api_base 推导），例如 http://openmu-server:8080
    pub openmu_root_url: String,
    /// WebManager 角色的 API 密钥
    pub openmu_api_key: String,
    /// 可选：CashShop 角色的 API 密钥，用于个人中心与后台查询实时保存的币余额
    pub openmu_cashshop_key: Option<String>,
    /// 可选：Operator 角色的 API 密钥，用于后台全服公告、在线检测、封禁/解封与重置密码
    pub openmu_operator_key: Option<String>,
    /// 可选：OpenMU PostgreSQL 连接串，用于后台完整账号/角色查询、编辑与安全删除
    pub openmu_pg_url: Option<String>,
    /// 可选：OpenMU MCP 端点 URL（开启 OPENMU_MCP_ENABLED=true 或显式配置 OPENMU_MCP_URL 时启用，用于内存级实时地图玩家监控）
    pub openmu_mcp_url: Option<String>,
    pub openmu_timeout_secs: u64,

    /// 兑换码管理员密码（明文仅从环境变量读取，内存中以 SHA-256 摘要做常量时间比对）
    pub admin_password: String,
    /// 会话签名密钥（至少 32 字节）
    pub session_secret: Vec<u8>,
    /// Cookie 是否启用 Secure（经 NPM HTTPS 访问时建议 true）
    pub cookie_secure: bool,
    /// 是否信任反代传递的 X-Forwarded-For / X-Real-IP（NPM 反代时建议 true）
    pub trust_proxy: bool,
    /// SQLite 文件路径
    pub database_path: PathBuf,
    /// 会话有效期（小时）
    pub session_ttl_hours: i64,
    /// 是否开放玩家自助注册
    pub allow_registration: bool,

    /// 启动器 API：聊天服务器端口（随登录后目标一并下发）
    pub launcher_chat_port: u16,
    /// 启动器 API：允许本地多开客户端数量上限（默认 5）
    pub launcher_max_clients: u32,
    /// 启动器 API：最新启动器版本号
    pub launcher_latest_version: String,
    /// 启动器 API：最低强制更新启动器版本号（低于此版本硬拦截启动）
    pub launcher_min_version: String,
    /// 启动器 API：差异补丁与 manifest.json 所在目录（可选）
    pub launcher_patch_dir: Option<PathBuf>,
    /// 启动器 API：强制更新时引导玩家下载新版本的链接（可选）
    pub launcher_download_url: Option<String>,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let _ = dotenvy::dotenv();

        let listen_raw = env_or("LISTEN_ADDR", "0.0.0.0:3000");
        let listen_addr: SocketAddr = listen_raw
            .parse()
            .map_err(|e| format!("LISTEN_ADDR 格式无效 ({listen_raw}): {e}"))?;

        let site_title = env_or("SITE_TITLE", "奇迹MU 玩家门户");
        let game_domain = env_or("GAME_DOMAIN", "mu.example.com");
        let game_port: u16 = env_or("GAME_PORT", "44406")
            .parse()
            .map_err(|e| format!("GAME_PORT 格式无效: {e}"))?;

        let client_download_url = env_opt("CLIENT_DOWNLOAD_URL");
        let announcement = env_opt("ANNOUNCEMENT");

        let openmu_api_base = env_or("OPENMU_API_BASE", "http://openmu-server:8080/api/website")
            .trim_end_matches('/')
            .to_string();

        let openmu_root_url = env_opt("OPENMU_ROOT_URL")
            .map(|s| s.trim_end_matches('/').to_string())
            .unwrap_or_else(|| derive_root_url(&openmu_api_base));

        let openmu_api_key = env_required("OPENMU_API_KEY")?;
        let openmu_cashshop_key = env_opt("OPENMU_CASHSHOP_KEY");
        let openmu_operator_key = env_opt("OPENMU_OPERATOR_KEY");
        let openmu_pg_url = env_opt("OPENMU_PG_URL");
        let openmu_mcp_enabled = parse_bool(&env_or("OPENMU_MCP_ENABLED", "false"));
        let openmu_mcp_url = derive_mcp_url(
            &openmu_root_url,
            openmu_mcp_enabled,
            env_opt("OPENMU_MCP_URL").as_deref(),
        );
        let openmu_timeout_secs: u64 = env_or("OPENMU_TIMEOUT_SECS", "10")
            .parse()
            .unwrap_or(10)
            .clamp(3, 60);

        let admin_password = env_required("ADMIN_PASSWORD")?;
        if admin_password.len() < 8 {
            return Err("ADMIN_PASSWORD 长度至少需要 8 位".to_string());
        }

        let session_secret_str = env_required("SESSION_SECRET")?;
        if session_secret_str.len() < 32 {
            return Err("SESSION_SECRET 长度至少需要 32 个字符".to_string());
        }

        let cookie_secure = parse_bool(&env_or("COOKIE_SECURE", "true"));
        let trust_proxy = parse_bool(&env_or("TRUST_PROXY", "true"));
        let allow_registration = parse_bool(&env_or("ALLOW_REGISTRATION", "true"));

        let database_path = PathBuf::from(env_or("DATABASE_PATH", "/data/portal.db"));
        let session_ttl_hours: i64 = env_or("SESSION_TTL_HOURS", "24")
            .parse()
            .unwrap_or(24)
            .clamp(1, 168);

        let launcher_chat_port: u16 = env_or("LAUNCHER_CHAT_PORT", "45980")
            .parse()
            .map_err(|e| format!("LAUNCHER_CHAT_PORT 格式无效: {e}"))?;
        let launcher_max_clients: u32 = env_or("LAUNCHER_MAX_CLIENTS", "5")
            .parse()
            .unwrap_or(5)
            .clamp(1, 32);
        let launcher_latest_version = env_or("LAUNCHER_LATEST_VERSION", "1.0.0");
        let launcher_min_version = env_or("LAUNCHER_MIN_VERSION", "1.0.0");
        let launcher_patch_dir = env_opt("LAUNCHER_PATCH_DIR").map(PathBuf::from);
        let launcher_download_url = env_opt("LAUNCHER_DOWNLOAD_URL")
            .or_else(|| client_download_url.clone());

        Ok(Self {
            listen_addr,
            site_title,
            game_domain,
            game_port,
            client_download_url,
            announcement,
            openmu_api_base,
            openmu_root_url,
            openmu_api_key,
            openmu_cashshop_key,
            openmu_operator_key,
            openmu_pg_url,
            openmu_mcp_url,
            openmu_timeout_secs,
            admin_password,
            session_secret: session_secret_str.into_bytes(),
            cookie_secure,
            trust_proxy,
            database_path,
            session_ttl_hours,
            allow_registration,
            launcher_chat_port,
            launcher_max_clients,
            launcher_latest_version,
            launcher_min_version,
            launcher_patch_dir,
            launcher_download_url,
        })
    }
}

fn env_or(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn env_opt(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn env_required(key: &str) -> Result<String, String> {
    env_opt(key).ok_or_else(|| format!("缺少必填环境变量: {key}"))
}

fn parse_bool(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn derive_root_url(api_base: &str) -> String {
    if let Some(pos) = api_base.find("/api/") {
        api_base[..pos].trim_end_matches('/').to_string()
    } else if let Some(stripped) = api_base.strip_suffix("/api") {
        stripped.trim_end_matches('/').to_string()
    } else {
        api_base.trim_end_matches('/').to_string()
    }
}

fn derive_mcp_url(root_url: &str, enabled: bool, explicit_url: Option<&str>) -> Option<String> {
    if let Some(custom) = explicit_url.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(custom.trim_end_matches('/').to_string());
    }
    if enabled {
        Some(format!("{}/mcp", root_url.trim_end_matches('/')))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{derive_mcp_url, derive_root_url};

    #[test]
    fn derives_root_url_from_website_api() {
        assert_eq!(
            derive_root_url("http://openmu-server:8080/api/website"),
            "http://openmu-server:8080"
        );
        assert_eq!(
            derive_root_url("http://10.0.0.100:8080/api"),
            "http://10.0.0.100:8080"
        );
    }

    #[test]
    fn derives_mcp_url_when_enabled() {
        assert_eq!(
            derive_mcp_url("http://openmu-server:8080", true, None),
            Some("http://openmu-server:8080/mcp".to_string())
        );
        assert_eq!(derive_mcp_url("http://openmu-server:8080", false, None), None);
        assert_eq!(
            derive_mcp_url("http://openmu-server:8080", false, Some("http://custom:9000/mcp/")),
            Some("http://custom:9000/mcp".to_string())
        );
    }
}
