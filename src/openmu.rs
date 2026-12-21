use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::config::Config;

#[derive(Clone)]
pub struct OpenMuClient {
    http: Client,
    api_base: String,
    root_url: String,
    mcp_url: Option<String>,
    api_key: String,
    cashshop_key: Option<String>,
    operator_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct OperatorServerStatus {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub players: i64,
    #[serde(default)]
    pub players_list: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct McpLivePlayer {
    pub account: String,
    #[serde(default)]
    pub server_id: i32,
    #[serde(default)]
    pub live_data_available: bool,
    pub character: Option<String>,
    pub map: Option<i32>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub level: Option<i32>,
    pub guild_id: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    #[serde(default)]
    pub players: i64,
    #[serde(default)]
    pub servers: Vec<GameServerStatus>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct GameServerStatus {
    pub id: i32,
    pub name: String,
    pub is_online: bool,
    pub players: i64,
    pub maximum_players: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebsiteAccount {
    pub login_name: String,
    pub state: String,
    pub is_online: bool,
    #[serde(default)]
    pub is_offline_leveling: bool,
    #[serde(default)]
    pub characters: Vec<CharacterSummary>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct CharacterSummary {
    pub name: String,
    pub class_name: String,
    pub level: i32,
    #[serde(default)]
    pub master_level: i32,
    #[serde(default)]
    pub resets: i32,
    #[serde(default)]
    pub money: i64,
    pub map_number: Option<i32>,
    pub map_name: Option<String>,
    #[serde(default)]
    pub position_x: i32,
    #[serde(default)]
    pub position_y: i32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebsiteCharacter {
    pub name: String,
    pub class_name: String,
    pub level: i32,
    #[serde(default)]
    pub master_level: i32,
    #[serde(default)]
    pub resets: i32,
    pub guild_name: Option<String>,
    #[serde(default)]
    pub equipped_items: Vec<WebsiteItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct WebsiteItem {
    pub slot: i32,
    #[serde(default)]
    pub group: i32,
    #[serde(default)]
    pub number: i32,
    pub name: String,
    #[serde(default)]
    pub level: i32,
    #[serde(default)]
    pub is_excellent: bool,
    #[serde(default)]
    pub is_ancient: bool,
    #[serde(default)]
    pub sockets: i32,
    #[serde(default)]
    pub has_skill: bool,
    pub ancient_set_name: Option<String>,
    #[serde(default)]
    pub options: Vec<WebsiteItemOption>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct WebsiteItemOption {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub number: i32,
    #[serde(default)]
    pub level: i32,
    pub attribute: Option<String>,
    pub value: Option<f32>,
    pub aggregate: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingEntry {
    pub rank: i32,
    pub name: String,
    pub class_name: String,
    pub level: i32,
    #[serde(default)]
    pub master_level: i32,
    #[serde(default)]
    pub resets: i32,
    pub guild_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct MiniGameRanking {
    pub mini_game_type: Option<String>,
    #[serde(default)]
    pub available_types: Vec<String>,
    pub days: Option<i32>,
    #[serde(default)]
    pub entries: Vec<MiniGameEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiniGameEntry {
    pub rank: i32,
    pub character_name: String,
    pub class_name: String,
    pub total_score: i64,
    pub best_score: i32,
    pub game_count: i32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct ServerEvents {
    pub server_id: i32,
    pub server_name: String,
    #[serde(default)]
    pub events: Vec<ScheduledEvent>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct ScheduledEvent {
    pub id: String,
    pub name: String,
    pub next_start_utc: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct CashShopSummary {
    pub login_name: String,
    #[serde(rename = "wCoinC")]
    pub w_coin_c: i64,
    #[serde(rename = "wCoinP")]
    pub w_coin_p: i64,
    pub goblin_points: i64,
    #[serde(default)]
    pub grants: Vec<CashShopGrantInfo>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct CashShopGrantInfo {
    pub id: String,
    pub coin_type: String,
    pub amount: i32,
    pub reason: Option<String>,
    pub granted_by: Option<String>,
    pub reference: Option<String>,
    pub created_at: String,
    pub applied_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RegisterPayload<'a> {
    login_name: &'a str,
    password: &'a str,
    e_mail: Option<&'a str>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LoginPayload<'a> {
    login_name: &'a str,
    password: &'a str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PasswordChangePayload<'a> {
    current_password: &'a str,
    new_password: &'a str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GrantPayload<'a> {
    coin_type: &'a str,
    amount: i32,
    reason: &'a str,
    reference: &'a str,
}

#[derive(Debug)]
pub enum RegisterOutcome {
    Created,
    Conflict,
    Invalid(String),
    Error(String),
}

#[derive(Debug)]
pub enum LoginOutcome {
    Succeeded(WebsiteAccount),
    InvalidCredentials,
    LockedOut(Option<u64>),
    Error(String),
}

#[derive(Debug)]
pub enum PasswordChangeOutcome {
    Changed,
    AccountOnline,
    OfflineLeveling,
    InvalidCredentials,
    LockedOut(Option<u64>),
    Invalid(String),
    Unavailable,
    Error(String),
}

#[derive(Debug)]
pub enum GrantOutcome {
    Granted(Option<String>),
    AlreadyGranted(Option<String>),
    /// 4xx 确定性失败：可安全回滚兑换码名额
    Rejected(String),
    /// 网络超时 / 5xx：可能已发币也可能未发币，保留名额并待重试
    Uncertain(String),
}

impl OpenMuClient {
    pub fn new(cfg: &Config) -> Result<Self, String> {
        let http = Client::builder()
            .timeout(Duration::from_secs(cfg.openmu_timeout_secs))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))?;
        Ok(Self {
            http,
            api_base: cfg.openmu_api_base.clone(),
            root_url: cfg.openmu_root_url.clone(),
            mcp_url: cfg.openmu_mcp_url.clone(),
            api_key: cfg.openmu_api_key.clone(),
            cashshop_key: cfg.openmu_cashshop_key.clone(),
            operator_key: cfg.openmu_operator_key.clone(),
        })
    }

    pub fn has_mcp_url(&self) -> bool {
        self.mcp_url.is_some() && self.operator_key.is_some()
    }

    pub fn has_cashshop_balance_key(&self) -> bool {
        self.cashshop_key.is_some()
    }

    pub fn has_operator_key(&self) -> bool {
        self.operator_key.is_some()
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.api_base)
    }

    fn parse_retry_after(resp: &reqwest::Response) -> Option<u64> {
        resp.headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
    }

    pub async fn status(&self) -> Result<ServerStatus, String> {
        let resp = self
            .http
            .get(self.url("/status"))
            .header("X-Api-Key", &self.api_key)
            .send()
            .await
            .map_err(|e| format!("无法连接 OpenMU 服务: {e}"))?;
        if !resp.status().is_success() {
            return Err(format_http_err("读取服务器状态", resp.status()));
        }
        resp.json::<ServerStatus>()
            .await
            .map_err(|e| format!("解析服务器状态失败: {e}"))
    }

    pub async fn register(&self, login_name: &str, password: &str, email: Option<&str>) -> RegisterOutcome {
        let clean_email = email.map(str::trim).filter(|s| !s.is_empty());
        let resp = match self
            .http
            .post(self.url("/accounts"))
            .header("X-Api-Key", &self.api_key)
            .json(&RegisterPayload {
                login_name,
                password,
                e_mail: clean_email,
            })
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return RegisterOutcome::Error(format!("无法连接游戏服务器：{e}")),
        };
        match resp.status() {
            StatusCode::CREATED | StatusCode::OK => RegisterOutcome::Created,
            StatusCode::CONFLICT => RegisterOutcome::Conflict,
            StatusCode::BAD_REQUEST => RegisterOutcome::Invalid("注册信息不符合要求（账号 3-10 位英文/数字，密码 3-20 位可见英文字符）。".to_string()),
            s => RegisterOutcome::Error(format_http_err("注册账号", s)),
        }
    }

    pub async fn login(&self, login_name: &str, password: &str) -> LoginOutcome {
        let resp = match self
            .http
            .post(self.url("/login"))
            .header("X-Api-Key", &self.api_key)
            .json(&LoginPayload { login_name, password })
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return LoginOutcome::Error(format!("无法连接游戏服务器：{e}")),
        };
        match resp.status() {
            StatusCode::OK => match resp.json::<WebsiteAccount>().await {
                Ok(acc) => LoginOutcome::Succeeded(acc),
                Err(e) => LoginOutcome::Error(format!("解析账号信息失败：{e}")),
            },
            StatusCode::UNAUTHORIZED => LoginOutcome::InvalidCredentials,
            StatusCode::TOO_MANY_REQUESTS => LoginOutcome::LockedOut(Self::parse_retry_after(&resp)),
            s => LoginOutcome::Error(format_http_err("校验账号", s)),
        }
    }

    pub async fn change_password(
        &self,
        login_name: &str,
        current_password: &str,
        new_password: &str,
    ) -> PasswordChangeOutcome {
        let encoded = urlencoding::encode(login_name);
        let resp = match self
            .http
            .put(self.url(&format!("/accounts/{encoded}/password")))
            .header("X-Api-Key", &self.api_key)
            .json(&PasswordChangePayload {
                current_password,
                new_password,
            })
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return PasswordChangeOutcome::Error(format!("无法连接游戏服务器：{e}")),
        };
        match resp.status() {
            StatusCode::NO_CONTENT | StatusCode::OK => PasswordChangeOutcome::Changed,
            StatusCode::BAD_REQUEST => PasswordChangeOutcome::Invalid("新密码格式不符合要求。".to_string()),
            StatusCode::UNAUTHORIZED => PasswordChangeOutcome::InvalidCredentials,
            StatusCode::TOO_MANY_REQUESTS => PasswordChangeOutcome::LockedOut(Self::parse_retry_after(&resp)),
            StatusCode::SERVICE_UNAVAILABLE => PasswordChangeOutcome::Unavailable,
            StatusCode::CONFLICT => {
                let body = resp.text().await.unwrap_or_default();
                if body.contains("OfflineLeveling") {
                    PasswordChangeOutcome::OfflineLeveling
                } else {
                    PasswordChangeOutcome::AccountOnline
                }
            }
            s => PasswordChangeOutcome::Error(format_http_err("修改密码", s)),
        }
    }

    pub async fn ranking(&self, count: u32, class_id: Option<u8>) -> Result<Vec<RankingEntry>, String> {
        let mut req = self
            .http
            .get(self.url("/ranking"))
            .header("X-Api-Key", &self.api_key)
            .query(&[("count", count.clamp(1, 100).to_string())]);
        if let Some(c) = class_id {
            req = req.query(&[("class", c.to_string())]);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("无法读取排行榜：{e}"))?;
        if !resp.status().is_success() {
            return Err(format_http_err("读取排行榜", resp.status()));
        }
        resp.json::<Vec<RankingEntry>>()
            .await
            .map_err(|e| format!("解析排行榜失败：{e}"))
    }

    pub async fn minigame_ranking(
        &self,
        kind: Option<&str>,
        days: Option<i32>,
    ) -> Result<MiniGameRanking, String> {
        let mut req = self
            .http
            .get(self.url("/minigames/ranking"))
            .header("X-Api-Key", &self.api_key);
        if let Some(k) = kind.filter(|s| !s.is_empty()) {
            req = req.query(&[("type", k)]);
        }
        if let Some(d) = days.filter(|v| *v > 0) {
            req = req.query(&[("days", d.to_string())]);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("无法读取活动排行：{e}"))?;
        if !resp.status().is_success() {
            return Err(format_http_err("读取活动排行", resp.status()));
        }
        resp.json::<MiniGameRanking>()
            .await
            .map_err(|e| format!("解析活动排行失败：{e}"))
    }

    pub async fn events(&self) -> Result<Vec<ServerEvents>, String> {
        let resp = self
            .http
            .get(self.url("/events"))
            .header("X-Api-Key", &self.api_key)
            .send()
            .await
            .map_err(|e| format!("无法读取活动预告：{e}"))?;
        if !resp.status().is_success() {
            return Err(format_http_err("读取活动预告", resp.status()));
        }
        resp.json::<Vec<ServerEvents>>()
            .await
            .map_err(|e| format!("解析活动预告失败：{e}"))
    }

    pub async fn character(&self, name: &str) -> Result<Option<WebsiteCharacter>, String> {
        let encoded = urlencoding::encode(name);
        let resp = self
            .http
            .get(self.url(&format!("/characters/{encoded}")))
            .header("X-Api-Key", &self.api_key)
            .send()
            .await
            .map_err(|e| format!("无法读取角色档案：{e}"))?;
        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(format_http_err("读取角色档案", resp.status()));
        }
        resp.json::<WebsiteCharacter>()
            .await
            .map(Some)
            .map_err(|e| format!("解析角色档案失败：{e}"))
    }

    pub async fn grant_coins(
        &self,
        login_name: &str,
        coin_type: &str,
        amount: i32,
        reason: &str,
        reference: &str,
    ) -> GrantOutcome {
        let encoded = urlencoding::encode(login_name);
        let resp = match self
            .http
            .post(self.url(&format!("/accounts/{encoded}/cash-shop/grants")))
            .header("X-Api-Key", &self.api_key)
            .json(&GrantPayload {
                coin_type,
                amount,
                reason,
                reference,
            })
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return GrantOutcome::Uncertain(format!("请求 OpenMU 超时或网络中断：{e}")),
        };
        match resp.status() {
            StatusCode::CREATED => {
                let info = resp.json::<CashShopGrantInfo>().await.ok();
                GrantOutcome::Granted(info.map(|i| i.id))
            }
            StatusCode::OK => {
                let info = resp.json::<CashShopGrantInfo>().await.ok();
                GrantOutcome::AlreadyGranted(info.map(|i| i.id))
            }
            StatusCode::NOT_FOUND => GrantOutcome::Rejected("未找到对应的游戏账号。".to_string()),
            StatusCode::BAD_REQUEST => GrantOutcome::Rejected("发放参数无效（币种或金额不合法）。".to_string()),
            StatusCode::CONFLICT => GrantOutcome::Rejected("该流水号存在冲突，未能发放。".to_string()),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                GrantOutcome::Rejected("API 密钥无效或未勾选商城币发放权限。".to_string())
            }
            s if s.is_server_error() => {
                GrantOutcome::Uncertain(format!("OpenMU 服务端异常 ({})，请稍后在后台重试发放。", s.as_u16()))
            }
            s => GrantOutcome::Rejected(format_http_err("发放商城币", s)),
        }
    }

    /// 可选：当配置了 CashShop 密钥时，调用 /api/accounts/{loginName}/cash-shop 读取币余额与最近发放
    pub async fn cash_shop_summary(&self, login_name: &str) -> Result<Option<CashShopSummary>, String> {
        let Some(ref key) = self.cashshop_key else {
            return Ok(None);
        };
        let encoded = urlencoding::encode(login_name);
        let url = format!("{}/api/accounts/{encoded}/cash-shop", self.root_url);
        let resp = self
            .http
            .get(url)
            .header("X-Api-Key", key)
            .send()
            .await
            .map_err(|e| format!("无法查询商城余额：{e}"))?;
        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(format_http_err("查询商城余额", resp.status()));
        }
        resp.json::<CashShopSummary>()
            .await
            .map(Some)
            .map_err(|e| format!("解析商城余额失败：{e}"))
    }

    // --- 可选 Operator API（需配置 OPENMU_OPERATOR_KEY） ---
    pub async fn is_account_online(&self, login_name: &str) -> Result<bool, String> {
        let Some(ref key) = self.operator_key else {
            return Err("未配置 OPENMU_OPERATOR_KEY。".to_string());
        };
        let encoded = urlencoding::encode(login_name);
        let url = format!("{}/api/is-online/{encoded}", self.root_url);
        let resp = self
            .http
            .get(url)
            .header("X-Api-Key", key)
            .send()
            .await
            .map_err(|e| format!("无法查询在线状态：{e}"))?;
        if !resp.status().is_success() {
            return Err(format_http_err("查询在线状态", resp.status()));
        }
        resp.json::<bool>()
            .await
            .map_err(|e| format!("解析在线状态失败：{e}"))
    }

    pub async fn send_global_message(&self, server_id: i32, msg: &str) -> Result<(), String> {
        let Some(ref key) = self.operator_key else {
            return Err("未配置 OPENMU_OPERATOR_KEY。".to_string());
        };
        let url = format!("{}/api/send/{server_id}", self.root_url);
        let resp = self
            .http
            .post(url)
            .header("X-Api-Key", key)
            .query(&[("msg", msg)])
            .send()
            .await
            .map_err(|e| format!("发送全服公告失败：{e}"))?;
        if !resp.status().is_success() {
            return Err(format_http_err("发送全服公告", resp.status()));
        }
        Ok(())
    }

    pub async fn set_account_state(&self, login_name: &str, state: &str, reason: &str) -> Result<(), String> {
        let Some(ref key) = self.operator_key else {
            return Err("未配置 OPENMU_OPERATOR_KEY。".to_string());
        };
        let encoded = urlencoding::encode(login_name);
        let url = format!("{}/api/accounts/{encoded}/state", self.root_url);
        #[derive(Serialize)]
        struct Body<'a> {
            state: &'a str,
            reason: &'a str,
        }
        let resp = self
            .http
            .put(url)
            .header("X-Api-Key", key)
            .json(&Body { state, reason })
            .send()
            .await
            .map_err(|e| format!("修改账号状态失败：{e}"))?;
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("修改账号状态失败（请确认账号已离线）：{text}"));
        }
        Ok(())
    }

    pub async fn admin_reset_password(&self, login_name: &str, new_password: &str, reason: &str) -> Result<(), String> {
        let Some(ref key) = self.operator_key else {
            return Err("未配置 OPENMU_OPERATOR_KEY。".to_string());
        };
        let encoded = urlencoding::encode(login_name);
        let url = format!("{}/api/accounts/{encoded}/password", self.root_url);
        #[derive(Serialize)]
        struct Body<'a> {
            password: &'a str,
            reason: &'a str,
        }
        let resp = self
            .http
            .put(url)
            .header("X-Api-Key", key)
            .json(&Body {
                password: new_password,
                reason,
            })
            .send()
            .await
            .map_err(|e| format!("重置密码失败：{e}"))?;
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("重置密码失败（请确认账号已离线）：{text}"));
        }
        Ok(())
    }

    pub async fn disconnect_account(&self, login_name: &str) -> Result<bool, String> {
        let Some(ref key) = self.operator_key else {
            return Err("未配置 OPENMU_OPERATOR_KEY。".to_string());
        };
        let encoded = urlencoding::encode(login_name);
        let url = format!("{}/api/players/{encoded}/disconnect", self.root_url);
        let resp = self
            .http
            .post(url)
            .header("X-Api-Key", key)
            .send()
            .await
            .map_err(|e| format!("强制踢下线失败：{e}"))?;
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("强制踢下线失败：{text}"));
        }
        #[derive(Deserialize)]
        struct DisconnectResp {
            #[serde(default)]
            disconnected: bool,
        }
        let body = resp.json::<DisconnectResp>().await.ok();
        Ok(body.map(|b| b.disconnected).unwrap_or(true))
    }

