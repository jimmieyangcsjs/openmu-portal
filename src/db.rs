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
#[allow(dead_code)]
pub struct RedeemCodeRow {
    pub id: i64,
    pub code: String,
    pub coin_type: String,
    pub amount: i64,
    pub reward_kind: String,
    pub reward_payload: String,
    pub template_id: Option<i64>,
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
    pub reward_summary: String,
    pub reward_payload: String,
    pub delivery_target: String,
    pub items_delivered: i64,
    pub coin_progress_json: String,
    pub reference: String,
    pub grant_id: Option<String>,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct RewardTemplateRow {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub reward_payload: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct I18nOverrideRow {
    pub id: i64,
    pub category: String,
    pub source_key: String,
    pub zh_label: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct StatPresetRow {
    pub id: i64,
    pub login_name: String,
    pub character_id: String,
    pub name: String,
    pub note: String,
    pub strength: i32,
    pub agility: i32,
    pub vitality: i32,
    pub energy: i32,
    pub leadership: i32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct CharacterSnapshotRow {
    pub id: i64,
    pub login_name: String,
    pub character_id: String,
    pub character_name: String,
    pub captured_at: String,
    pub level: i32,
    pub master_level: i32,
    pub resets: i32,
    pub experience: i64,
    pub master_experience: i64,
    pub inventory_money: i64,
    pub vault_money: i64,
    pub w_coin_c: i32,
    pub w_coin_p: i32,
    pub goblin_points: i32,
}

#[derive(Debug, Clone)]
pub struct NewCharacterSnapshot {
    pub login_name: String,
    pub character_id: String,
    pub character_name: String,
    pub level: i32,
    pub master_level: i32,
    pub resets: i32,
    pub experience: i64,
    pub master_experience: i64,
    pub inventory_money: i64,
    pub vault_money: i64,
    pub w_coin_c: i32,
    pub w_coin_p: i32,
    pub goblin_points: i32,
}

#[derive(Debug, Clone, FromRow)]
pub struct BatchSummaryRow {
    pub note: String,
    pub coin_type: String,
    pub reward_kind: String,
    pub sample_payload: String,
    pub sample_amount: i64,
    pub total_codes: i64,
    pub total_max_uses: i64,
    pub total_used: i64,
    pub active_codes: i64,
    pub latest_created_at: String,
}

#[derive(Debug, Clone)]
pub struct CodeInspectResult {
    pub code: Option<RedeemCodeRow>,
    pub already_used_at: Option<String>,
}

pub struct CreateBundleBatchParams {
    pub reward_kind: String,
    pub coin_type: String,
    pub amount: i64,
    pub reward_payload: String,
    pub template_id: Option<i64>,
    pub quantity: usize,
    pub max_uses: i64,
    pub per_account_once: bool,
    pub prefix: String,
    pub expires_days: Option<i64>,
    pub note: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct RedeemReservationV2 {
    pub log_id: i64,
    pub code_id: i64,
    pub code_text: String,
    pub coin_type: String,
    pub amount: i64,
    pub reward_kind: String,
    pub reward_payload: String,
    pub note: String,
    pub reference: String,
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
    // B4 玩家自助服务与实时监控规则
    pub allow_stat_reset: bool,
    pub daily_stat_reset_limit: i32,
    pub stat_reset_fee_type: String,
    pub stat_reset_fee_amount: i32,
    pub allow_batch_add_stats: bool,
    pub allow_self_unstuck: bool,
    pub allow_self_clear_pk: bool,
    pub clear_pk_fee_type: String,
    pub clear_pk_fee_amount: i32,
    pub live_map_refresh_secs: i32,
    pub show_home_highlights: bool,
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
                coin_type        TEXT    NOT NULL DEFAULT 'WCoinC',
                amount           INTEGER NOT NULL DEFAULT 0 CHECK (amount >= 0),
                reward_kind      TEXT    NOT NULL DEFAULT 'coin',
                reward_payload   TEXT    NOT NULL DEFAULT '',
                template_id      INTEGER,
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

        // 兼容旧库：若旧 redeem_codes 缺少 reward_kind（且带有旧严格 CHECK 约束），执行无损重建迁移
        let code_cols: Vec<(i64, String)> = sqlx::query_as("SELECT cid, name FROM pragma_table_info('redeem_codes')")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| format!("检查 redeem_codes 列失败: {e}"))?;
        let has_reward_kind = code_cols.iter().any(|(_, n)| n == "reward_kind");
        if !has_reward_kind {
            // 必须在同一条 SQLite 连接上关闭/恢复外键并执行重建事务，避免连接池串线导致 ON DELETE SET NULL 破坏历史记录
            let mut conn = self
                .pool
                .acquire()
                .await
                .map_err(|e| format!("获取 SQLite 迁移连接失败: {e}"))?;
            sqlx::query("PRAGMA foreign_keys = OFF")
                .execute(&mut *conn)
                .await
                .map_err(|e| e.to_string())?;
            let mig_res: Result<(), String> = async {
                sqlx::query("BEGIN IMMEDIATE")
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("开启 redeem_codes 迁移事务失败: {e}"))?;
                let steps: Result<(), String> = async {
                    sqlx::query(
                        r#"
                        CREATE TABLE redeem_codes_v2 (
                            id               INTEGER PRIMARY KEY AUTOINCREMENT,
                            code             TEXT    NOT NULL UNIQUE,
                            coin_type        TEXT    NOT NULL DEFAULT 'WCoinC',
                            amount           INTEGER NOT NULL DEFAULT 0 CHECK (amount >= 0),
                            reward_kind      TEXT    NOT NULL DEFAULT 'coin',
                            reward_payload   TEXT    NOT NULL DEFAULT '',
                            template_id      INTEGER,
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
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("创建 redeem_codes_v2 失败: {e}"))?;
                    sqlx::query(
                        r#"
                        INSERT INTO redeem_codes_v2
                            (id, code, coin_type, amount, reward_kind, reward_payload, template_id, max_uses, used_count, per_account_once, note, enabled, expires_at, created_at)
                        SELECT id, code, coin_type, amount, 'coin', '', NULL, max_uses, used_count, per_account_once, note, enabled, expires_at, created_at
                        FROM redeem_codes;
                        "#,
                    )
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("迁移 redeem_codes 数据失败: {e}"))?;
                    sqlx::query("DROP TABLE redeem_codes")
                        .execute(&mut *conn)
                        .await
                        .map_err(|e| format!("替换旧 redeem_codes 表失败: {e}"))?;
                    sqlx::query("ALTER TABLE redeem_codes_v2 RENAME TO redeem_codes")
                        .execute(&mut *conn)
                        .await
                        .map_err(|e| format!("重命名 redeem_codes_v2 失败: {e}"))?;
                    Ok(())
                }
                .await;
                if let Err(err) = steps {
                    let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                    return Err(err);
                }
                sqlx::query("COMMIT")
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("提交 redeem_codes 迁移失败: {e}"))?;
                Ok(())
            }
            .await;
            let _ = sqlx::query("PRAGMA foreign_keys = ON")
                .execute(&mut *conn)
                .await;
            mig_res?;
        }

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS redeem_logs (
                id                 INTEGER PRIMARY KEY AUTOINCREMENT,
                code_id            INTEGER REFERENCES redeem_codes(id) ON DELETE SET NULL,
                code_text          TEXT    NOT NULL,
                login_name         TEXT    NOT NULL,
                coin_type          TEXT    NOT NULL,
                amount             INTEGER NOT NULL,
                reward_summary     TEXT    NOT NULL DEFAULT '',
                reward_payload     TEXT    NOT NULL DEFAULT '',
                delivery_target    TEXT    NOT NULL DEFAULT 'cashshop',
                items_delivered    INTEGER NOT NULL DEFAULT 0,
                coin_progress_json TEXT    NOT NULL DEFAULT '',
                reference          TEXT    NOT NULL UNIQUE,
                grant_id           TEXT,
                status             TEXT    NOT NULL CHECK (status IN ('pending', 'succeeded', 'uncertain', 'failed')),
                error_message      TEXT,
                created_at         TEXT    NOT NULL,
                updated_at         TEXT    NOT NULL
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 redeem_logs 表失败: {e}"))?;

        let log_cols: Vec<(i64, String)> = sqlx::query_as("SELECT cid, name FROM pragma_table_info('redeem_logs')")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| format!("检查 redeem_logs 列失败: {e}"))?;
        let has_col = |name: &str| log_cols.iter().any(|(_, n)| n == name);
        for (col, ddl) in [
            ("reward_summary", "ALTER TABLE redeem_logs ADD COLUMN reward_summary TEXT NOT NULL DEFAULT ''"),
            ("reward_payload", "ALTER TABLE redeem_logs ADD COLUMN reward_payload TEXT NOT NULL DEFAULT ''"),
            ("delivery_target", "ALTER TABLE redeem_logs ADD COLUMN delivery_target TEXT NOT NULL DEFAULT 'cashshop'"),
            ("items_delivered", "ALTER TABLE redeem_logs ADD COLUMN items_delivered INTEGER NOT NULL DEFAULT 0"),
            ("coin_progress_json", "ALTER TABLE redeem_logs ADD COLUMN coin_progress_json TEXT NOT NULL DEFAULT ''"),
        ] {
            if !has_col(col) {
                sqlx::query(ddl)
                    .execute(&self.pool)
                    .await
                    .map_err(|e| format!("升级 redeem_logs.{col} 失败: {e}"))?;
            }
        }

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

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS reward_templates (
                id             INTEGER PRIMARY KEY AUTOINCREMENT,
                name           TEXT NOT NULL UNIQUE,
                description    TEXT NOT NULL DEFAULT '',
                reward_payload TEXT NOT NULL,
                created_at     TEXT NOT NULL,
                updated_at     TEXT NOT NULL
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 reward_templates 表失败: {e}"))?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS i18n_overrides (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                category   TEXT NOT NULL,
                source_key TEXT NOT NULL,
                zh_label   TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                UNIQUE(category, source_key)
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 i18n_overrides 表失败: {e}"))?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS stat_presets (
                id           INTEGER PRIMARY KEY AUTOINCREMENT,
                login_name   TEXT    NOT NULL,
                character_id TEXT    NOT NULL,
                name         TEXT    NOT NULL,
                note         TEXT    NOT NULL DEFAULT '',
                strength     INTEGER NOT NULL DEFAULT 0,
                agility      INTEGER NOT NULL DEFAULT 0,
                vitality     INTEGER NOT NULL DEFAULT 0,
                energy       INTEGER NOT NULL DEFAULT 0,
                leadership   INTEGER NOT NULL DEFAULT 0,
                created_at   TEXT    NOT NULL,
                updated_at   TEXT    NOT NULL,
                UNIQUE(login_name, character_id, name)
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 stat_presets 表失败: {e}"))?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS character_snapshots (
                id                INTEGER PRIMARY KEY AUTOINCREMENT,
                login_name        TEXT    NOT NULL,
                character_id      TEXT    NOT NULL,
                character_name    TEXT    NOT NULL,
                captured_at       TEXT    NOT NULL,
                level             INTEGER NOT NULL DEFAULT 1,
                master_level      INTEGER NOT NULL DEFAULT 0,
                resets            INTEGER NOT NULL DEFAULT 0,
                experience        INTEGER NOT NULL DEFAULT 0,
                master_experience INTEGER NOT NULL DEFAULT 0,
                inventory_money   INTEGER NOT NULL DEFAULT 0,
                vault_money       INTEGER NOT NULL DEFAULT 0,
                w_coin_c          INTEGER NOT NULL DEFAULT 0,
                w_coin_p          INTEGER NOT NULL DEFAULT 0,
                goblin_points     INTEGER NOT NULL DEFAULT 0
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 character_snapshots 表失败: {e}"))?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS player_action_logs (
                id           INTEGER PRIMARY KEY AUTOINCREMENT,
                login_name   TEXT NOT NULL,
                character_id TEXT NOT NULL,
                action_type  TEXT NOT NULL,
                detail       TEXT NOT NULL DEFAULT '',
                created_at   TEXT NOT NULL
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| format!("初始化 player_action_logs 表失败: {e}"))?;

        for idx_sql in [
            "CREATE INDEX IF NOT EXISTS idx_redeem_logs_login ON redeem_logs(login_name, created_at DESC);",
            "CREATE INDEX IF NOT EXISTS idx_redeem_logs_code_login ON redeem_logs(code_id, login_name, status);",
            "CREATE INDEX IF NOT EXISTS idx_redeem_codes_created ON redeem_codes(created_at DESC);",
            "CREATE INDEX IF NOT EXISTS idx_announcements_sort ON announcements(enabled, pinned DESC, id DESC);",
            "CREATE INDEX IF NOT EXISTS idx_audit_created ON admin_audit_logs(id DESC);",
            "CREATE INDEX IF NOT EXISTS idx_stat_presets_char ON stat_presets(login_name, character_id, id DESC);",
            "CREATE INDEX IF NOT EXISTS idx_char_snapshots_char_time ON character_snapshots(character_id, captured_at ASC);",
            "CREATE INDEX IF NOT EXISTS idx_player_actions_lookup ON player_action_logs(login_name, character_id, action_type, created_at DESC);",
        ] {
            sqlx::query(idx_sql)
                .execute(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
        }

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

        let get_i32 = |k: &str, default: i32, min_v: i32, max_v: i32| -> i32 {
            map.get(k)
                .and_then(|v| v.trim().parse::<i32>().ok())
                .unwrap_or(default)
                .clamp(min_v, max_v)
        };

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
            allow_stat_reset: get_bool("allow_stat_reset", true),
            daily_stat_reset_limit: get_i32("daily_stat_reset_limit", 3, 0, 999),
            stat_reset_fee_type: get_str("stat_reset_fee_type", "free"),
            stat_reset_fee_amount: get_i32("stat_reset_fee_amount", 0, 0, 2_000_000_000),
            allow_batch_add_stats: get_bool("allow_batch_add_stats", true),
            allow_self_unstuck: get_bool("allow_self_unstuck", true),
            allow_self_clear_pk: get_bool("allow_self_clear_pk", true),
            clear_pk_fee_type: get_str("clear_pk_fee_type", "free"),
            clear_pk_fee_amount: get_i32("clear_pk_fee_amount", 0, 0, 2_000_000_000),
            live_map_refresh_secs: get_i32("live_map_refresh_secs", 30, 0, 600),
            show_home_highlights: get_bool("show_home_highlights", true),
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
        if !code_row.reward_kind.eq_ignore_ascii_case("coin") {
            let _ = tx.rollback().await;
            return Err(RedeemReserveError::Db(
                "该兑换码为游戏内道具/金币组合礼包，请前往「兑换码中心」预览物品并选择发放目标后兑换。".to_string(),
            ));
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

    #[allow(clippy::too_many_arguments)]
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
        if matches!(filter.coin_type, "WCoinC" | "WCoinP" | "GoblinPoints" | "Bundle" | "Zen" | "Item") {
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

    pub async fn list_logs_for_player_since(
        &self,
        login_name: &str,
        since_rfc3339: &str,
    ) -> Result<Vec<RedeemLogRow>, String> {
        sqlx::query_as(
            "SELECT * FROM redeem_logs WHERE lower(login_name) = lower(?) AND created_at >= ? ORDER BY id DESC LIMIT 2000",
        )
        .bind(login_name)
        .bind(since_rfc3339)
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
        // 将组合礼包（Bundle/Zen/Item）内包含的商城币金额一并计入累计发放 KPI（避免漏算小霸王币）
        let bundle_payloads: Vec<(String,)> = sqlx::query_as(
            "SELECT reward_payload FROM redeem_logs WHERE status = 'succeeded' AND coin_type IN ('Bundle', 'Zen', 'Item') AND reward_payload <> '' LIMIT 5000",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap_or_default();
        for (raw,) in bundle_payloads {
            if let Ok(entries) = serde_json::from_str::<Vec<crate::redeem::RewardEntry>>(&raw) {
                for entry in entries {
                    if let crate::redeem::RewardEntry::Coin { coin_type, amount } = entry {
                        if amount > 0 {
                            match coin_type.as_str() {
                                "WCoinC" => stats.granted_wc_c += amount as i64,
                                "WCoinP" => stats.granted_wc_p += amount as i64,
                                "GoblinPoints" => stats.granted_gp += amount as i64,
                                _ => {}
                            }
                        }
                    }
                }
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

    pub async fn export_codes_csv(
        &self,
        filter: &CodeFilter<'_>,
        catalog: &crate::catalog::OpenMuCatalog,
        overrides: &HashMap<(String, String), String>,
    ) -> Result<String, String> {
        let rows = self.list_codes_filtered(filter, 10_000).await?;
        let mut out = String::from("\u{FEFF}兑换码,类型/币种,金额,奖励明细（中文）,已用/上限,每人限兑一次,启用,过期时间,备注,创建时间\n");
        for r in rows {
            let reward_zh = crate::redeem::parse_code_rewards(&r)
                .map(|e| crate::redeem::summarize_rewards_zh(&e, catalog, overrides))
                .unwrap_or_else(|_| format!("{} {}", r.amount, r.coin_type));
            let exp = r.expires_at.unwrap_or_else(|| "永不过期".to_string());
            let once = if r.per_account_once == 1 { "是" } else { "否" };
            let enabled = if r.enabled == 1 { "是" } else { "否" };
            out.push_str(&format!(
                "{},{},{},{},{}/{},{},{},{},{},{}\n",
                csv_escape_cell(&r.code),
                csv_escape_cell(&r.coin_type),
                r.amount,
                csv_escape_cell(&reward_zh),
                r.used_count,
                r.max_uses,
                once,
                enabled,
                csv_escape_cell(&exp),
                csv_escape_cell(&r.note),
                csv_escape_cell(&r.created_at)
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
        let mut out = String::from("\u{FEFF}时间,兑换码,账号,币种/类型,数量,奖励明细,发放目标,状态,流水号,错误信息\n");
        for l in rows {
            let err = l.error_message.unwrap_or_default();
            out.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{}\n",
                csv_escape_cell(&l.created_at),
                csv_escape_cell(&l.code_text),
                csv_escape_cell(&l.login_name),
                csv_escape_cell(&l.coin_type),
                l.amount,
                csv_escape_cell(&l.reward_summary),
                csv_escape_cell(&l.delivery_target),
                csv_escape_cell(&l.status),
                csv_escape_cell(&l.reference),
                csv_escape_cell(&err)
            ));
        }
        Ok(out)
    }

    // --- V2 兑换码只读校验、多物品礼包制码与原子预占 ---
    pub async fn inspect_code_for_account(&self, raw_code: &str, login_name: &str) -> Result<CodeInspectResult, String> {
        let normalized = raw_code.trim().to_ascii_uppercase();
        if normalized.is_empty() {
            return Ok(CodeInspectResult {
                code: None,
                already_used_at: None,
            });
        }
        let code: Option<RedeemCodeRow> = sqlx::query_as("SELECT * FROM redeem_codes WHERE code = ?")
            .bind(&normalized)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        let already_used_at = if let Some(ref c) = code {
            let used: Option<(String,)> = sqlx::query_as(
                "SELECT created_at FROM redeem_logs WHERE code_id = ? AND lower(login_name) = lower(?) AND status IN ('pending', 'succeeded', 'uncertain') ORDER BY id DESC LIMIT 1",
            )
            .bind(c.id)
            .bind(login_name)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
            used.map(|(ts,)| ts)
        } else {
            None
        };
        Ok(CodeInspectResult {
            code,
            already_used_at,
        })
    }

    pub async fn create_bundle_codes_batch(&self, params: CreateBundleBatchParams) -> Result<Vec<String>, String> {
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
                    (code, coin_type, amount, reward_kind, reward_payload, template_id, max_uses, used_count, per_account_once, note, enabled, expires_at, created_at)
                VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?, 1, ?, ?)
                "#,
            )
            .bind(&code)
            .bind(&params.coin_type)
            .bind(params.amount.max(0))
            .bind(&params.reward_kind)
            .bind(&params.reward_payload)
            .bind(params.template_id)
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

    pub async fn reserve_redeem_v2(
        &self,
        raw_code: &str,
        login_name: &str,
        delivery_target: &str,
        reward_summary: &str,
        reward_payload: &str,
    ) -> Result<RedeemReservationV2, RedeemReserveError> {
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
            INSERT INTO redeem_logs
                (code_id, code_text, login_name, coin_type, amount, reward_summary, reward_payload, delivery_target, items_delivered, coin_progress_json, reference, status, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, 0, '', ?, 'pending', ?, ?)
            "#,
        )
        .bind(code_row.id)
        .bind(&code_row.code)
        .bind(login_name)
        .bind(&code_row.coin_type)
        .bind(code_row.amount)
        .bind(reward_summary)
        .bind(reward_payload)
        .bind(delivery_target)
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

        Ok(RedeemReservationV2 {
            log_id,
            code_id: code_row.id,
            code_text: code_row.code,
            coin_type: code_row.coin_type,
            amount: code_row.amount,
            reward_kind: code_row.reward_kind,
            reward_payload: code_row.reward_payload,
            note: code_row.note,
            reference,
        })
    }

    pub async fn mark_redeem_items_delivered(&self, log_id: i64) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        sqlx::query("UPDATE redeem_logs SET items_delivered = 1, updated_at = ? WHERE id = ?")
            .bind(&now_str)
            .bind(log_id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn update_redeem_coin_progress(&self, log_id: i64, progress_json: &str) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        sqlx::query("UPDATE redeem_logs SET coin_progress_json = ?, updated_at = ? WHERE id = ?")
            .bind(progress_json)
            .bind(&now_str)
            .bind(log_id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn record_manual_bundle_grant(
        &self,
        login_name: &str,
        summary: &str,
        payload_json: &str,
        delivery_target: &str,
        items_delivered: bool,
        coin_progress_json: &str,
        reference: &str,
        status: &str,
        err: Option<&str>,
    ) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO redeem_logs
                (code_id, code_text, login_name, coin_type, amount, reward_summary, reward_payload, delivery_target, items_delivered, coin_progress_json, reference, grant_id, status, error_message, created_at, updated_at)
            VALUES (NULL, '[GM直发道具]', ?, 'Bundle', 0, ?, ?, ?, ?, ?, ?, NULL, ?, ?, ?, ?)
            "#,
        )
        .bind(login_name)
        .bind(summary)
        .bind(payload_json)
        .bind(delivery_target)
        .bind(if items_delivered { 1i64 } else { 0i64 })
        .bind(coin_progress_json)
        .bind(reference)
        .bind(status)
        .bind(err)
        .bind(&now_str)
        .bind(&now_str)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn record_fee_refund_log(
        &self,
        login_name: &str,
        coin_type: &str,
        amount: i32,
        reference: &str,
        status: &str,
        err: Option<&str>,
    ) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        let summary = format!("自助操作失败退款 +{} {}", amount, coin_type);
        sqlx::query(
            r#"
            INSERT INTO redeem_logs
                (code_id, code_text, login_name, coin_type, amount, reward_summary, reward_payload, delivery_target, items_delivered, coin_progress_json, reference, grant_id, status, error_message, created_at, updated_at)
            VALUES (NULL, '[自助服务退款]', ?, ?, ?, ?, '', '商城账号', 1, '', ?, NULL, ?, ?, ?, ?)
            "#,
        )
        .bind(login_name)
        .bind(coin_type)
        .bind(amount as i64)
        .bind(&summary)
        .bind(reference)
        .bind(status)
        .bind(err)
        .bind(&now_str)
        .bind(&now_str)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn list_batch_summaries(&self) -> Result<Vec<BatchSummaryRow>, String> {
        let now_str = Utc::now().to_rfc3339();
        sqlx::query_as(
            r#"
            SELECT
                CASE WHEN note = '' THEN '(未分组)' ELSE note END AS note,
                MAX(coin_type) AS coin_type,
                MAX(reward_kind) AS reward_kind,
                MAX(reward_payload) AS sample_payload,
                MAX(amount) AS sample_amount,
                COUNT(*) AS total_codes,
                COALESCE(SUM(max_uses), 0) AS total_max_uses,
                COALESCE(SUM(used_count), 0) AS total_used,
                SUM(CASE WHEN enabled = 1 AND used_count < max_uses AND (expires_at IS NULL OR expires_at > ?) THEN 1 ELSE 0 END) AS active_codes,
                MAX(created_at) AS latest_created_at
            FROM redeem_codes
            GROUP BY CASE WHEN note = '' THEN '(未分组)' ELSE note END
            ORDER BY latest_created_at DESC
            LIMIT 30
            "#,
        )
        .bind(&now_str)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    // --- B1 礼包模板库 ---
    pub async fn list_templates(&self) -> Result<Vec<RewardTemplateRow>, String> {
        sqlx::query_as("SELECT * FROM reward_templates ORDER BY id DESC LIMIT 100")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    #[allow(dead_code)]
    pub async fn get_template(&self, id: i64) -> Result<Option<RewardTemplateRow>, String> {
        sqlx::query_as("SELECT * FROM reward_templates WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn create_template(&self, name: &str, description: &str, reward_payload: &str) -> Result<i64, String> {
        let now_str = Utc::now().to_rfc3339();
        let res = sqlx::query(
            "INSERT INTO reward_templates (name, description, reward_payload, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(name.trim())
        .bind(description.trim())
        .bind(reward_payload)
        .bind(&now_str)
        .bind(&now_str)
        .execute(&self.pool)
        .await
        .map_err(|e| format!("保存礼包模板失败（名称可能重复）：{e}"))?;
        Ok(res.last_insert_rowid())
    }

    pub async fn delete_template(&self, id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM reward_templates WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // --- B3 自定义中文词典覆盖 ---
    pub async fn list_i18n_overrides(&self) -> Result<Vec<I18nOverrideRow>, String> {
        sqlx::query_as("SELECT * FROM i18n_overrides ORDER BY category ASC, source_key ASC LIMIT 1000")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn load_i18n_override_map(&self) -> Result<HashMap<(String, String), String>, String> {
        let rows: Vec<(String, String, String)> =
            sqlx::query_as("SELECT category, source_key, zh_label FROM i18n_overrides")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .map(|(cat, key, val)| ((cat, key), val))
            .collect())
    }

    pub async fn upsert_i18n_override(&self, category: &str, source_key: &str, zh_label: &str) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO i18n_overrides (category, source_key, zh_label, updated_at)
            VALUES (?, ?, ?, ?)
            ON CONFLICT(category, source_key) DO UPDATE SET zh_label = excluded.zh_label, updated_at = excluded.updated_at
            "#,
        )
        .bind(category.trim())
        .bind(source_key.trim())
        .bind(zh_label.trim())
        .bind(&now_str)
        .execute(&self.pool)
        .await
        .map_err(|e| format!("保存译名失败：{e}"))?;
        Ok(())
    }

    pub async fn delete_i18n_override(&self, id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM i18n_overrides WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // --- 玩家角色加点预设（单角色最多 10 套） ---
    pub async fn list_stat_presets(&self, login_name: &str, character_id: &str) -> Result<Vec<StatPresetRow>, String> {
        sqlx::query_as(
            "SELECT * FROM stat_presets WHERE lower(login_name) = lower(?) AND character_id = ? ORDER BY id DESC",
        )
        .bind(login_name)
        .bind(character_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    pub async fn get_stat_preset(&self, id: i64, login_name: &str, character_id: &str) -> Result<Option<StatPresetRow>, String> {
        sqlx::query_as(
            "SELECT * FROM stat_presets WHERE id = ? AND lower(login_name) = lower(?) AND character_id = ?",
        )
        .bind(id)
        .bind(login_name)
        .bind(character_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn save_stat_preset(
        &self,
        login_name: &str,
        character_id: &str,
        name: &str,
        note: &str,
        strength: i32,
        agility: i32,
        vitality: i32,
        energy: i32,
        leadership: i32,
    ) -> Result<i64, String> {
        let clean_name = name.trim();
        if clean_name.is_empty() || clean_name.chars().count() > 30 {
            return Err("预设名称需为 1～30 个字符。".to_string());
        }
        let now_str = Utc::now().to_rfc3339();
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| e.to_string())?;

        let existing: Option<(i64,)> = sqlx::query_as(
            "SELECT id FROM stat_presets WHERE lower(login_name) = lower(?) AND character_id = ? AND name = ?",
        )
        .bind(login_name)
        .bind(character_id)
        .bind(clean_name)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let id = if let Some((eid,)) = existing {
            sqlx::query(
                "UPDATE stat_presets SET note = ?, strength = ?, agility = ?, vitality = ?, energy = ?, leadership = ?, updated_at = ? WHERE id = ?",
            )
            .bind(note.trim())
            .bind(strength)
            .bind(agility)
            .bind(vitality)
            .bind(energy)
            .bind(leadership)
            .bind(&now_str)
            .bind(eid)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            eid
        } else {
            let (cnt,): (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM stat_presets WHERE lower(login_name) = lower(?) AND character_id = ?",
            )
            .bind(login_name)
            .bind(character_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            if cnt >= 10 {
                let _ = tx.rollback().await;
                return Err("单个角色最多保存 10 套加点预设，请先删除旧预设或覆盖同名方案。".to_string());
            }
            let res = sqlx::query(
                r#"
                INSERT INTO stat_presets
                    (login_name, character_id, name, note, strength, agility, vitality, energy, leadership, created_at, updated_at)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
            )
            .bind(login_name)
            .bind(character_id)
            .bind(clean_name)
            .bind(note.trim())
            .bind(strength)
            .bind(agility)
            .bind(vitality)
            .bind(energy)
            .bind(leadership)
            .bind(&now_str)
            .bind(&now_str)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            res.last_insert_rowid()
        };
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(id)
    }

    pub async fn delete_stat_preset(&self, id: i64, login_name: &str, character_id: &str) -> Result<(), String> {
        sqlx::query("DELETE FROM stat_presets WHERE id = ? AND lower(login_name) = lower(?) AND character_id = ?")
            .bind(id)
            .bind(login_name)
            .bind(character_id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // --- 玩家自助操作日志与北京时间每日次数配额 ---
    fn today_beijing_start_utc_rfc3339() -> String {
        let bj = beijing_offset();
        let today_bj = Utc::now().with_timezone(&bj).date_naive();
        let start_bj = today_bj
            .and_hms_opt(0, 0, 0)
            .expect("midnight")
            .and_local_timezone(bj)
            .single()
            .expect("fixed offset unambiguous");
        start_bj.with_timezone(&Utc).to_rfc3339()
    }

    pub async fn count_today_player_actions(
        &self,
        login_name: &str,
        character_id: &str,
        action_types: &[&str],
    ) -> Result<i64, String> {
        if action_types.is_empty() {
            return Ok(0);
        }
        let start_utc = Self::today_beijing_start_utc_rfc3339();
        let mut qb = QueryBuilder::<Sqlite>::new(
            "SELECT COUNT(*) FROM player_action_logs WHERE lower(login_name) = lower(",
        );
        qb.push_bind(login_name);
        qb.push(") AND character_id = ");
        qb.push_bind(character_id);
        qb.push(" AND created_at >= ");
        qb.push_bind(start_utc);
        qb.push(" AND action_type IN (");
        let mut sep = qb.separated(", ");
        for t in action_types {
            sep.push_bind(*t);
        }
        sep.push_unseparated(")");
        let (cnt,): (i64,) = qb
            .build_query_as()
            .fetch_one(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(cnt)
    }

    /// 原子校验并预占北京时间当日自助操作配额（防并发双发绕过上限）；失败时调用 `rollback_player_action` 释放
    pub async fn reserve_daily_player_action(
        &self,
        login_name: &str,
        character_id: &str,
        action_type: &str,
        shared_action_types: &[&str],
        daily_limit: i32,
        detail: &str,
    ) -> Result<i64, String> {
        let start_utc = Self::today_beijing_start_utc_rfc3339();
        let now_str = Utc::now().to_rfc3339();
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| e.to_string())?;

        if daily_limit > 0 && !shared_action_types.is_empty() {
            let mut qb = QueryBuilder::<Sqlite>::new(
                "SELECT COUNT(*) FROM player_action_logs WHERE lower(login_name) = lower(",
            );
            qb.push_bind(login_name);
            qb.push(") AND character_id = ");
            qb.push_bind(character_id);
            qb.push(" AND created_at >= ");
            qb.push_bind(&start_utc);
            qb.push(" AND action_type IN (");
            let mut sep = qb.separated(", ");
            for t in shared_action_types {
                sep.push_bind(*t);
            }
            sep.push_unseparated(")");
            let (cnt,): (i64,) = qb
                .build_query_as()
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            if cnt >= daily_limit as i64 {
                let _ = tx.rollback().await;
                return Err(format!(
                    "今日洗点/切换预设次数已达上限（{daily_limit} 次/天，北京时间 00:00 重置）。"
                ));
            }
        }

        let res = sqlx::query(
            "INSERT INTO player_action_logs (login_name, character_id, action_type, detail, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(login_name)
        .bind(character_id)
        .bind(action_type)
        .bind(detail)
        .bind(&now_str)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        let id = res.last_insert_rowid();
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(id)
    }

    pub async fn rollback_player_action(&self, id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM player_action_logs WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn update_player_action_detail(&self, id: i64, detail: &str) -> Result<(), String> {
        sqlx::query("UPDATE player_action_logs SET detail = ? WHERE id = ?")
            .bind(detail)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn log_player_action(
        &self,
        login_name: &str,
        character_id: &str,
        action_type: &str,
        detail: &str,
    ) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO player_action_logs (login_name, character_id, action_type, detail, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(login_name)
        .bind(character_id)
        .bind(action_type)
        .bind(detail)
        .bind(&now_str)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    // --- 角色周期收益快照 ---
    pub async fn insert_character_snapshots(&self, rows: &[NewCharacterSnapshot]) -> Result<usize, String> {
        if rows.is_empty() {
            return Ok(0);
        }
        let now_str = Utc::now().to_rfc3339();
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| e.to_string())?;
        for r in rows {
            sqlx::query(
                r#"
                INSERT INTO character_snapshots
                    (login_name, character_id, character_name, captured_at, level, master_level, resets, experience, master_experience, inventory_money, vault_money, w_coin_c, w_coin_p, goblin_points)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
            )
            .bind(&r.login_name)
            .bind(&r.character_id)
            .bind(&r.character_name)
            .bind(&now_str)
            .bind(r.level)
            .bind(r.master_level)
            .bind(r.resets)
            .bind(r.experience)
            .bind(r.master_experience)
            .bind(r.inventory_money)
            .bind(r.vault_money)
            .bind(r.w_coin_c)
            .bind(r.w_coin_p)
            .bind(r.goblin_points)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(rows.len())
    }

    pub async fn list_character_snapshots_since(
        &self,
        character_id: &str,
        since_rfc3339: &str,
    ) -> Result<Vec<CharacterSnapshotRow>, String> {
        sqlx::query_as(
            "SELECT * FROM character_snapshots WHERE character_id = ? AND captured_at >= ? ORDER BY captured_at ASC LIMIT 2000",
        )
        .bind(character_id)
        .bind(since_rfc3339)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    pub async fn prune_old_snapshots(&self, keep_days: i64) -> Result<u64, String> {
        let cutoff = (Utc::now() - chrono::Duration::days(keep_days.max(7))).to_rfc3339();
        let res = sqlx::query("DELETE FROM character_snapshots WHERE captured_at < ?")
            .bind(&cutoff)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(res.rows_affected())
    }
}

/// CSV 单元格转义并中和公式注入（防 Excel/Calc 执行 `= + - @ \t \r` 开头的恶意公式）
pub fn csv_escape_cell(raw: &str) -> String {
    let trimmed_start = raw.trim_start_matches(' ');
    let neutralized = match trimmed_start.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{raw}"),
        _ => raw.to_string(),
    };
    let escaped = neutralized.replace('"', "\"\"");
    format!("\"{escaped}\"")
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
            launcher_chat_port: 45980,
            launcher_max_clients: 5,
            launcher_latest_version: "1.0.0".into(),
            launcher_min_version: "1.0.0".into(),
            launcher_patch_dir: None,
            launcher_download_url: None,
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

    #[tokio::test]
    async fn migrates_legacy_sqlite_schema_without_losing_rows_and_accepts_bundle_codes() {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        // 手动构建旧版带严格 CHECK 约束的表并写入历史数据
        sqlx::query(
            r#"
            CREATE TABLE redeem_codes (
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
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            r#"
            CREATE TABLE redeem_logs (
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
        .execute(&pool)
        .await
        .unwrap();
        let now = Utc::now().to_rfc3339();
        sqlx::query("INSERT INTO redeem_codes (id, code, coin_type, amount, max_uses, used_count, per_account_once, note, enabled, created_at) VALUES (7, 'OLD-CODE-1111', 'WCoinC', 500, 5, 1, 1, '旧礼包', 1, ?)")
            .bind(&now)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO redeem_logs (code_id, code_text, login_name, coin_type, amount, reference, status, created_at, updated_at) VALUES (7, 'OLD-CODE-1111', 'alice', 'WCoinC', 500, 'ref-old-1', 'succeeded', ?, ?)")
            .bind(&now)
            .bind(&now)
            .execute(&pool)
            .await
            .unwrap();

        let db = Db { pool };
        db.migrate().await.unwrap();

        // 历史记录和外键完整保留，且可检出 alice 已兑换过旧码
        let inspect = db.inspect_code_for_account("OLD-CODE-1111", "alice").await.unwrap();
        assert!(inspect.already_used_at.is_some());
        assert_eq!(inspect.code.as_ref().unwrap().id, 7);

        // 可创建新 Bundle 类型兑换码（coin_type='Bundle', amount=0）
        let bundle_codes = db
            .create_bundle_codes_batch(CreateBundleBatchParams {
                reward_kind: "bundle".into(),
                coin_type: "Bundle".into(),
                amount: 0,
                reward_payload: r#"[{"kind":"zen","amount":100000}]"#.into(),
                template_id: None,
                quantity: 2,
                max_uses: 1,
                per_account_once: true,
                prefix: "PKG".into(),
                expires_days: Some(30),
                note: "新组合包".into(),
            })
            .await
            .unwrap();
        assert_eq!(bundle_codes.len(), 2);
        let summaries = db.list_batch_summaries().await.unwrap();
        assert!(summaries.iter().any(|s| s.note == "新组合包" && s.total_codes == 2));
    }

    #[tokio::test]
    async fn stat_presets_daily_quota_templates_i18n_and_snapshots_work() {
        let db = Db::open_in_memory().await.unwrap();
        // 预设最多 10 套
        for i in 1..=10 {
            db.save_stat_preset("hero01", "char-uuid-1", &format!("方案{i}"), "", 100, 200, 300, 400, 0)
                .await
                .unwrap();
        }
        assert!(db
            .save_stat_preset("hero01", "char-uuid-1", "方案11", "", 100, 200, 300, 400, 0)
            .await
            .is_err());
        assert_eq!(db.list_stat_presets("hero01", "char-uuid-1").await.unwrap().len(), 10);

        // 每日配额计数
        assert_eq!(db.count_today_player_actions("hero01", "char-uuid-1", &["stat_reset", "preset_apply"]).await.unwrap(), 0);
        db.log_player_action("hero01", "char-uuid-1", "stat_reset", "测试洗点").await.unwrap();
        db.log_player_action("hero01", "char-uuid-1", "preset_apply", "测试切换预设").await.unwrap();
        assert_eq!(db.count_today_player_actions("hero01", "char-uuid-1", &["stat_reset", "preset_apply"]).await.unwrap(), 2);

        // 模板与词典覆盖 CRUD
        let tid = db.create_template("新手包", "含祝福宝石", r#"[{"kind":"zen","amount":50000}]"#).await.unwrap();
        assert!(db.get_template(tid).await.unwrap().is_some());
        db.delete_template(tid).await.unwrap();
        assert!(db.get_template(tid).await.unwrap().is_none());

        db.upsert_i18n_override("item", "14:13", "定制祝福宝石").await.unwrap();
        let ov_map = db.load_i18n_override_map().await.unwrap();
        assert_eq!(ov_map.get(&("item".to_string(), "14:13".to_string())).map(String::as_str), Some("定制祝福宝石"));

        // 角色快照写入与查询
        let snap = NewCharacterSnapshot {
            login_name: "hero01".into(),
            character_id: "char-uuid-1".into(),
            character_name: "KnightA".into(),
            level: 350,
            master_level: 0,
            resets: 1,
            experience: 1_000_000,
            master_experience: 0,
            inventory_money: 500_000,
            vault_money: 2_000_000,
            w_coin_c: 100,
            w_coin_p: 50,
            goblin_points: 20,
        };
        assert_eq!(db.insert_character_snapshots(&[snap]).await.unwrap(), 1);
        let since = (Utc::now() - chrono::Duration::days(1)).to_rfc3339();
        assert_eq!(db.list_character_snapshots_since("char-uuid-1", &since).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn daily_quota_atomic_reservation_and_csv_formula_neutralization() {
        let db = Db::open_in_memory().await.unwrap();
        let id1 = db
            .reserve_daily_player_action("hero", "c1", "stat_reset", &["stat_reset", "preset_apply"], 2, "1")
            .await
            .unwrap();
        let _id2 = db
            .reserve_daily_player_action("hero", "c1", "preset_apply", &["stat_reset", "preset_apply"], 2, "2")
            .await
            .unwrap();
        // 3rd attempt must be blocked even after >200 other actions
        for _ in 0..205 {
            db.log_player_action("hero", "c1", "batch_add", "spam").await.unwrap();
        }
        assert!(db
            .reserve_daily_player_action("hero", "c1", "stat_reset", &["stat_reset", "preset_apply"], 2, "3")
            .await
            .is_err());
        // Rollback frees slot
        db.rollback_player_action(id1).await.unwrap();
        assert!(db
            .reserve_daily_player_action("hero", "c1", "stat_reset", &["stat_reset", "preset_apply"], 2, "3-ok")
            .await
            .is_ok());

        // CSV formula injection neutralization
        assert_eq!(csv_escape_cell("=CMD()"), "\"'=CMD()\"");
        assert_eq!(csv_escape_cell("+1+1"), "\"'+1+1\"");
        assert_eq!(csv_escape_cell("@SUM(A1)"), "\"'@SUM(A1)\"");
        assert_eq!(csv_escape_cell("普通文本\"含引号\""), "\"普通文本\"\"含引号\"\"\"");
    }

    #[tokio::test]
    async fn reserve_redeem_v2_accepts_bundle_zen_while_v1_rejects() {
        let db = Db::open_in_memory().await.unwrap();
        let codes = db
            .create_bundle_codes_batch(CreateBundleBatchParams {
                reward_kind: "bundle".into(),
                coin_type: "Zen".into(),
                amount: 10_000_000,
                reward_payload: r#"[{"kind":"zen","amount":10000000}]"#.into(),
                template_id: None,
                prefix: "ZEN".into(),
                quantity: 1,
                max_uses: 1,
                per_account_once: true,
                expires_days: None,
                note: "1000W Zen test".into(),
            })
            .await
            .unwrap();
        let code = &codes[0];

        // v1 coin-only endpoint must still reject bundle/zen codes.
        assert!(db.reserve_redeem(code, "hero01").await.is_err());

        // v2 batch/workbench endpoint must allow bundle/zen/item codes.
        let resv = db
            .reserve_redeem_v2(
                code,
                "hero01",
                "公共仓库",
                "游戏金币 (Zen) +10,000,000",
                r#"[{"kind":"zen","amount":10000000}]"#,
            )
            .await
            .expect("reserve_redeem_v2 should allow bundle/zen codes");
        assert_eq!(resv.reward_kind, "bundle");
        assert_eq!(resv.amount, 10_000_000);
    }
}
