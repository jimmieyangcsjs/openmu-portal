use chrono::{NaiveDate, Utc};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{FromRow, QueryBuilder, Sqlite, SqlitePool};
use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;
use uuid::Uuid;

use crate::config::Config;
use crate::i18n::beijing_offset;
use crate::security::generate_redeem_code;

#[derive(Clone)]
pub struct Db {
    pool: SqlitePool,
}

#[derive(Debug, Clone, FromRow)]
pub struct RedeemCodeRow {
    pub id: i64,
    pub code: String,
    pub coin_type: String,
    pub amount: i64,
    pub max_uses: i64,
    pub used_count: i64,
    pub per_account_once: i64,
    pub note: String,
    pub enabled: i64,
    pub expires_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct RedeemLogRow {
    pub id: i64,
    pub code_id: Option<i64>,
    pub code_text: String,
    pub login_name: String,
    pub coin_type: String,
    pub amount: i64,
    pub reference: String,
    pub grant_id: Option<String>,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct AnnouncementRow {
    pub id: i64,
    pub title: String,
    pub content: String,
    pub category: String,
    pub pinned: i64,
    pub enabled: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct AuditLogRow {
    pub id: i64,
    pub action: String,
    pub target: String,
    pub detail: String,
    pub ip: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct EffectiveSettings {
    pub site_title: String,
    pub game_domain: String,
    pub game_port: u16,
    pub client_download_url: Option<String>,
    pub client_version: String,
    pub banner_notice: Option<String>,
    pub allow_registration: bool,
    pub allow_redeem: bool,
    pub register_closed_message: String,
}

#[derive(Debug, Clone)]
pub struct RedeemReservation {
    pub log_id: i64,
    pub code_id: i64,
    pub code_text: String,
    pub coin_type: String,
    pub amount: i32,
    pub note: String,
    pub reference: String,
}

#[derive(Debug, Clone, Default)]
pub struct AdminStats {
    pub total_codes: i64,
    pub active_codes: i64,
    pub total_redemptions: i64,
    pub uncertain_logs: i64,
    pub granted_wc_c: i64,
    pub granted_wc_p: i64,
    pub granted_gp: i64,
    pub announcements_count: i64,
    pub today_redemptions: i64,
}

#[derive(Debug, Clone)]
pub struct DailyPoint {
    pub label: String,
    pub count: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum RedeemReserveError {
    #[error("兑换码不存在，请检查是否输入有误。")]
    NotFound,
    #[error("该兑换码已被停用或作废。")]
    Disabled,
    #[error("该兑换码已过期。")]
    Expired,
    #[error("该兑换码已被领完。")]
    Exhausted,
    #[error("您的账号已经兑换过此兑换码。")]
    AlreadyUsedByAccount,
    #[error("数据库处理失败：{0}")]
    Db(String),
}

pub struct CreateBatchParams {
    pub coin_type: String,
    pub amount: i32,
    pub quantity: usize,
    pub max_uses: i64,
    pub per_account_once: bool,
    pub prefix: String,
    pub expires_days: Option<i64>,
    pub note: String,
}

#[derive(Default)]
pub struct CodeFilter<'a> {
    pub search: &'a str,
    pub status: &'a str,
    pub coin_type: &'a str,
    pub note: &'a str,
}

impl Db {
    pub async fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建数据库目录失败 ({}): {e}", parent.display()))?;
            }
        }
        let dsn = format!("sqlite://{}", path.to_string_lossy());
        let opts = SqliteConnectOptions::from_str(&dsn)
            .map_err(|e| format!("SQLite DSN 无效: {e}"))?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(std::time::Duration::from_secs(5))
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(opts)
            .await
            .map_err(|e| format!("连接 SQLite 失败: {e}"))?;

        let db = Self { pool };
        db.migrate().await?;
        Ok(db)
    }

    #[cfg(test)]
    pub async fn open_in_memory() -> Result<Self, String> {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|e| e.to_string())?
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .map_err(|e| e.to_string())?;
        let db = Self { pool };
        db.migrate().await?;
        Ok(db)
    }