    /// 使用 CashShop 密钥进行发放或扣除（支持负额扣费与正额退款）
    pub async fn cash_shop_adjust_coins(
        &self,
        login_name: &str,
        coin_type: &str,
        signed_amount: i32,
        reason: &str,
        reference: &str,
    ) -> GrantOutcome {
        let Some(ref key) = self.cashshop_key else {
            return GrantOutcome::Rejected("未配置 OPENMU_CASHSHOP_KEY，无法执行商城币扣费/调整。".to_string());
        };
        let encoded = urlencoding::encode(login_name);
        let url = format!("{}/api/accounts/{encoded}/cash-shop/grants", self.root_url);
        let resp = match self
            .http
            .post(url)
            .header("X-Api-Key", key)
            .json(&GrantPayload {
                coin_type,
                amount: signed_amount,
                reason,
                reference,
            })
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return GrantOutcome::Uncertain(format!("请求 OpenMU CashShop 超时：{e}")),
        };
        match resp.status() {
            StatusCode::CREATED => {
                let info = resp.json::<CashShopGrantInfo>().await.ok();
                GrantOutcome::Granted(info.map(|i| i.id))
            }
            StatusCode::OK => {
                let info = resp.json::<CashShopGrantInfo>().await.ok();
                GrantOutcome::AlreadyGranted(info.map(|i| i.id))
            }
            StatusCode::NOT_FOUND => GrantOutcome::Rejected("未找到对应的游戏账号。".to_string()),
            StatusCode::BAD_REQUEST => GrantOutcome::Rejected("扣费/调整参数无效。".to_string()),
            StatusCode::CONFLICT => GrantOutcome::Rejected("流水号冲突。".to_string()),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                GrantOutcome::Rejected("CashShop API 密钥无效或缺少权限。".to_string())
            }
            s if s.is_server_error() => {
                GrantOutcome::Uncertain(format!("OpenMU 服务端异常 ({})", s.as_u16()))
            }
            s => GrantOutcome::Rejected(format_http_err("调整商城币", s)),
        }
    }

    /// Operator/Viewer 密钥调用 OpenMU `/api/status`，返回实时在线角色名名单 `playersList`
    pub async fn operator_server_status(&self) -> Result<OperatorServerStatus, String> {
        let Some(ref key) = self.operator_key else {
            return Err("未配置 OPENMU_OPERATOR_KEY。".to_string());
        };
        let url = format!("{}/api/status", self.root_url);
        let resp = self
            .http
            .get(url)
            .header("X-Api-Key", key)
            .send()
            .await
            .map_err(|e| format!("读取在线名单失败：{e}"))?;
        if !resp.status().is_success() {
            return Err(format_http_err("读取在线名单", resp.status()));
        }
        resp.json::<OperatorServerStatus>()
            .await
            .map_err(|e| format!("解析在线名单失败：{e}"))
    }

    /// 可选高精度通道：当 OpenMU 开启 MCP (`OPENMU_MCP_ENABLED=true`) 时，调用 `players_list` 读取内存实时坐标
    pub async fn mcp_list_live_players(&self) -> Result<Vec<McpLivePlayer>, String> {
        let Some(ref mcp_url) = self.mcp_url else {
            return Err("未启用 OPENMU_MCP_URL。".to_string());
        };
        let Some(ref key) = self.operator_key else {
            return Err("未配置 OPENMU_OPERATOR_KEY。".to_string());
        };
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "players_list",
                "arguments": { "offset": 0, "limit": 200 }
            }
        });
        let resp = self
            .http
            .post(mcp_url)
            .header("X-Api-Key", key)
            .header("Accept", "application/json, text/event-stream")
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("连接 OpenMU MCP 失败：{e}"))?;
        if !resp.status().is_success() {
            return Err(format!("OpenMU MCP 返回 HTTP {}", resp.status().as_u16()));
        }
        let raw = resp
            .text()
            .await
            .map_err(|e| format!("读取 MCP 响应失败：{e}"))?;
        parse_mcp_players_response(&raw)
    }
}

