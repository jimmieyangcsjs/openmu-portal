use chrono::{DateTime, Utc};
use sqlx::postgres::PgPoolOptions;
use sqlx::{FromRow, PgPool, QueryBuilder};
use std::collections::HashMap;
use std::time::Duration;
use uuid::Uuid;

// OpenMU Stats.cs 固定 AttributeDefinition GUID
const STAT_STRENGTH: &str = "123282fe-fead-448e-ad2c-baece939b4b1";
const STAT_AGILITY: &str = "1ae9c014-e3cd-4703-bd05-1b65f5f94ceb";
const STAT_VITALITY: &str = "6ca5c3a6-b109-45a5-87a7-fdcb107b4982";
const STAT_ENERGY: &str = "01b0ef28-f7a0-46b5-97ba-2b624a54cd75";
const STAT_LEADERSHIP: &str = "6af2c9df-3ae4-4721-8462-9a8ec7f56fe4";
const STAT_LEVEL: &str = "560931ad-0901-4342-b7f4-fd2e2fcc0563";
const STAT_MASTER_LEVEL: &str = "70cd8c10-391a-4c51-9aa4-a854600e3a9f";
const STAT_RESETS: &str = "89a891a7-f9f9-4ab5-af36-12056e53a5f7";

#[derive(Clone)]
pub struct OpenMuPg {
    pool: PgPool,
}