    async fn migrate(&self) -> Result<(), String> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS redeem_codes (
                id               INTEGER PRIMARY KEY AUTOINCREMENT,
                code             TEXT    NOT NULL UNIQUE,
                coin_type        TEXT    NOT NULL CHECK (coin_type IN ('WCoinC', 'WCoinP', 'GoblinPoints')),
                amount           INTEGER NOT NULL CHECK (amount > 0),
                max_uses         INTEGER NOT NULL DEFAULT 1 CHECK (max_uses > 0),
                used_count       INTEGER NOT NULL DEFAULT 0 CHECK (used_count >= 0),
                per_account_once INTEGER NOT NULL DEFAULT 1 CHECK (per_account_once IN (0, 1)),
                note             TEXT    NOT NULL DEFAULT '',
                enabled          INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
                expires_at       TEXT,
                created_at       TEXT    NOT NULL
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 redeem_codes 表失败: {e}"))?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS redeem_logs (
                id            INTEGER PRIMARY KEY AUTOINCREMENT,
                code_id       INTEGER REFERENCES redeem_codes(id) ON DELETE SET NULL,
                code_text     TEXT    NOT NULL,
                login_name    TEXT    NOT NULL,
                coin_type     TEXT    NOT NULL,
                amount        INTEGER NOT NULL,
                reference     TEXT    NOT NULL UNIQUE,
                grant_id      TEXT,
                status        TEXT    NOT NULL CHECK (status IN ('pending', 'succeeded', 'uncertain', 'failed')),
                error_message TEXT,
                created_at    TEXT    NOT NULL,
                updated_at    TEXT    NOT NULL
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 redeem_logs 表失败: {e}"))?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS announcements (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                title      TEXT    NOT NULL,
                content    TEXT    NOT NULL,
                category   TEXT    NOT NULL DEFAULT 'notice',
                pinned     INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
                enabled    INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
                created_at TEXT    NOT NULL,
                updated_at TEXT    NOT NULL
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 announcements 表失败: {e}"))?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS site_settings (
                key        TEXT PRIMARY KEY,
                value      TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 site_settings 表失败: {e}"))?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS admin_audit_logs (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                action     TEXT NOT NULL,
                target     TEXT NOT NULL DEFAULT '',
                detail     TEXT NOT NULL DEFAULT '',
                ip         TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 admin_audit_logs 表失败: {e}"))?;

        sqlx::query("CREATE INDEX IF NOT EXISTS idx_redeem_logs_login ON redeem_logs(login_name, created_at DESC);")
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("CREATE INDEX IF NOT EXISTS idx_redeem_logs_code_login ON redeem_logs(code_id, login_name, status);")
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("CREATE INDEX IF NOT EXISTS idx_redeem_codes_created ON redeem_codes(created_at DESC);")
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("CREATE INDEX IF NOT EXISTS idx_announcements_sort ON announcements(enabled, pinned DESC, id DESC);")
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("CREATE INDEX IF NOT EXISTS idx_audit_created ON admin_audit_logs(id DESC);")
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;

        Ok(())
    }

    // --- 动态站点设置 ---
    pub async fn get_effective_settings(&self, cfg: &Config) -> EffectiveSettings {
        let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM site_settings")
            .fetch_all(&self.pool)
            .await
            .unwrap_or_default();
        let map: HashMap<String, String> = rows.into_iter().collect();

        let get_str = |k: &str, default: &str| -> String {
            map.get(k)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| default.to_string())
        };
        let get_opt = |k: &str, default: Option<&str>| -> Option<String> {
            match map.get(k) {
                Some(v) => {
                    let t = v.trim();
                    (!t.is_empty()).then(|| t.to_string())
                }
                None => default.map(str::to_string),
            }
        };
        let get_bool = |k: &str, default: bool| -> bool {
            match map.get(k) {
                Some(v) => matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"),
                None => default,
            }
        };