pub fn parse_mcp_players_response(raw: &str) -> Result<Vec<McpLivePlayer>, String> {
    // 兼容纯 JSON 或 SSE `data: {...}`
    let json_slice = raw
        .lines()
        .find_map(|l| l.trim().strip_prefix("data:").map(str::trim))
        .unwrap_or(raw.trim());
    let val: serde_json::Value =
        serde_json::from_str(json_slice).map_err(|e| format!("解析 MCP JSON 失败：{e}"))?;
    let items_val = val
        .pointer("/result/structuredContent/items")
        .or_else(|| val.pointer("/result/items"))
        .cloned()
        .or_else(|| {
            val.pointer("/result/content/0/text")
                .and_then(|t| t.as_str())
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .and_then(|inner| inner.get("items").cloned())
        })
        .unwrap_or_else(|| serde_json::Value::Array(vec![]));
    serde_json::from_value(items_val).map_err(|e| format!("解析 MCP 在线玩家列表失败：{e}"))
}

fn format_http_err(action: &str, status: StatusCode) -> String {
    match status {
        StatusCode::UNAUTHORIZED => format!("{action}失败：API 密钥无效（401）"),
        StatusCode::FORBIDDEN => format!("{action}失败：API 密钥缺少对应权限（403）"),
        StatusCode::NOT_FOUND => format!("{action}失败：OpenMU 未提供该接口（404，请升级镜像至含 WebManager 的最新版本）"),
        s => format!("{action}失败：HTTP {}", s.as_u16()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openmu_mcp_players_list_and_operator_status() {
        let status_json = r#"{"state":"Online","players":2,"playersList":["KnightA","ElfB"]}"#;
        let st: OperatorServerStatus = serde_json::from_str(status_json).unwrap();
        assert_eq!(st.players, 2);
        assert_eq!(st.players_list, vec!["KnightA", "ElfB"]);

        let mcp_json = r#"{
            "jsonrpc": "2.0",
            "id": 1,
            "result": {
                "structuredContent": {
                    "items": [
                        {"account":"acc1","serverId":0,"liveDataAvailable":true,"character":"KnightA","map":0,"x":125,"y":130,"level":380,"guildId":null}
                    ]
                }
            }
        }"#;
        let live = parse_mcp_players_response(mcp_json).unwrap();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].character.as_deref(), Some("KnightA"));
        assert_eq!(live[0].map, Some(0));
        assert_eq!(live[0].x, Some(125));
    }
}