#[derive(Debug, Clone, Default)]
pub struct PgStats {
    pub total_accounts: i64,
    pub active_accounts: i64,
    pub banned_accounts: i64,
    pub gm_accounts: i64,
    pub total_characters: i64,
    pub today_registrations: i64,
    pub total_guilds: i64,
    pub total_wc_c: i64,
    pub total_wc_p: i64,
    pub total_gp: i64,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct PgAccountRow {
    pub id: Uuid,
    pub login_name: String,
    pub email: String,
    pub state: i32,
    pub registration_date: DateTime<Utc>,
    pub last_seen_date: DateTime<Utc>,
    pub chat_ban_until: Option<DateTime<Utc>>,
    pub w_coin_c: i32,
    pub w_coin_p: i32,
    pub goblin_points: i32,
    pub is_vault_extended: bool,
    pub char_count: i64,
    pub max_level: i32,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct PgAccountDetail {
    pub id: Uuid,
    pub login_name: String,
    pub email: String,
    pub state: i32,
    pub language_iso_code: String,
    pub security_code: String,
    pub vault_password: String,
    pub is_vault_extended: bool,
    pub is_bot: bool,
    pub is_template: bool,
    pub registration_date: DateTime<Utc>,
    pub last_seen_date: DateTime<Utc>,
    pub chat_ban_until: Option<DateTime<Utc>>,
    pub w_coin_c: i32,
    pub w_coin_p: i32,
    pub goblin_points: i32,
    pub vault_id: Option<Uuid>,
    pub vault_money: Option<i32>,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct PgCharacterRow {
    pub id: Uuid,
    pub account_id: Option<Uuid>,
    pub login_name: String,
    pub name: String,
    pub class_name: String,
    pub character_slot: i16,
    pub character_status: i32,
    pub hero_state: i32,
    pub pk_count: i32,
    pub map_name: Option<String>,
    pub position_x: i16,
    pub position_y: i16,
    pub money: Option<i32>,
    pub level: i32,
    pub master_level: i32,
    pub resets: i32,
    pub guild_id: Option<Uuid>,
    pub guild_name: Option<String>,
    pub guild_status: Option<i16>,
    pub create_date: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct PgCharacterDetail {
    pub id: Uuid,
    pub account_id: Option<Uuid>,
    pub login_name: String,
    pub name: String,
    pub class_name: String,
    pub character_slot: i16,
    pub character_status: i32,
    pub hero_state: i32,
    pub state_remaining_seconds: i32,
    pub pk_count: i32,
    pub level_up_points: i32,
    pub master_level_up_points: i32,
    pub inventory_extensions: i32,
    pub experience: i64,
    pub master_experience: i64,
    pub current_map_id: Option<Uuid>,
    pub map_name: Option<String>,
    pub position_x: i16,
    pub position_y: i16,
    pub inventory_id: Option<Uuid>,
    pub money: Option<i32>,
    pub guild_id: Option<Uuid>,
    pub guild_name: Option<String>,
    pub guild_status: Option<i16>,
    pub create_date: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct PgCharacterStats {
    pub level: i32,
    pub master_level: i32,
    pub resets: i32,
    pub strength: i32,
    pub agility: i32,
    pub vitality: i32,
    pub energy: i32,
    pub leadership: i32,
}

#[derive(Debug, Clone, FromRow)]
pub struct PgMapOption {
    pub id: Uuid,
    pub number: i32,
    pub name: String,
}

pub struct AccountListFilter<'a> {
    pub search: &'a str,
    pub state_filter: &'a str,
    pub sort: &'a str,
    pub page: i64,
    pub page_size: i64,
}

pub struct UpdateAccountParams<'a> {
    pub email: &'a str,
    pub language_iso_code: &'a str,
    pub security_code: &'a str,
    pub vault_password: &'a str,
    pub is_vault_extended: bool,
    pub state: i32,
    pub vault_money: Option<i32>,
    pub chat_ban_action: &'a str,
}

pub struct UpdateCharacterParams {
    pub character_status: i32,
    pub hero_state: i32,
    pub pk_count: i32,
    pub level_up_points: i32,
    pub master_level_up_points: i32,
    pub inventory_extensions: i32,
    pub current_map_id: Option<Uuid>,
    pub position_x: i16,
    pub position_y: i16,
    pub money: Option<i32>,
    pub stats: PgCharacterStats,
}

impl OpenMuPg {
    pub fn connect_lazy(url: &str) -> Result<Self, String> {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(5))
            .connect_lazy(url)
            .map_err(|e| format!("初始化 OpenMU PostgreSQL 连接池失败：{e}"))?;
        Ok(Self { pool })
    }

    pub async fn get_stats(&self) -> Result<PgStats, String> {
        let acc_row: (i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            r#"
            SELECT
                COUNT(*)::bigint,
                COUNT(*) FILTER (WHERE "State" = 0)::bigint,
                COUNT(*) FILTER (WHERE "State" IN (4, 5))::bigint,
                COUNT(*) FILTER (WHERE "State" IN (2, 3))::bigint,
                COUNT(*) FILTER (WHERE ("RegistrationDate" AT TIME ZONE 'Asia/Shanghai')::date = (NOW() AT TIME ZONE 'Asia/Shanghai')::date)::bigint,
                COALESCE(SUM("WCoinC")::bigint, 0),
                COALESCE(SUM("WCoinP")::bigint, 0),
                COALESCE(SUM("GoblinPoints")::bigint, 0)
            FROM data."Account"
            "#,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| format!("读取账号统计失败：{e}"))?;

        let (total_characters,): (i64,) = sqlx::query_as(r#"SELECT COUNT(*)::bigint FROM data."Character""#)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| format!("读取角色统计失败：{e}"))?;

        let (total_guilds,): (i64,) = sqlx::query_as(r#"SELECT COUNT(*)::bigint FROM guild."Guild""#)
            .fetch_one(&self.pool)
            .await
            .unwrap_or((0,));

        Ok(PgStats {
            total_accounts: acc_row.0,
            active_accounts: acc_row.1,
            banned_accounts: acc_row.2,
            gm_accounts: acc_row.3,
            today_registrations: acc_row.4,
            total_wc_c: acc_row.5,
            total_wc_p: acc_row.6,
            total_gp: acc_row.7,
            total_characters,
            total_guilds,
        })
    }

    pub async fn list_accounts(&self, filter: &AccountListFilter<'_>) -> Result<(Vec<PgAccountRow>, i64), String> {
        let kw = filter.search.trim();
        let page = filter.page.max(1);
        let page_size = filter.page_size.clamp(5, 100);
        let offset = (page - 1) * page_size;

        let mut count_qb = QueryBuilder::<sqlx::Postgres>::new(
            r#"SELECT COUNT(*)::bigint FROM data."Account" a WHERE 1=1"#,
        );
        push_account_filters(&mut count_qb, kw, filter.state_filter);
        let (total,): (i64,) = count_qb
            .build_query_as()
            .fetch_one(&self.pool)
            .await
            .map_err(|e| format!("统计账号数量失败：{e}"))?;

        let level_uuid = Uuid::parse_str(STAT_LEVEL).expect("valid stat uuid");
        let mut qb = QueryBuilder::<sqlx::Postgres>::new(
            r#"
            SELECT
                a."Id" AS id,
                a."LoginName" AS login_name,
                a."EMail" AS email,
                a."State" AS state,
                a."RegistrationDate" AS registration_date,
                a."LastSeenDate" AS last_seen_date,
                a."ChatBanUntil" AS chat_ban_until,
                a."WCoinC" AS w_coin_c,
                a."WCoinP" AS w_coin_p,
                a."GoblinPoints" AS goblin_points,
                a."IsVaultExtended" AS is_vault_extended,
                COALESCE(cs.char_count, 0)::bigint AS char_count,
                COALESCE(cs.max_level, 0)::int4 AS max_level
            FROM data."Account" a
            LEFT JOIN (
                SELECT
                    c."AccountId" AS account_id,
                    COUNT(*)::bigint AS char_count,
                    COALESCE(MAX(ROUND(sa."Value")::int4), 0) AS max_level
                FROM data."Character" c
                LEFT JOIN data."StatAttribute" sa
                    ON sa."CharacterId" = c."Id" AND sa."DefinitionId" = "#,
        );
        qb.push_bind(level_uuid);
        qb.push(
            r#"
                GROUP BY c."AccountId"
            ) cs ON cs.account_id = a."Id"
            WHERE 1=1"#,
        );
        push_account_filters(&mut qb, kw, filter.state_filter);

        let order_sql = match filter.sort {
            "seen_desc" => r#" ORDER BY a."LastSeenDate" DESC, a."LoginName" ASC"#,
            "login_asc" => r#" ORDER BY a."LoginName" ASC"#,
            "chars_desc" => r#" ORDER BY COALESCE(cs.char_count, 0) DESC, a."RegistrationDate" DESC"#,
            _ => r#" ORDER BY a."RegistrationDate" DESC, a."LoginName" ASC"#,
        };
        qb.push(order_sql);
        qb.push(" LIMIT ");
        qb.push_bind(page_size);
        qb.push(" OFFSET ");
        qb.push_bind(offset);

        let rows: Vec<PgAccountRow> = qb
            .build_query_as()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| format!("查询账号列表失败：{e}"))?;

        Ok((rows, total))
    }

    pub async fn get_account_detail(&self, login_name: &str) -> Result<Option<(PgAccountDetail, Vec<PgCharacterRow>)>, String> {
        let acc: Option<PgAccountDetail> = sqlx::query_as(
            r#"
            SELECT
                a."Id" AS id,
                a."LoginName" AS login_name,
                a."EMail" AS email,
                a."State" AS state,
                a."LanguageIsoCode" AS language_iso_code,
                a."SecurityCode" AS security_code,
                a."VaultPassword" AS vault_password,
                a."IsVaultExtended" AS is_vault_extended,
                a."IsBot" AS is_bot,
                a."IsTemplate" AS is_template,
                a."RegistrationDate" AS registration_date,
                a."LastSeenDate" AS last_seen_date,
                a."ChatBanUntil" AS chat_ban_until,
                a."WCoinC" AS w_coin_c,
                a."WCoinP" AS w_coin_p,
                a."GoblinPoints" AS goblin_points,
                a."VaultId" AS vault_id,
                ist."Money" AS vault_money
            FROM data."Account" a
            LEFT JOIN data."ItemStorage" ist ON ist."Id" = a."VaultId"
            WHERE lower(a."LoginName") = lower($1)
            LIMIT 1
            "#,
        )
        .bind(login_name.trim())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("读取账号详情失败：{e}"))?;

        let Some(account) = acc else {
            return Ok(None);
        };

        let level_id = Uuid::parse_str(STAT_LEVEL).expect("valid");
        let master_id = Uuid::parse_str(STAT_MASTER_LEVEL).expect("valid");
        let reset_id = Uuid::parse_str(STAT_RESETS).expect("valid");

        let chars: Vec<PgCharacterRow> = sqlx::query_as(
            r#"
            SELECT
                c."Id" AS id,
                c."AccountId" AS account_id,
                $2::text AS login_name,
                c."Name" AS name,
                COALESCE(cc."Name", '') AS class_name,
                c."CharacterSlot" AS character_slot,
                c."CharacterStatus" AS character_status,
                c."State" AS hero_state,
                c."PlayerKillCount" AS pk_count,
                gm."Name" AS map_name,
                c."PositionX" AS position_x,
                c."PositionY" AS position_y,
                inv."Money" AS money,
                COALESCE(ROUND(lv."Value")::int4, 0) AS level,
                COALESCE(ROUND(ml."Value")::int4, 0) AS master_level,
                COALESCE(ROUND(rs."Value")::int4, 0) AS resets,
                gmem."GuildId" AS guild_id,
                g."Name" AS guild_name,
                gmem."Status"::int2 AS guild_status,
                c."CreateDate" AS create_date
            FROM data."Character" c
            LEFT JOIN config."CharacterClass" cc ON cc."Id" = c."CharacterClassId"
            LEFT JOIN config."GameMapDefinition" gm ON gm."Id" = c."CurrentMapId"
            LEFT JOIN data."ItemStorage" inv ON inv."Id" = c."InventoryId"
            LEFT JOIN data."StatAttribute" lv ON lv."CharacterId" = c."Id" AND lv."DefinitionId" = $3
            LEFT JOIN data."StatAttribute" ml ON ml."CharacterId" = c."Id" AND ml."DefinitionId" = $4
            LEFT JOIN data."StatAttribute" rs ON rs."CharacterId" = c."Id" AND rs."DefinitionId" = $5
            LEFT JOIN guild."GuildMember" gmem ON gmem."Id" = c."Id"
            LEFT JOIN guild."Guild" g ON g."Id" = gmem."GuildId"
            WHERE c."AccountId" = $1
            ORDER BY c."CharacterSlot" ASC, c."CreateDate" ASC
            "#,
        )
        .bind(account.id)
        .bind(&account.login_name)
        .bind(level_id)
        .bind(master_id)
        .bind(reset_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取角色列表失败：{e}"))?;

        Ok(Some((account, chars)))
    }

    pub async fn update_account(&self, login_name: &str, p: &UpdateAccountParams<'_>) -> Result<String, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let row: Option<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
            r#"SELECT "Id", "LoginName", "VaultId" FROM data."Account" WHERE lower("LoginName") = lower($1) FOR UPDATE"#,
        )
        .bind(login_name.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("查询账号失败：{e}"))?;

        let Some((acc_id, exact_login, vault_id)) = row else {
            return Err("未找到该游戏账号。".to_string());
        };

        let chat_ban_sql = match p.chat_ban_action {
            "clear" => Some(None::<DateTime<Utc>>),
            "1h" => Some(Some(Utc::now() + chrono::Duration::hours(1))),
            "24h" => Some(Some(Utc::now() + chrono::Duration::hours(24))),
            "7d" => Some(Some(Utc::now() + chrono::Duration::days(7))),
            "30d" => Some(Some(Utc::now() + chrono::Duration::days(30))),
            _ => None, // keep existing
        };

        sqlx::query(
            r#"
            UPDATE data."Account"
            SET "EMail" = $2,
                "LanguageIsoCode" = $3,
                "SecurityCode" = $4,
                "VaultPassword" = $5,
                "IsVaultExtended" = $6,
                "State" = $7
            WHERE "Id" = $1
            "#,
        )
        .bind(acc_id)
        .bind(p.email.trim())
        .bind(p.language_iso_code.trim())
        .bind(p.security_code.trim())
        .bind(p.vault_password.trim())
        .bind(p.is_vault_extended)
        .bind(p.state)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("更新账号属性失败：{e}"))?;

        if let Some(new_ban) = chat_ban_sql {
            sqlx::query(r#"UPDATE data."Account" SET "ChatBanUntil" = $2 WHERE "Id" = $1"#)
                .bind(acc_id)
                .bind(new_ban)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("更新禁言状态失败：{e}"))?;
        }

        if let (Some(vid), Some(money)) = (vault_id, p.vault_money) {
            sqlx::query(r#"UPDATE data."ItemStorage" SET "Money" = $2 WHERE "Id" = $1"#)
                .bind(vid)
                .bind(money.clamp(0, 2_000_000_000))
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("更新仓库金币失败：{e}"))?;
        }

        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(exact_login)
    }

    pub async fn batch_set_account_state(&self, ids: &[Uuid], state: i32) -> Result<u64, String> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut qb = QueryBuilder::<sqlx::Postgres>::new(r#"UPDATE data."Account" SET "State" = "#);
        qb.push_bind(state);
        qb.push(r#" WHERE "Id" = ANY("#);
        qb.push_bind(ids);
        qb.push(")");
        let res = qb
            .build()
            .execute(&self.pool)
            .await
            .map_err(|e| format!("批量更新账号状态失败：{e}"))?;
        Ok(res.rows_affected())
    }

    pub async fn delete_account(&self, login_name: &str) -> Result<(String, usize), String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let row: Option<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
            r#"SELECT "Id", "LoginName", "VaultId" FROM data."Account" WHERE lower("LoginName") = lower($1) FOR UPDATE"#,
        )
        .bind(login_name.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("查询账号失败：{e}"))?;

        let Some((acc_id, exact_login, vault_id)) = row else {
            return Err("未找到该游戏账号。".to_string());
        };

        let leader_guilds: Vec<(String, String)> = sqlx::query_as(
            r#"
            SELECT c."Name", g."Name"
            FROM data."Character" c
            JOIN guild."GuildMember" gm ON gm."Id" = c."Id"
            JOIN guild."Guild" g ON g."Id" = gm."GuildId"
            WHERE c."AccountId" = $1 AND gm."Status" = 2
            "#,
        )
        .bind(acc_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("检查战盟盟主身份失败：{e}"))?;

        if !leader_guilds.is_empty() {
            let desc = leader_guilds
                .iter()
                .map(|(cn, gn)| format!("{cn}（战盟：{gn}）"))
                .collect::<Vec<_>>()
                .join("、");
            return Err(format!("无法删除：该账号下有战盟盟主角色 {desc}，请先进入账号详情页解散对应战盟。"));
        }

        let char_invs: Vec<(Option<Uuid>,)> = sqlx::query_as(
            r#"SELECT "InventoryId" FROM data."Character" WHERE "AccountId" = $1"#,
        )
        .bind(acc_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("读取角色背包引用失败：{e}"))?;
        let char_count = char_invs.len();

        let mut storage_ids: Vec<Uuid> = char_invs.into_iter().filter_map(|(v,)| v).collect();
        if let Some(vid) = vault_id {
            storage_ids.push(vid);
        }

        sqlx::query(r#"DELETE FROM data."Account" WHERE "Id" = $1"#)
            .bind(acc_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("删除账号失败：{e}"))?;

        if !storage_ids.is_empty() {
            sqlx::query(r#"DELETE FROM data."ItemStorage" WHERE "Id" = ANY($1)"#)
                .bind(&storage_ids)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("清理仓库/背包数据失败：{e}"))?;
        }

        tx.commit().await.map_err(|e| e.to_string())?;
        Ok((exact_login, char_count))
    }

    pub async fn get_character_detail(&self, char_id: Uuid) -> Result<Option<(PgCharacterDetail, PgCharacterStats, Vec<PgMapOption>)>, String> {
        let ch: Option<PgCharacterDetail> = sqlx::query_as(
            r#"
            SELECT
                c."Id" AS id,
                c."AccountId" AS account_id,
                COALESCE(a."LoginName", '') AS login_name,
                c."Name" AS name,
                COALESCE(cc."Name", '') AS class_name,
                c."CharacterSlot" AS character_slot,
                c."CharacterStatus" AS character_status,
                c."State" AS hero_state,
                c."StateRemainingSeconds" AS state_remaining_seconds,
                c."PlayerKillCount" AS pk_count,
                c."LevelUpPoints" AS level_up_points,
                c."MasterLevelUpPoints" AS master_level_up_points,
                c."InventoryExtensions" AS inventory_extensions,
                c."Experience" AS experience,
                c."MasterExperience" AS master_experience,
                c."CurrentMapId" AS current_map_id,
                gm."Name" AS map_name,
                c."PositionX" AS position_x,
                c."PositionY" AS position_y,
                c."InventoryId" AS inventory_id,
                inv."Money" AS money,
                gmem."GuildId" AS guild_id,
                g."Name" AS guild_name,
                gmem."Status"::int2 AS guild_status,
                c."CreateDate" AS create_date
            FROM data."Character" c
            LEFT JOIN data."Account" a ON a."Id" = c."AccountId"
            LEFT JOIN config."CharacterClass" cc ON cc."Id" = c."CharacterClassId"
            LEFT JOIN config."GameMapDefinition" gm ON gm."Id" = c."CurrentMapId"
            LEFT JOIN data."ItemStorage" inv ON inv."Id" = c."InventoryId"
            LEFT JOIN guild."GuildMember" gmem ON gmem."Id" = c."Id"
            LEFT JOIN guild."Guild" g ON g."Id" = gmem."GuildId"
            WHERE c."Id" = $1
            LIMIT 1
            "#,
        )
        .bind(char_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("读取角色详情失败：{e}"))?;

        let Some(detail) = ch else {
            return Ok(None);
        };

        let stat_rows: Vec<(Option<Uuid>, f32)> = sqlx::query_as(
            r#"SELECT "DefinitionId", "Value" FROM data."StatAttribute" WHERE "CharacterId" = $1"#,
        )
        .bind(char_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取角色属性失败：{e}"))?;

        let map_vals: HashMap<String, i32> = stat_rows
            .into_iter()
            .filter_map(|(d, v)| d.map(|id| (id.to_string(), v.round() as i32)))
            .collect();

        let stats = PgCharacterStats {
            level: *map_vals.get(STAT_LEVEL).unwrap_or(&1),
            master_level: *map_vals.get(STAT_MASTER_LEVEL).unwrap_or(&0),
            resets: *map_vals.get(STAT_RESETS).unwrap_or(&0),
            strength: *map_vals.get(STAT_STRENGTH).unwrap_or(&0),
            agility: *map_vals.get(STAT_AGILITY).unwrap_or(&0),
            vitality: *map_vals.get(STAT_VITALITY).unwrap_or(&0),
            energy: *map_vals.get(STAT_ENERGY).unwrap_or(&0),
            leadership: *map_vals.get(STAT_LEADERSHIP).unwrap_or(&0),
        };

        let maps: Vec<PgMapOption> = sqlx::query_as(
            r#"SELECT "Id" AS id, "Number"::int4 AS number, "Name" AS name FROM config."GameMapDefinition" ORDER BY "Number" ASC"#,
        )
        .fetch_all(&self.pool)
        .await
        .unwrap_or_default();

        Ok(Some((detail, stats, maps)))
    }

    pub async fn update_character(&self, char_id: Uuid, p: &UpdateCharacterParams) -> Result<(String, String), String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let row: Option<(String, Option<Uuid>, String)> = sqlx::query_as(
            r#"
            SELECT c."Name", c."InventoryId", COALESCE(a."LoginName", '')
            FROM data."Character" c
            LEFT JOIN data."Account" a ON a."Id" = c."AccountId"
            WHERE c."Id" = $1
            FOR UPDATE OF c
            "#,
        )
        .bind(char_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("查询角色失败：{e}"))?;

        let Some((char_name, inv_id, login_name)) = row else {
            return Err("未找到该角色。".to_string());
        };

        let state_rem = if p.hero_state == 3 && p.pk_count == 0 { 0 } else { 0 };
        sqlx::query(
            r#"
            UPDATE data."Character"
            SET "CharacterStatus" = $2,
                "State" = $3,
                "PlayerKillCount" = $4,
                "StateRemainingSeconds" = CASE WHEN $3 = 3 AND $4 = 0 THEN 0 ELSE "StateRemainingSeconds" END,
                "LevelUpPoints" = $5,
                "MasterLevelUpPoints" = $6,
                "InventoryExtensions" = $7,
                "CurrentMapId" = COALESCE($8, "CurrentMapId"),
                "PositionX" = $9,
                "PositionY" = $10
            WHERE "Id" = $1
            "#,
        )
        .bind(char_id)
        .bind(p.character_status)
        .bind(p.hero_state)
        .bind(p.pk_count.max(0))
        .bind(p.level_up_points.max(0))
        .bind(p.master_level_up_points.max(0))
        .bind(p.inventory_extensions.clamp(0, 4))
        .bind(p.current_map_id)
        .bind(p.position_x.clamp(0, 255))
        .bind(p.position_y.clamp(0, 255))
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("更新角色资料失败：{e}"))?;
        let _ = state_rem;

        if let (Some(iid), Some(money)) = (inv_id, p.money) {
            sqlx::query(r#"UPDATE data."ItemStorage" SET "Money" = $2 WHERE "Id" = $1"#)
                .bind(iid)
                .bind(money.clamp(0, 2_000_000_000))
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("更新角色金币失败：{e}"))?;
        }

        let pairs = [
            (STAT_LEVEL, p.stats.level.clamp(1, 400) as f32),
            (STAT_MASTER_LEVEL, p.stats.master_level.clamp(0, 400) as f32),
            (STAT_RESETS, p.stats.resets.max(0) as f32),
            (STAT_STRENGTH, p.stats.strength.max(0) as f32),
            (STAT_AGILITY, p.stats.agility.max(0) as f32),
            (STAT_VITALITY, p.stats.vitality.max(0) as f32),
            (STAT_ENERGY, p.stats.energy.max(0) as f32),
            (STAT_LEADERSHIP, p.stats.leadership.max(0) as f32),
        ];

        for (def_str, val) in pairs {
            let def_id = Uuid::parse_str(def_str).expect("valid stat uuid");
            upsert_char_stat(&mut tx, char_id, def_id, val).await?;
        }

        tx.commit().await.map_err(|e| e.to_string())?;
        Ok((char_name, login_name))
    }

    pub async fn clear_character_pk(&self, char_id: Uuid) -> Result<(String, String), String> {
        let row: Option<(String, String)> = sqlx::query_as(
            r#"
            UPDATE data."Character" c
            SET "State" = 3, "PlayerKillCount" = 0, "StateRemainingSeconds" = 0
            FROM data."Account" a
            WHERE c."Id" = $1 AND a."Id" = c."AccountId"
            RETURNING c."Name", a."LoginName"
            "#,
        )
        .bind(char_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("洗红名失败：{e}"))?;
        row.ok_or_else(|| "未找到该角色。".to_string())
    }

    pub async fn move_character_to_lorencia(&self, char_id: Uuid) -> Result<(String, String), String> {
        let map_row: Option<(Uuid,)> = sqlx::query_as(
            r#"SELECT "Id" FROM config."GameMapDefinition" WHERE "Number" = 0 LIMIT 1"#,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("读取勇者大陆地图失败：{e}"))?;
        let Some((map_id,)) = map_row else {
            return Err("未找到编号 0 的勇者大陆地图。".to_string());
        };
        let row: Option<(String, String)> = sqlx::query_as(
            r#"
            UPDATE data."Character" c
            SET "CurrentMapId" = $2, "PositionX" = 125, "PositionY" = 125
            FROM data."Account" a
            WHERE c."Id" = $1 AND a."Id" = c."AccountId"
            RETURNING c."Name", a."LoginName"
            "#,
        )
        .bind(char_id)
        .bind(map_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("传送角色失败：{e}"))?;
        row.ok_or_else(|| "未找到该角色。".to_string())
    }

    pub async fn delete_character(&self, char_id: Uuid) -> Result<(String, String), String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let row: Option<(String, Option<Uuid>, String)> = sqlx::query_as(
            r#"
            SELECT c."Name", c."InventoryId", COALESCE(a."LoginName", '')
            FROM data."Character" c
            LEFT JOIN data."Account" a ON a."Id" = c."AccountId"
            WHERE c."Id" = $1
            FOR UPDATE OF c
            "#,
        )
        .bind(char_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("查询角色失败：{e}"))?;

        let Some((char_name, inv_id, login_name)) = row else {
            return Err("未找到该角色。".to_string());
        };

        let leader: Option<(String,)> = sqlx::query_as(
            r#"
            SELECT g."Name"
            FROM guild."GuildMember" gm
            JOIN guild."Guild" g ON g."Id" = gm."GuildId"
            WHERE gm."Id" = $1 AND gm."Status" = 2
            LIMIT 1
            "#,
        )
        .bind(char_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("检查战盟盟主身份失败：{e}"))?;

        if let Some((gname,)) = leader {
            return Err(format!("无法删除：角色 {char_name} 是战盟「{gname}」的盟主，请先解散该战盟或在游戏中移交盟主。"));
        }

        sqlx::query(r#"DELETE FROM data."Character" WHERE "Id" = $1"#)
            .bind(char_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("删除角色失败：{e}"))?;

        if let Some(iid) = inv_id {
            sqlx::query(r#"DELETE FROM data."ItemStorage" WHERE "Id" = $1"#)
                .bind(iid)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("清理角色背包失败：{e}"))?;
        }

        tx.commit().await.map_err(|e| e.to_string())?;
        Ok((char_name, login_name))
    }

    pub async fn disband_guild(&self, guild_id: Uuid, confirm_name: &str) -> Result<String, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let row: Option<(String,)> = sqlx::query_as(
            r#"SELECT "Name" FROM guild."Guild" WHERE "Id" = $1 FOR UPDATE"#,
        )
        .bind(guild_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("查询战盟失败：{e}"))?;

        let Some((name,)) = row else {
            return Err("未找到该战盟。".to_string());
        };

        if confirm_name.trim() != name.trim() {
            return Err("确认名称与战盟名称不一致，已取消解散。".to_string());
        }

        sqlx::query(r#"DELETE FROM guild."Guild" WHERE "Id" = $1"#)
            .bind(guild_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("解散战盟失败：{e}"))?;

        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(name)
    }

    pub async fn get_character_owner(&self, char_id: Uuid) -> Result<Option<(String, String)>, String> {
        sqlx::query_as(
            r#"
            SELECT c."Name", COALESCE(a."LoginName", '')
            FROM data."Character" c
            LEFT JOIN data."Account" a ON a."Id" = c."AccountId"
            WHERE c."Id" = $1
            LIMIT 1
            "#,
        )
        .bind(char_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("查询角色所属账号失败：{e}"))
    }
}

fn push_account_filters(qb: &mut QueryBuilder<'_, sqlx::Postgres>, kw: &str, state_filter: &str) {
    if !kw.is_empty() {
        let pattern = format!("%{kw}%");
        qb.push(r#" AND (a."LoginName" ILIKE "#);
        qb.push_bind(pattern.clone());
        qb.push(r#" OR a."EMail" ILIKE "#);
        qb.push_bind(pattern.clone());
        qb.push(r#" OR EXISTS (SELECT 1 FROM data."Character" fc WHERE fc."AccountId" = a."Id" AND fc."Name" ILIKE "#);
        qb.push_bind(pattern);
        qb.push("))");
    }
    match state_filter {
        "normal" => { qb.push(r#" AND a."State" = 0"#); }
        "banned" => { qb.push(r#" AND a."State" IN (4, 5)"#); }
        "gm" => { qb.push(r#" AND a."State" IN (2, 3)"#); }
        "spectator" => { qb.push(r#" AND a."State" = 1"#); }
        _ => {}
    }
}

async fn upsert_char_stat(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    char_id: Uuid,
    def_id: Uuid,
    val: f32,
) -> Result<(), String> {
    let existing: Option<(Uuid,)> = sqlx::query_as(
        r#"SELECT "Id" FROM data."StatAttribute" WHERE "CharacterId" = $1 AND "DefinitionId" = $2 LIMIT 1"#,
    )
    .bind(char_id)
    .bind(def_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| format!("查询属性失败：{e}"))?;

    if let Some((stat_id,)) = existing {
        sqlx::query(r#"UPDATE data."StatAttribute" SET "Value" = $2 WHERE "Id" = $1"#)
            .bind(stat_id)
            .bind(val)
            .execute(&mut **tx)
            .await
            .map_err(|e| format!("更新属性失败：{e}"))?;
    } else if val != 0.0 {
        sqlx::query(
            r#"
            INSERT INTO data."StatAttribute" ("Id", "CharacterId", "DefinitionId", "Value")
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(char_id)
        .bind(def_id)
        .bind(val)
        .execute(&mut **tx)
        .await
        .map_err(|e| format!("写入属性失败：{e}"))?;
    }
    Ok(())
}