        let game_port = map
            .get("game_port")
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|p| *p > 0)
            .unwrap_or(cfg.game_port);

        EffectiveSettings {
            site_title: get_str("site_title", &cfg.site_title),
            game_domain: get_str("game_domain", &cfg.game_domain),
            game_port,
            client_download_url: get_opt("client_download_url", cfg.client_download_url.as_deref()),
            client_version: get_str("client_version", "Season 6 Episode 3"),
            banner_notice: get_opt("banner_notice", cfg.announcement.as_deref()),
            allow_registration: get_bool("allow_registration", cfg.allow_registration),
            allow_redeem: get_bool("allow_redeem", true),
            register_closed_message: get_str(
                "register_closed_message",
                "管理员暂时关闭了玩家自助注册，请联系服主获取账号。",
            ),
        }
    }

    pub async fn save_settings(&self, pairs: &[(&str, &str)]) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| e.to_string())?;
        for (k, v) in pairs {
            sqlx::query(
                r#"
                INSERT INTO site_settings (key, value, updated_at)
                VALUES (?, ?, ?)
                ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at
                "#,
            )
            .bind(k)
            .bind(v.trim())
            .bind(&now_str)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(())
    }

    // --- 公告管理 ---
    pub async fn list_public_announcements(&self, limit: i64) -> Result<Vec<AnnouncementRow>, String> {
        sqlx::query_as(
            "SELECT * FROM announcements WHERE enabled = 1 ORDER BY pinned DESC, id DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    pub async fn list_all_announcements(&self) -> Result<Vec<AnnouncementRow>, String> {
        sqlx::query_as("SELECT * FROM announcements ORDER BY pinned DESC, id DESC LIMIT 100")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn create_announcement(
        &self,
        title: &str,
        content: &str,
        category: &str,
        pinned: bool,
        enabled: bool,
    ) -> Result<i64, String> {
        let now_str = Utc::now().to_rfc3339();
        let res = sqlx::query(
            r#"
            INSERT INTO announcements (title, content, category, pinned, enabled, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(title.trim())
        .bind(content.trim())
        .bind(category)
        .bind(if pinned { 1i64 } else { 0i64 })
        .bind(if enabled { 1i64 } else { 0i64 })
        .bind(&now_str)
        .bind(&now_str)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(res.last_insert_rowid())
    }

    pub async fn update_announcement(
        &self,
        id: i64,
        title: &str,
        content: &str,
        category: &str,
        pinned: bool,
        enabled: bool,
    ) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            UPDATE announcements
            SET title = ?, content = ?, category = ?, pinned = ?, enabled = ?, updated_at = ?
            WHERE id = ?
            "#,
        )
        .bind(title.trim())
        .bind(content.trim())
        .bind(category)
        .bind(if pinned { 1i64 } else { 0i64 })
        .bind(if enabled { 1i64 } else { 0i64 })
        .bind(&now_str)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn delete_announcement(&self, id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM announcements WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // --- 管理员审计日志 ---
    pub async fn log_audit(&self, action: &str, target: &str, detail: &str, ip: &str) {
        let now_str = Utc::now().to_rfc3339();
        let _ = sqlx::query(
            "INSERT INTO admin_audit_logs (action, target, detail, ip, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(action)
        .bind(target)
        .bind(detail)
        .bind(ip)
        .bind(&now_str)
        .execute(&self.pool)
        .await;
    }

    pub async fn list_audit_logs(&self, search: &str, limit: i64) -> Result<Vec<AuditLogRow>, String> {
        let kw = search.trim();
        if kw.is_empty() {
            sqlx::query_as("SELECT * FROM admin_audit_logs ORDER BY id DESC LIMIT ?")
                .bind(limit)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| e.to_string())
        } else {
            let like = format!("%{}%", kw.to_ascii_uppercase());
            sqlx::query_as(
                "SELECT * FROM admin_audit_logs WHERE upper(action) LIKE ? OR upper(target) LIKE ? OR upper(detail) LIKE ? OR upper(ip) LIKE ? ORDER BY id DESC LIMIT ?",
            )
            .bind(&like)
            .bind(&like)
            .bind(&like)
            .bind(&like)
            .bind(limit)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())
        }
    }

    // --- 兑换码原子事务 ---
    pub async fn reserve_redeem(
        &self,
        raw_code: &str,
        login_name: &str,
    ) -> Result<RedeemReservation, RedeemReserveError> {
        let normalized_code = raw_code.trim().to_ascii_uppercase();
        if normalized_code.is_empty() {
            return Err(RedeemReserveError::NotFound);
        }

        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| RedeemReserveError::Db(e.to_string()))?;

        let row: Option<RedeemCodeRow> = sqlx::query_as("SELECT * FROM redeem_codes WHERE code = ?")
            .bind(&normalized_code)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| RedeemReserveError::Db(e.to_string()))?;

        let Some(code_row) = row else {
            let _ = tx.rollback().await;
            return Err(RedeemReserveError::NotFound);
        };

        if code_row.enabled == 0 {
            let _ = tx.rollback().await;
            return Err(RedeemReserveError::Disabled);
        }

        let now = Utc::now();
        let now_str = now.to_rfc3339();
        if let Some(ref exp) = code_row.expires_at {
            if let Ok(exp_dt) = chrono::DateTime::parse_from_rfc3339(exp) {
                if exp_dt.with_timezone(&Utc) <= now {
                    let _ = tx.rollback().await;
                    return Err(RedeemReserveError::Expired);
                }
            }
        }

        if code_row.used_count >= code_row.max_uses {
            let _ = tx.rollback().await;
            return Err(RedeemReserveError::Exhausted);
        }

        if code_row.per_account_once == 1 {
            let dup: Option<(i64,)> = sqlx::query_as(
                "SELECT id FROM redeem_logs WHERE code_id = ? AND lower(login_name) = lower(?) AND status IN ('pending', 'succeeded', 'uncertain') LIMIT 1",
            )
            .bind(code_row.id)
            .bind(login_name)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| RedeemReserveError::Db(e.to_string()))?;
            if dup.is_some() {
                let _ = tx.rollback().await;
                return Err(RedeemReserveError::AlreadyUsedByAccount);
            }
        }

        let updated = sqlx::query(
            "UPDATE redeem_codes SET used_count = used_count + 1 WHERE id = ? AND used_count < max_uses",
        )
        .bind(code_row.id)
        .execute(&mut *tx)
        .await
        .map_err(|e| RedeemReserveError::Db(e.to_string()))?;

        if updated.rows_affected() != 1 {
            let _ = tx.rollback().await;
            return Err(RedeemReserveError::Exhausted);
        }

        let reference = format!("portal-{}", Uuid::new_v4().simple());
        let insert_res = sqlx::query(
            r#"
            INSERT INTO redeem_logs (code_id, code_text, login_name, coin_type, amount, reference, status, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, 'pending', ?, ?)
            "#,
        )
        .bind(code_row.id)
        .bind(&code_row.code)
        .bind(login_name)
        .bind(&code_row.coin_type)
        .bind(code_row.amount)
        .bind(&reference)
        .bind(&now_str)
        .bind(&now_str)
        .execute(&mut *tx)
        .await
        .map_err(|e| RedeemReserveError::Db(e.to_string()))?;

        let log_id = insert_res.last_insert_rowid();
        tx.commit()
            .await
            .map_err(|e| RedeemReserveError::Db(e.to_string()))?;

        Ok(RedeemReservation {
            log_id,
            code_id: code_row.id,
            code_text: code_row.code,
            coin_type: code_row.coin_type,
            amount: code_row.amount as i32,
            note: code_row.note,
            reference,
        })
    }

    pub async fn mark_redeem_succeeded(&self, log_id: i64, grant_id: Option<&str>) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        sqlx::query(
            "UPDATE redeem_logs SET status = 'succeeded', grant_id = ?, error_message = NULL, updated_at = ? WHERE id = ?",
        )
        .bind(grant_id)
        .bind(&now_str)
        .bind(log_id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn rollback_redeem_failed(&self, log_id: i64, code_id: Option<i64>, msg: &str) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| e.to_string())?;

        let changed = sqlx::query(
            "UPDATE redeem_logs SET status = 'failed', error_message = ?, updated_at = ? WHERE id = ? AND status IN ('pending', 'uncertain')",
        )
        .bind(msg)
        .bind(&now_str)
        .bind(log_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        if changed.rows_affected() == 1 {
            if let Some(cid) = code_id {
                sqlx::query(
                    "UPDATE redeem_codes SET used_count = CASE WHEN used_count > 0 THEN used_count - 1 ELSE 0 END WHERE id = ?",
                )
                .bind(cid)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            }
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn mark_redeem_uncertain(&self, log_id: i64, msg: &str) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        sqlx::query(
            "UPDATE redeem_logs SET status = 'uncertain', error_message = ?, updated_at = ? WHERE id = ?",
        )
        .bind(msg)
        .bind(&now_str)
        .bind(log_id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn record_manual_grant(
        &self,
        login_name: &str,
        coin_type: &str,
        amount: i32,
        reference: &str,
        grant_id: Option<&str>,
        status: &str,
        err: Option<&str>,
    ) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        let label = if amount < 0 { "[管理员扣除]" } else { "[管理员直发]" };
        sqlx::query(
            r#"
            INSERT INTO redeem_logs (code_id, code_text, login_name, coin_type, amount, reference, grant_id, status, error_message, created_at, updated_at)
            VALUES (NULL, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(label)
        .bind(login_name)
        .bind(coin_type)
        .bind(amount as i64)
        .bind(reference)
        .bind(grant_id)
        .bind(status)
        .bind(err)
        .bind(&now_str)
        .bind(&now_str)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn create_codes_batch(&self, params: CreateBatchParams) -> Result<Vec<String>, String> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| e.to_string())?;
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let expires_at = params
            .expires_days
            .filter(|d| *d > 0)
            .map(|d| (now + chrono::Duration::days(d)).to_rfc3339());

        let mut created = Vec::with_capacity(params.quantity);
        let mut attempts = 0usize;
        while created.len() < params.quantity {
            attempts += 1;
            if attempts > params.quantity * 10 + 100 {
                let _ = tx.rollback().await;
                return Err("生成唯一兑换码失败，请重试。".to_string());
            }
            let code = generate_redeem_code(&params.prefix, 3, 4);
            let res = sqlx::query(
                r#"
                INSERT OR IGNORE INTO redeem_codes
                    (code, coin_type, amount, max_uses, used_count, per_account_once, note, enabled, expires_at, created_at)
                VALUES (?, ?, ?, ?, 0, ?, ?, 1, ?, ?)
                "#,
            )
            .bind(&code)
            .bind(&params.coin_type)
            .bind(params.amount as i64)
            .bind(params.max_uses)
            .bind(if params.per_account_once { 1i64 } else { 0i64 })
            .bind(&params.note)
            .bind(&expires_at)
            .bind(&now_str)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            if res.rows_affected() == 1 {
                created.push(code);
            }
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(created)
    }

    pub async fn list_codes_filtered(&self, filter: &CodeFilter<'_>, limit: i64) -> Result<Vec<RedeemCodeRow>, String> {
        let mut qb = QueryBuilder::<Sqlite>::new("SELECT * FROM redeem_codes WHERE 1=1");
        let kw = filter.search.trim().to_ascii_uppercase();
        if !kw.is_empty() {
            let like = format!("%{kw}%");
            qb.push(" AND (upper(code) LIKE ");
            qb.push_bind(like.clone());
            qb.push(" OR upper(note) LIKE ");
            qb.push_bind(like);
            qb.push(")");
        }
        if matches!(filter.coin_type, "WCoinC" | "WCoinP" | "GoblinPoints") {
            qb.push(" AND coin_type = ");
            qb.push_bind(filter.coin_type);
        }
        if !filter.note.trim().is_empty() {
            qb.push(" AND note = ");
            qb.push_bind(filter.note.trim());
        }
        qb.push(" ORDER BY id DESC LIMIT ");
        qb.push_bind(limit);

        let mut rows: Vec<RedeemCodeRow> = qb
            .build_query_as()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())?;

        let now = Utc::now();
        if !filter.status.is_empty() {
            rows.retain(|r| {
                let expired = r
                    .expires_at
                    .as_deref()
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                    .is_some_and(|dt| dt.with_timezone(&Utc) <= now);
                match filter.status {
                    "active" => r.enabled == 1 && !expired && r.used_count < r.max_uses,
                    "used" => r.used_count >= r.max_uses,
                    "disabled" => r.enabled == 0,
                    "expired" => expired,
                    _ => true,
                }
            });
        }
        Ok(rows)
    }

    pub async fn list_distinct_notes(&self) -> Result<Vec<String>, String> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT DISTINCT note FROM redeem_codes WHERE note <> '' ORDER BY note LIMIT 60",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(rows.into_iter().map(|r| r.0).collect())
    }

    pub async fn toggle_code_enabled(&self, id: i64, enabled: bool) -> Result<(), String> {
        sqlx::query("UPDATE redeem_codes SET enabled = ? WHERE id = ?")
            .bind(if enabled { 1i64 } else { 0i64 })
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn batch_set_enabled(&self, ids: &[i64], enabled: bool) -> Result<u64, String> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut qb = QueryBuilder::<Sqlite>::new("UPDATE redeem_codes SET enabled = ");
        qb.push_bind(if enabled { 1i64 } else { 0i64 });
        qb.push(" WHERE id IN (");
        let mut sep = qb.separated(", ");
        for id in ids {
            sep.push_bind(*id);
        }
        sep.push_unseparated(")");
        let res = qb
            .build()
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(res.rows_affected())
    }

    pub async fn delete_unused_code(&self, id: i64) -> Result<bool, String> {
        let res = sqlx::query("DELETE FROM redeem_codes WHERE id = ? AND used_count = 0")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn batch_delete_unused(&self, ids: &[i64]) -> Result<u64, String> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut qb = QueryBuilder::<Sqlite>::new("DELETE FROM redeem_codes WHERE used_count = 0 AND id IN (");
        let mut sep = qb.separated(", ");
        for id in ids {
            sep.push_bind(*id);
        }
        sep.push_unseparated(")");
        let res = qb
            .build()
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(res.rows_affected())
    }

    pub async fn list_logs_for_player(&self, login_name: &str, limit: i64) -> Result<Vec<RedeemLogRow>, String> {
        sqlx::query_as("SELECT * FROM redeem_logs WHERE lower(login_name) = lower(?) ORDER BY id DESC LIMIT ?")
            .bind(login_name)
            .bind(limit)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn list_logs_filtered(&self, search: &str, status: &str, limit: i64) -> Result<Vec<RedeemLogRow>, String> {
        let mut qb = QueryBuilder::<Sqlite>::new("SELECT * FROM redeem_logs WHERE 1=1");
        let kw = search.trim();
        if !kw.is_empty() {
            let like = format!("%{}%", kw.to_ascii_uppercase());
            qb.push(" AND (upper(code_text) LIKE ");
            qb.push_bind(like.clone());
            qb.push(" OR upper(login_name) LIKE ");
            qb.push_bind(like.clone());
            qb.push(" OR upper(reference) LIKE ");
            qb.push_bind(like);
            qb.push(")");
        }
        if matches!(status, "succeeded" | "pending" | "uncertain" | "failed") {
            qb.push(" AND status = ");
            qb.push_bind(status);
        }
        qb.push(" ORDER BY id DESC LIMIT ");
        qb.push_bind(limit);
        qb.build_query_as()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn get_log_by_id(&self, id: i64) -> Result<Option<RedeemLogRow>, String> {
        sqlx::query_as("SELECT * FROM redeem_logs WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn get_stats(&self) -> Result<AdminStats, String> {
        let (total_codes,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM redeem_codes")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        let now_str = Utc::now().to_rfc3339();
        let (active_codes,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM redeem_codes WHERE enabled = 1 AND used_count < max_uses AND (expires_at IS NULL OR expires_at > ?)",
        )
        .bind(&now_str)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        let (total_redemptions,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM redeem_logs WHERE status = 'succeeded' AND code_id IS NOT NULL")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
        let (uncertain_logs,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM redeem_logs WHERE status IN ('pending', 'uncertain')")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
        let (announcements_count,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM announcements WHERE enabled = 1")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| e.to_string())?;

        let sums: Vec<(String, i64)> = sqlx::query_as(
            "SELECT coin_type, COALESCE(SUM(CASE WHEN amount > 0 THEN amount ELSE 0 END), 0) FROM redeem_logs WHERE status = 'succeeded' GROUP BY coin_type",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        let today_bj = Utc::now().with_timezone(&beijing_offset()).date_naive();
        let recent_dates: Vec<(String,)> =
            sqlx::query_as("SELECT created_at FROM redeem_logs WHERE status = 'succeeded' ORDER BY id DESC LIMIT 1000")
                .fetch_all(&self.pool)
                .await
                .unwrap_or_default();
        let today_redemptions = recent_dates
            .into_iter()
            .filter(|(ts,)| {
                chrono::DateTime::parse_from_rfc3339(ts)
                    .map(|dt| dt.with_timezone(&beijing_offset()).date_naive() == today_bj)
                    .unwrap_or(false)
            })
            .count() as i64;

        let mut stats = AdminStats {
            total_codes,
            active_codes,
            total_redemptions,
            uncertain_logs,
            announcements_count,
            today_redemptions,
            ..Default::default()
        };
        for (ct, total) in sums {
            match ct.as_str() {
                "WCoinC" => stats.granted_wc_c = total,
                "WCoinP" => stats.granted_wc_p = total,
                "GoblinPoints" => stats.granted_gp = total,
                _ => {}
            }
        }
        Ok(stats)
    }

    pub async fn daily_redemption_trend(&self, days: i64) -> Vec<DailyPoint> {
        let today = Utc::now().with_timezone(&beijing_offset()).date_naive();
        let mut counts: HashMap<NaiveDate, i64> = HashMap::new();
        let rows: Vec<(String,)> =
            sqlx::query_as("SELECT created_at FROM redeem_logs WHERE status = 'succeeded' ORDER BY id DESC LIMIT 2000")
                .fetch_all(&self.pool)
                .await
                .unwrap_or_default();
        for (ts,) in rows {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&ts) {
                let d = dt.with_timezone(&beijing_offset()).date_naive();
                *counts.entry(d).or_insert(0) += 1;
            }
        }
        (0..days)
            .rev()
            .map(|offset| {
                let day = today - chrono::Duration::days(offset);
                DailyPoint {
                    label: day.format("%m/%d").to_string(),
                    count: *counts.get(&day).unwrap_or(&0),
                }
            })
            .collect()
    }

    pub async fn export_codes_csv(&self, filter: &CodeFilter<'_>) -> Result<String, String> {
        let rows = self.list_codes_filtered(filter, 10_000).await?;
        let mut out = String::from("\u{FEFF}兑换码,币种,金额,已用/上限,每人限兑一次,启用,过期时间,备注,创建时间\n");
        for r in rows {
            let note = r.note.replace('"', "\"\"");
            let exp = r.expires_at.unwrap_or_else(|| "永不过期".to_string());
            let once = if r.per_account_once == 1 { "是" } else { "否" };
            let enabled = if r.enabled == 1 { "是" } else { "否" };
            out.push_str(&format!(
                "{},{},{},{}/{},{},{},{},\"{}\",{}\n",
                r.code, r.coin_type, r.amount, r.used_count, r.max_uses, once, enabled, exp, note, r.created_at
            ));
        }
        Ok(out)
    }

    pub async fn export_codes_txt(&self, filter: &CodeFilter<'_>) -> Result<String, String> {
        let rows = self.list_codes_filtered(filter, 10_000).await?;
        Ok(rows.into_iter().map(|r| r.code).collect::<Vec<_>>().join("\n"))
    }

    pub async fn export_logs_csv(&self, search: &str, status: &str) -> Result<String, String> {
        let rows = self.list_logs_filtered(search, status, 10_000).await?;
        let mut out = String::from("\u{FEFF}时间,兑换码,账号,币种,数量,状态,流水号,错误信息\n");
        for l in rows {
            let err = l.error_message.unwrap_or_default().replace('"', "\"\"");
            out.push_str(&format!(
                "{},{},{},{},{},{},{},\"{}\"\n",
                l.created_at, l.code_text, l.login_name, l.coin_type, l.amount, l.status, l.reference, err
            ));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn atomic_redeem_prevents_double_use() {
        let db = Db::open_in_memory().await.unwrap();
        let codes = db
            .create_codes_batch(CreateBatchParams {
                coin_type: "WCoinC".into(),
                amount: 100,
                quantity: 1,
                max_uses: 1,
                per_account_once: true,
                prefix: "MU".into(),
                expires_days: Some(7),
                note: "test".into(),
            })
            .await
            .unwrap();
        let code = &codes[0];

        let r1 = db.reserve_redeem(code, "alice").await.unwrap();
        assert_eq!(r1.amount, 100);
        let err = db.reserve_redeem(code, "bob").await.unwrap_err();
        assert!(matches!(err, RedeemReserveError::Exhausted));
        db.rollback_redeem_failed(r1.log_id, Some(r1.code_id), "404").await.unwrap();
        let r2 = db.reserve_redeem(code, "alice").await.unwrap();
        db.mark_redeem_succeeded(r2.log_id, Some("grant-1")).await.unwrap();
        assert_eq!(db.get_stats().await.unwrap().granted_wc_c, 100);
    }

    #[tokio::test]
    async fn announcements_settings_and_batch_ops_work() {
        let db = Db::open_in_memory().await.unwrap();
        let aid = db.create_announcement("开服公告", "欢迎加入", "notice", true, true).await.unwrap();
        assert_eq!(db.list_public_announcements(10).await.unwrap().len(), 1);
        db.update_announcement(aid, "新标题", "新内容", "event", false, true).await.unwrap();
        assert_eq!(db.list_public_announcements(10).await.unwrap()[0].title, "新标题");
        db.delete_announcement(aid).await.unwrap();
        assert!(db.list_public_announcements(10).await.unwrap().is_empty());

        db.save_settings(&[("site_title", "新奇迹"), ("allow_redeem", "false")]).await.unwrap();
        let cfg = Config {
            listen_addr: "127.0.0.1:3000".parse().unwrap(),
            site_title: "默认".into(),
            game_domain: "mu.test".into(),
            game_port: 44406,
            client_download_url: None,
            announcement: None,
            openmu_api_base: "http://x/api/website".into(),
            openmu_root_url: "http://x".into(),
            openmu_api_key: "k".into(),
            openmu_cashshop_key: None,
            openmu_operator_key: None,
            openmu_pg_url: None,
            openmu_mcp_url: None,
            openmu_timeout_secs: 5,
            admin_password: "password123".into(),
            session_secret: vec![0u8; 32],
            cookie_secure: false,
            trust_proxy: false,
            database_path: ":memory:".into(),
            session_ttl_hours: 24,
            allow_registration: true,
        };
        let eff = db.get_effective_settings(&cfg).await;
        assert_eq!(eff.site_title, "新奇迹");
        assert!(!eff.allow_redeem);

        let codes = db
            .create_codes_batch(CreateBatchParams {
                coin_type: "GoblinPoints".into(),
                amount: 50,
                quantity: 3,
                max_uses: 1,
                per_account_once: true,
                prefix: "GP".into(),
                expires_days: None,
                note: "批次A".into(),
            })
            .await
            .unwrap();
        assert_eq!(codes.len(), 3);
        let listed = db.list_codes_filtered(&CodeFilter { note: "批次A", ..Default::default() }, 10).await.unwrap();
        let ids: Vec<i64> = listed.iter().map(|r| r.id).collect();
        assert_eq!(db.batch_set_enabled(&ids, false).await.unwrap(), 3);
        assert_eq!(db.batch_delete_unused(&ids).await.unwrap(), 3);
    }
}
