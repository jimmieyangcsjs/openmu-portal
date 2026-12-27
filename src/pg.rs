use chrono::{DateTime, Utc};
use sqlx::postgres::PgPoolOptions;
use sqlx::{FromRow, PgPool, QueryBuilder};
use std::collections::HashMap;
use std::time::Duration;
use uuid::Uuid;

use crate::catalog::{
    parse_reset_plugin_config, CatalogAncientSetItem, CatalogItemDef, CatalogItemOption,
    CatalogMapDef, OpenMuCatalog, OPT_TYPE_ANCIENT_BONUS, OPT_TYPE_GUARDIAN, OPT_TYPE_LUCK,
    OPT_TYPE_OPTION, RESET_FEATURE_PLUGIN_ID,
};
use crate::db::NewCharacterSnapshot;
use crate::grid::{allocate_slots, GridSpec, ItemFootprint, OccupiedItem};
use crate::stats::{
    CurrentStats, EquippedItemReq, StatConstValue, StatRelationship,
};

// OpenMU Stats.cs 固定 AttributeDefinition GUID
pub const STAT_STRENGTH: &str = "123282fe-fead-448e-ad2c-baece939b4b1";
pub const STAT_AGILITY: &str = "1ae9c014-e3cd-4703-bd05-1b65f5f94ceb";
pub const STAT_VITALITY: &str = "6ca5c3a6-b109-45a5-87a7-fdcb107b4982";
pub const STAT_ENERGY: &str = "01b0ef28-f7a0-46b5-97ba-2b624a54cd75";
pub const STAT_LEADERSHIP: &str = "6af2c9df-3ae4-4721-8462-9a8ec7f56fe4";
pub const STAT_LEVEL: &str = "560931ad-0901-4342-b7f4-fd2e2fcc0563";
pub const STAT_MASTER_LEVEL: &str = "70cd8c10-391a-4c51-9aa4-a854600e3a9f";
pub const STAT_RESETS: &str = "89a891a7-f9f9-4ab5-af36-12056e53a5f7";
const STAT_POINTS_PER_LEVEL: &str = "48074bc6-ddc9-4264-8f1e-004d46d5b6ec";
const STAT_TOTAL_STR: &str = "f59709a3-44b0-4147-aaeb-e90cec251641";
const STAT_TOTAL_AGI: &str = "364f1207-00f8-485b-9f2c-74e04cb78c73";
const STAT_TOTAL_VIT: &str = "6a0076e4-69dc-42e7-a92b-c8711392ef82";
const STAT_TOTAL_ENE: &str = "12956b45-007c-453a-ae1f-36475b8cebbf";
const STAT_TOTAL_CMD: &str = "35e04272-63f3-4ebb-8fb5-ef2128ddb9f6";
const STAT_MAX_HP: &str = "a6c39a5c-295f-415e-a314-5e9f9a748d27";
const STAT_MAX_MP: &str = "17cb8826-0677-4c93-a0c9-c0e3d2da7d73";
const STAT_MAX_SD: &str = "bc745471-6ec0-487c-85a6-c862a842556b";
const STAT_MAX_AG: &str = "46669454-1992-454b-8092-9234795d87d4";
const STAT_MIN_PHYS: &str = "a054341e-5360-488e-a4a5-d58c1f241939";
const STAT_MAX_PHYS: &str = "d928179c-594a-404c-96f9-4b238050b164";
const STAT_MIN_WIZ: &str = "46750230-3103-4962-9b81-22580b51695e";
const STAT_MAX_WIZ: &str = "3589b37d-2209-49a4-a359-5862c7260679";
const STAT_DEFENSE_BASE: &str = "0e53d875-b280-482b-8242-835398924614";
const STAT_ATTACK_SPEED: &str = "39405875-3360-4895-8c04-d9f59326c858";
const STAT_MAGIC_SPEED: &str = "d2d63c46-5c6c-4a34-9c4c-839c7023c6c3";
const STAT_ATK_RATE_PVM: &str = "1d4b9d1a-4169-424d-9682-6c7545a85845";
const STAT_DEF_RATE_PVM: &str = "49245e31-3b16-4755-828b-646311738678";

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

#[derive(Debug, Clone)]
pub enum DeliveryTarget {
    Vault,
    Character { id: Uuid, name: String },
}

#[derive(Debug, Clone)]
pub struct PgNewItemSpec {
    pub definition_id: Uuid,
    pub label_zh: String,
    pub level: u8,
    pub durability: Option<f64>,
    pub has_skill: bool,
    pub has_luck: bool,
    pub option_level: u8,
    pub excellent_option_ids: Vec<Uuid>,
    pub ancient_set_item_id: Option<Uuid>,
    pub ancient_bonus_level: u8,
    pub socket_count: u8,
    pub harmony_option_id: Option<Uuid>,
    pub harmony_level: u8,
    pub has_guardian_option: bool,
    pub expires_hours: Option<i64>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PgDeliveryReceipt {
    pub target_label: String,
    pub inserted_items: usize,
    pub added_zen: i32,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct PgPlayerCharSummary {
    pub id: Uuid,
    pub name: String,
    pub class_name: String,
    pub level: i32,
    pub master_level: i32,
    pub resets: i32,
    pub money: i32,
    pub map_name: Option<String>,
    pub position_x: i16,
    pub position_y: i16,
    pub hero_state: i32,
    pub pk_count: i32,
    pub level_up_points: i32,
    pub inventory_extensions: i32,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PgPlayerCharWorkbench {
    pub id: Uuid,
    pub account_id: Uuid,
    pub login_name: String,
    pub name: String,
    pub class_name: String,
    pub hero_state: i32,
    pub pk_count: i32,
    pub experience: i64,
    pub master_experience: i64,
    pub inventory_money: i32,
    pub vault_id: Option<Uuid>,
    pub vault_money: i32,
    pub map_name: Option<String>,
    pub position_x: i16,
    pub position_y: i16,
    pub guild_name: Option<String>,
    pub stats: CurrentStats,
    pub quest_bonus_points: i32,
    pub equipped_reqs: Vec<EquippedItemReq>,
    pub goblin_points: i32,
    pub w_coin_c: i32,
    pub w_coin_p: i32,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PgAssetItemRow {
    pub storage_label: String,
    pub group: i16,
    pub number: i16,
    pub raw_name: String,
    pub level: i16,
    pub durability: f64,
    pub slot: i16,
}

#[derive(Debug, Clone, Default)]
pub struct PgAccountAssets {
    pub vault_initialized: bool,
    pub is_vault_extended: bool,
    pub vault_money: i64,
    pub total_char_money: i64,
    pub goblin_points: i32,
    pub w_coin_c: i32,
    pub w_coin_p: i32,
    pub jewel_counts: Vec<(String, i64)>,
    pub recent_items: Vec<PgAssetItemRow>,
}

#[derive(Debug, Clone, FromRow)]
pub struct PgMiniGamePeriodRow {
    pub mini_game_type: i32,
    pub game_count: i64,
    pub total_score: i64,
    pub best_score: i32,
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
pub struct PgOnlineCharInfo {
    pub id: Uuid,
    pub login_name: String,
    pub name: String,
    pub class_name: String,
    pub level: i32,
    pub master_level: i32,
    pub resets: i32,
    pub map_number: Option<i32>,
    pub map_name: Option<String>,
    pub position_x: i16,
    pub position_y: i16,
    pub hero_state: i32,
    pub character_status: i32,
    pub guild_name: Option<String>,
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

        let state_rem = 0;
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

    pub async fn list_all_maps(&self) -> Result<Vec<PgMapOption>, String> {
        sqlx::query_as(
            r#"SELECT "Id" AS id, "Number"::int4 AS number, "Name" AS name FROM config."GameMapDefinition" ORDER BY "Number" ASC"#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取地图列表失败：{e}"))
    }

    /// 从 OpenMU PostgreSQL `config.*` 动态加载完整道具/选项/套装/职业/地图/转生配置目录
    pub async fn load_catalog_raw(&self) -> Result<OpenMuCatalog, String> {
        let mut cat = OpenMuCatalog {
            synced_at: Some(Utc::now().to_rfc3339()),
            ..Default::default()
        };

        // 1. 物品定义
        #[derive(FromRow)]
        struct RawItem {
            id: Uuid,
            group: i16,
            number: i16,
            name: String,
            width: i16,
            height: i16,
            durability: i16,
            max_item_level: i16,
            max_sockets: i32,
            skill_id: Option<Uuid>,
            is_active: bool,
            is_bound_to_character: bool,
            is_storable: bool,
            drop_level: i16,
        }
        let raw_items: Vec<RawItem> = sqlx::query_as(
            r#"
            SELECT
                "Id" AS id,
                "Group"::int2 AS group,
                "Number"::int2 AS number,
                COALESCE("Name", '') AS name,
                "Width"::int2 AS width,
                "Height"::int2 AS height,
                "Durability"::int2 AS durability,
                "MaximumItemLevel"::int2 AS max_item_level,
                "MaximumSockets"::int4 AS max_sockets,
                "SkillId" AS skill_id,
                "IsActive" AS is_active,
                "IsBoundToCharacter" AS is_bound_to_character,
                "IsStorable" AS is_storable,
                "DropLevel"::int2 AS drop_level
            FROM config."ItemDefinition"
            ORDER BY "Group" ASC, "Number" ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取 OpenMU 物品目录失败：{e}"))?;

        // 2. 物品与选项定义关联
        let item_opt_links: Vec<(Uuid, Uuid)> = sqlx::query_as(
            r#"SELECT "ItemDefinitionId", "ItemOptionDefinitionId" FROM config."ItemDefinitionItemOptionDefinition""#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取物品选项关联失败：{e}"))?;
        let mut opt_defs_by_item: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
        for (item_id, opt_def_id) in item_opt_links {
            opt_defs_by_item.entry(item_id).or_default().push(opt_def_id);
        }

        // 3. 选项详情
        #[derive(FromRow)]
        struct RawOpt {
            id: Uuid,
            option_def_id: Option<Uuid>,
            option_type_id: Option<Uuid>,
            option_type_name: String,
            number: i32,
            target_attr: String,
            val: f32,
            agg_type: i32,
        }
        let raw_opts: Vec<RawOpt> = sqlx::query_as(
            r#"
            SELECT
                o."Id" AS id,
                o."ItemOptionDefinitionId" AS option_def_id,
                o."OptionTypeId" AS option_type_id,
                COALESCE(ot."Name", '') AS option_type_name,
                o."Number"::int4 AS number,
                COALESCE(ad."Designation", '') AS target_attr,
                COALESCE(pv."Value", 0.0)::float4 AS val,
                COALESCE(pv."AggregateType", 0)::int4 AS agg_type
            FROM config."IncreasableItemOption" o
            LEFT JOIN config."ItemOptionType" ot ON ot."Id" = o."OptionTypeId"
            LEFT JOIN config."PowerUpDefinition" pu ON pu."Id" = o."PowerUpDefinitionId"
            LEFT JOIN config."AttributeDefinition" ad ON ad."Id" = pu."TargetAttributeId"
            LEFT JOIN config."PowerUpDefinitionValue" pv ON pv."Id" = pu."BoostId"
            ORDER BY o."Number" ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取 OpenMU 道具词条目录失败：{e}"))?;

        for ro in raw_opts {
            let (Some(def_id), Some(type_id)) = (ro.option_def_id, ro.option_type_id) else {
                continue;
            };
            let agg = match ro.agg_type {
                2 => "Multiplicate".to_string(),
                1 => "AddFinal".to_string(),
                _ => "AddRaw".to_string(),
            };
            let opt = CatalogItemOption {
                id: ro.id,
                option_def_id: def_id,
                option_type_id: type_id,
                option_type_name: ro.option_type_name,
                number: ro.number,
                target_attribute: ro.target_attr,
                value: ro.val,
                aggregate: agg,
            };
            cat.options_by_id.insert(opt.id, opt.clone());
            cat.options_by_def.entry(def_id).or_default().push(opt);
        }

        // 4. 远古套装
        #[derive(FromRow)]
        struct RawSetItem {
            item_of_set_id: Uuid,
            item_def_id: Option<Uuid>,
            set_group_id: Option<Uuid>,
            set_name: String,
            discriminator: i32,
            bonus_option_id: Option<Uuid>,
        }
        let raw_sets: Vec<RawSetItem> = sqlx::query_as(
            r#"
            SELECT
                ios."Id" AS item_of_set_id,
                ios."ItemDefinitionId" AS item_def_id,
                ios."ItemSetGroupId" AS set_group_id,
                COALESCE(sg."Name", '') AS set_name,
                ios."AncientSetDiscriminator"::int4 AS discriminator,
                ios."BonusOptionId" AS bonus_option_id
            FROM config."ItemOfItemSet" ios
            JOIN config."ItemSetGroup" sg ON sg."Id" = ios."ItemSetGroupId"
            WHERE ios."AncientSetDiscriminator" > 0
            ORDER BY sg."Name" ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取 OpenMU 远古套装目录失败：{e}"))?;
        let mut sets_by_item: HashMap<Uuid, Vec<CatalogAncientSetItem>> = HashMap::new();
        for rs in raw_sets {
            if let (Some(item_id), Some(sg_id)) = (rs.item_def_id, rs.set_group_id) {
                sets_by_item.entry(item_id).or_default().push(CatalogAncientSetItem {
                    item_of_set_id: rs.item_of_set_id,
                    set_group_id: sg_id,
                    set_name: rs.set_name,
                    discriminator: rs.discriminator,
                    bonus_option_id: rs.bonus_option_id,
                });
            }
        }

        // 5. 装备基础属性需求
        let raw_reqs: Vec<(Option<Uuid>, Option<Uuid>, i32)> = sqlx::query_as(
            r#"SELECT "ItemDefinitionId", "AttributeId", "MinimumValue"::int4 FROM config."AttributeRequirement" WHERE "ItemDefinitionId" IS NOT NULL"#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取装备属性需求失败：{e}"))?;
        let mut req_map: HashMap<Uuid, (i32, i32, i32, i32, i32, i32)> = HashMap::new();
        for (item_id_opt, attr_id_opt, min_val) in raw_reqs {
            let (Some(item_id), Some(attr_id)) = (item_id_opt, attr_id_opt) else {
                continue;
            };
            let entry = req_map.entry(item_id).or_insert((0, 0, 0, 0, 0, 0));
            let s = attr_id.to_string();
            match s.as_str() {
                STAT_LEVEL => entry.0 = min_val,
                STAT_STRENGTH | STAT_TOTAL_STR => entry.1 = min_val,
                STAT_AGILITY | STAT_TOTAL_AGI => entry.2 = min_val,
                STAT_VITALITY | STAT_TOTAL_VIT => entry.3 = min_val,
                STAT_ENERGY | STAT_TOTAL_ENE => entry.4 = min_val,
                STAT_LEADERSHIP | STAT_TOTAL_CMD => entry.5 = min_val,
                _ => {}
            }
        }

        for ri in raw_items {
            let reqs = req_map.get(&ri.id).copied().unwrap_or((0, 0, 0, 0, 0, 0));
            cat.items.push(CatalogItemDef {
                id: ri.id,
                group: ri.group,
                number: ri.number,
                raw_name: ri.name,
                width: ri.width.clamp(1, 8) as u8,
                height: ri.height.clamp(1, 8) as u8,
                durability: ri.durability.clamp(0, 255) as u8,
                max_item_level: ri.max_item_level.clamp(0, 15) as u8,
                max_sockets: ri.max_sockets.clamp(0, 5) as u8,
                has_skill: ri.skill_id.is_some(),
                is_active: ri.is_active,
                is_bound_to_character: ri.is_bound_to_character,
                is_storable: ri.is_storable,
                drop_level: ri.drop_level.clamp(0, 255) as u8,
                option_def_ids: opt_defs_by_item.remove(&ri.id).unwrap_or_default(),
                ancient_sets: sets_by_item.remove(&ri.id).unwrap_or_default(),
                req_level: reqs.0,
                req_strength: reqs.1,
                req_agility: reqs.2,
                req_vitality: reqs.3,
                req_energy: reqs.4,
                req_leadership: reqs.5,
            });
        }

        // 6. 职业基础属性与属性关系公式
        let raw_classes: Vec<(Uuid, i16, String, bool)> = sqlx::query_as(
            r#"SELECT "Id", "Number"::int2, COALESCE("Name", ''), "IsMasterClass" FROM config."CharacterClass""#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取职业目录失败：{e}"))?;
        let raw_stat_defs: Vec<(Option<Uuid>, Option<Uuid>, f32, bool)> = sqlx::query_as(
            r#"SELECT "CharacterClassId", "AttributeId", "BaseValue"::float4, "IncreasableByPlayer" FROM config."StatAttributeDefinition""#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取职业基础属性失败：{e}"))?;
        type RawRelRow = (Option<Uuid>, Option<Uuid>, Option<Uuid>, f32, i32);
        let raw_rels: Vec<RawRelRow> = sqlx::query_as(
            r#"SELECT "CharacterClassId", "InputAttributeId", "TargetAttributeId", "InputOperand"::float4, "InputOperator"::int4 FROM config."AttributeRelationship" WHERE "CharacterClassId" IS NOT NULL"#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取职业属性关系公式失败：{e}"))?;
        let raw_consts: Vec<(Option<Uuid>, Option<Uuid>, f32)> = sqlx::query_as(
            r#"SELECT "CharacterClassId", "DefinitionId", "Value"::float4 FROM config."ConstValueAttribute" WHERE "CharacterClassId" IS NOT NULL"#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取职业基础常量失败：{e}"))?;

        for (cid, cnum, cname, is_master) in raw_classes {
            let mut meta = crate::catalog::default_class_meta(&cname);
            meta.class_number = cnum.clamp(0, 255) as u8;
            meta.is_master_class = is_master;
            for (scid, aid, bval, inc) in &raw_stat_defs {
                if *scid != Some(cid) {
                    continue;
                }
                if let Some(a) = aid {
                    match a.to_string().as_str() {
                        STAT_STRENGTH => meta.base_strength = bval.round() as i32,
                        STAT_AGILITY => meta.base_agility = bval.round() as i32,
                        STAT_VITALITY => meta.base_vitality = bval.round() as i32,
                        STAT_ENERGY => meta.base_energy = bval.round() as i32,
                        STAT_LEADERSHIP => {
                            meta.base_leadership = bval.round() as i32;
                            meta.leadership_increasable = *inc;
                        }
                        STAT_POINTS_PER_LEVEL => meta.points_per_level = bval.round() as i32,
                        _ => {}
                    }
                }
            }
            for (rcid, in_id, tgt_id, op_val, op_code) in &raw_rels {
                if *rcid != Some(cid) {
                    continue;
                }
                let (Some(ik), Some(tk)) = (
                    in_id.and_then(|u| map_stat_guid_key(&u.to_string())),
                    tgt_id.and_then(|u| map_stat_guid_key(&u.to_string())),
                ) else {
                    continue;
                };
                meta.relationships.push(StatRelationship {
                    input_key: ik.to_string(),
                    target_key: tk.to_string(),
                    operand: *op_val as f64,
                    operator: match op_code {
                        1 => "Add".to_string(),
                        _ => "Multiply".to_string(),
                    },
                });
            }
            for (ccid, def_id, val) in &raw_consts {
                if *ccid != Some(cid) {
                    continue;
                }
                if let Some(k) = def_id.and_then(|u| map_stat_guid_key(&u.to_string())) {
                    if k == "points_per_level" && *val > 0.0 {
                        meta.points_per_level = val.round() as i32;
                    } else {
                        meta.base_consts.push(StatConstValue {
                            key: k.to_string(),
                            value: *val as f64,
                        });
                    }
                }
            }
            cat.classes_by_id.insert(cid, meta.clone());
            cat.classes_by_name.insert(cname, meta);
        }

        // 7. 地图
        let maps = self.list_all_maps().await?;
        cat.maps = maps
            .into_iter()
            .map(|m| CatalogMapDef {
                id: m.id,
                number: m.number,
                raw_name: m.name,
            })
            .collect();

        // 8. 转生插件配置 (ResetFeaturePlugIn)
        if let Ok(reset_guid) = Uuid::parse_str(RESET_FEATURE_PLUGIN_ID) {
            let row: Option<(bool, Option<String>)> = sqlx::query_as(
                r#"SELECT "IsActive", "CustomConfiguration" FROM config."PlugInConfiguration" WHERE "TypeId" = $1 LIMIT 1"#,
            )
            .bind(reset_guid)
            .fetch_optional(&self.pool)
            .await
            .unwrap_or(None);
            if let Some((active, raw_cfg)) = row {
                cat.reset_config = Some(parse_reset_plugin_config(
                    active,
                    raw_cfg.as_deref().unwrap_or("{}"),
                ));
            }
        }

        cat.rebuild_indexes();
        Ok(cat)
    }

    /// 列出指定账号名下的角色列表（供兑换确认页、GM 直发与个人中心实时展示）
    pub async fn list_account_characters_for_player(
        &self,
        login_name: &str,
    ) -> Result<Vec<PgPlayerCharSummary>, String> {
        let lv_id = Uuid::parse_str(STAT_LEVEL).expect("valid");
        let ml_id = Uuid::parse_str(STAT_MASTER_LEVEL).expect("valid");
        let rs_id = Uuid::parse_str(STAT_RESETS).expect("valid");
        sqlx::query_as(
            r#"
            SELECT
                c."Id" AS id,
                c."Name" AS name,
                COALESCE(cc."Name", '') AS class_name,
                COALESCE(ROUND(lv."Value")::int4, 1) AS level,
                COALESCE(ROUND(ml."Value")::int4, 0) AS master_level,
                COALESCE(ROUND(rs."Value")::int4, 0) AS resets,
                COALESCE(inv."Money", 0)::int4 AS money,
                gm."Name" AS map_name,
                c."PositionX" AS position_x,
                c."PositionY" AS position_y,
                c."State" AS hero_state,
                c."PlayerKillCount" AS pk_count,
                c."LevelUpPoints" AS level_up_points,
                c."InventoryExtensions" AS inventory_extensions
            FROM data."Character" c
            JOIN data."Account" a ON a."Id" = c."AccountId"
            LEFT JOIN config."CharacterClass" cc ON cc."Id" = c."CharacterClassId"
            LEFT JOIN config."GameMapDefinition" gm ON gm."Id" = c."CurrentMapId"
            LEFT JOIN data."ItemStorage" inv ON inv."Id" = c."InventoryId"
            LEFT JOIN data."StatAttribute" lv ON lv."CharacterId" = c."Id" AND lv."DefinitionId" = $2
            LEFT JOIN data."StatAttribute" ml ON ml."CharacterId" = c."Id" AND ml."DefinitionId" = $3
            LEFT JOIN data."StatAttribute" rs ON rs."CharacterId" = c."Id" AND rs."DefinitionId" = $4
            WHERE lower(a."LoginName") = lower($1)
            ORDER BY c."CharacterSlot" ASC, c."CreateDate" ASC
            "#,
        )
        .bind(login_name.trim())
        .bind(lv_id)
        .bind(ml_id)
        .bind(rs_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取账号角色列表失败：{e}"))
    }

    /// 读取玩家本人角色的完整工作台详情（含果实点、穿戴装备需求、任务奖励点数与仓库信息）
    pub async fn get_player_character_detail(
        &self,
        login_name: &str,
        char_name: &str,
        catalog: &OpenMuCatalog,
        overrides: &HashMap<(String, String), String>,
    ) -> Result<Option<PgPlayerCharWorkbench>, String> {
        #[derive(FromRow)]
        struct Row {
            id: Uuid,
            account_id: Uuid,
            login_name: String,
            name: String,
            class_name: String,
            hero_state: i32,
            pk_count: i32,
            level_up_points: i32,
            used_fruit_points: i32,
            used_neg_fruit_points: i32,
            experience: i64,
            master_experience: i64,
            inventory_id: Option<Uuid>,
            inventory_money: i32,
            vault_id: Option<Uuid>,
            vault_money: i32,
            map_name: Option<String>,
            position_x: i16,
            position_y: i16,
            guild_name: Option<String>,
            goblin_points: i32,
            w_coin_c: i32,
            w_coin_p: i32,
        }
        let ch: Option<Row> = sqlx::query_as(
            r#"
            SELECT
                c."Id" AS id,
                a."Id" AS account_id,
                a."LoginName" AS login_name,
                c."Name" AS name,
                COALESCE(cc."Name", '') AS class_name,
                c."State" AS hero_state,
                c."PlayerKillCount" AS pk_count,
                c."LevelUpPoints" AS level_up_points,
                c."UsedFruitPoints" AS used_fruit_points,
                c."UsedNegFruitPoints" AS used_neg_fruit_points,
                c."Experience" AS experience,
                c."MasterExperience" AS master_experience,
                c."InventoryId" AS inventory_id,
                COALESCE(inv."Money", 0)::int4 AS inventory_money,
                a."VaultId" AS vault_id,
                COALESCE(v."Money", 0)::int4 AS vault_money,
                gm."Name" AS map_name,
                c."PositionX" AS position_x,
                c."PositionY" AS position_y,
                g."Name" AS guild_name,
                a."GoblinPoints" AS goblin_points,
                a."WCoinC" AS w_coin_c,
                a."WCoinP" AS w_coin_p
            FROM data."Character" c
            JOIN data."Account" a ON a."Id" = c."AccountId"
            LEFT JOIN config."CharacterClass" cc ON cc."Id" = c."CharacterClassId"
            LEFT JOIN config."GameMapDefinition" gm ON gm."Id" = c."CurrentMapId"
            LEFT JOIN data."ItemStorage" inv ON inv."Id" = c."InventoryId"
            LEFT JOIN data."ItemStorage" v ON v."Id" = a."VaultId"
            LEFT JOIN guild."GuildMember" gm2 ON gm2."Id" = c."Id"
            LEFT JOIN guild."Guild" g ON g."Id" = gm2."GuildId"
            WHERE lower(a."LoginName") = lower($1) AND c."Name" = $2
            LIMIT 1
            "#,
        )
        .bind(login_name.trim())
        .bind(char_name.trim())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("读取角色工作台数据失败：{e}"))?;

        let Some(r) = ch else {
            return Ok(None);
        };

        let stat_rows: Vec<(Option<Uuid>, f32)> = sqlx::query_as(
            r#"SELECT "DefinitionId", "Value"::float4 FROM data."StatAttribute" WHERE "CharacterId" = $1"#,
        )
        .bind(r.id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取角色属性失败：{e}"))?;

        let mut map_vals: HashMap<String, i32> = HashMap::new();
        for (def_opt, val) in stat_rows {
            if let Some(d) = def_opt {
                map_vals.insert(d.to_string(), val.round() as i32);
            }
        }

        let stats = CurrentStats {
            level: *map_vals.get(STAT_LEVEL).unwrap_or(&1),
            master_level: *map_vals.get(STAT_MASTER_LEVEL).unwrap_or(&0),
            resets: *map_vals.get(STAT_RESETS).unwrap_or(&0),
            level_up_points: r.level_up_points,
            strength: *map_vals.get(STAT_STRENGTH).unwrap_or(&0),
            agility: *map_vals.get(STAT_AGILITY).unwrap_or(&0),
            vitality: *map_vals.get(STAT_VITALITY).unwrap_or(&0),
            energy: *map_vals.get(STAT_ENERGY).unwrap_or(&0),
            leadership: *map_vals.get(STAT_LEADERSHIP).unwrap_or(&0),
            used_fruit_points: r.used_fruit_points,
            used_neg_fruit_points: r.used_neg_fruit_points,
        };

        // 推算已完成转职/魔轮任务赠送点（仅用于展示明细参考，实际洗点以守恒为准）
        let completed_quest_pts: i32 = sqlx::query_scalar(
            r#"
            SELECT COALESCE(SUM(qr."Value"), 0)::int4
            FROM data."CharacterQuestState" cqs
            JOIN config."QuestDefinition" qd ON qd."Id" = cqs."LastFinishedQuestId"
            JOIN config."QuestReward" qr ON qr."QuestDefinitionId" = qd."Id"
            WHERE cqs."CharacterId" = $1 AND qr."RewardType" = 2
            "#,
        )
        .bind(r.id)
        .fetch_one(&self.pool)
        .await
        .unwrap_or(0);
        // 额外估算 220 魔轮（PointsPerLevelUp +1）在 220..level 间的补差
        let ppl_bonus = *map_vals.get(STAT_POINTS_PER_LEVEL).unwrap_or(&0);
        let marlon_est = if ppl_bonus > 0 && stats.level > 220 {
            (stats.level - 220) * ppl_bonus
        } else {
            0
        };

        // 读取穿戴装备 (slots 0..=11) 及其属性需求（含强化等级缩放近似）
        let mut equipped_reqs = Vec::new();
        if let Some(inv_id) = r.inventory_id {
            let eq_rows: Vec<(i16, Option<Uuid>, i16)> = sqlx::query_as(
                r#"SELECT "ItemSlot"::int2, "DefinitionId", "Level"::int2 FROM data."Item" WHERE "ItemStorageId" = $1 AND "ItemSlot" <= 11 ORDER BY "ItemSlot" ASC"#,
            )
            .bind(inv_id)
            .fetch_all(&self.pool)
            .await
            .unwrap_or_default();
            for (slot, def_opt, item_lv) in eq_rows {
                if let Some(def_id) = def_opt {
                    if let Some(def) = catalog.get_item(def_id) {
                        let zh_base = crate::i18n::item_name_zh(
                            Some(def.group),
                            Some(def.number),
                            &def.raw_name,
                            overrides,
                        );
                        let label = if item_lv > 0 {
                            format!("{zh_base} +{item_lv}")
                        } else {
                            zh_base
                        };
                        // 强化等级每 +1 略微提升力/敏/智/统需求（以基础需求为下界，避免漏报）
                        let scale = 1.0 + (item_lv.max(0) as f64) * 0.03;
                        equipped_reqs.push(EquippedItemReq {
                            slot: slot as i32,
                            item_name_zh: label,
                            req_level: def.req_level,
                            req_strength: ((def.req_strength as f64) * scale).round() as i32,
                            req_agility: ((def.req_agility as f64) * scale).round() as i32,
                            req_vitality: ((def.req_vitality as f64) * scale).round() as i32,
                            req_energy: ((def.req_energy as f64) * scale).round() as i32,
                            req_leadership: ((def.req_leadership as f64) * scale).round() as i32,
                        });
                    }
                }
            }
        }

        Ok(Some(PgPlayerCharWorkbench {
            id: r.id,
            account_id: r.account_id,
            login_name: r.login_name,
            name: r.name,
            class_name: r.class_name,
            hero_state: r.hero_state,
            pk_count: r.pk_count,
            experience: r.experience,
            master_experience: r.master_experience,
            inventory_money: r.inventory_money,
            vault_id: r.vault_id,
            vault_money: r.vault_money,
            map_name: r.map_name,
            position_x: r.position_x,
            position_y: r.position_y,
            guild_name: r.guild_name,
            stats,
            quest_bonus_points: completed_quest_pts + marlon_est,
            equipped_reqs,
            goblin_points: r.goblin_points,
            w_coin_c: r.w_coin_c,
            w_coin_p: r.w_coin_p,
        }))
    }

    /// A4：读取账号公共仓库与名下全部角色背包的金币、常见宝石统计与物品清单
    pub async fn get_account_asset_overview(
        &self,
        login_name: &str,
        overrides: &HashMap<(String, String), String>,
    ) -> Result<Option<PgAccountAssets>, String> {
        #[derive(FromRow)]
        struct AccAssetRow {
            id: Uuid,
            vault_id: Option<Uuid>,
            is_vault_extended: bool,
            vault_money: Option<i32>,
            goblin_points: i32,
            w_coin_c: i32,
            w_coin_p: i32,
        }
        let acc: Option<AccAssetRow> = sqlx::query_as(
            r#"
            SELECT
                a."Id" AS id,
                a."VaultId" AS vault_id,
                a."IsVaultExtended" AS is_vault_extended,
                v."Money" AS vault_money,
                a."GoblinPoints" AS goblin_points,
                a."WCoinC" AS w_coin_c,
                a."WCoinP" AS w_coin_p
            FROM data."Account" a
            LEFT JOIN data."ItemStorage" v ON v."Id" = a."VaultId"
            WHERE lower(a."LoginName") = lower($1)
            LIMIT 1
            "#,
        )
        .bind(login_name.trim())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("读取账号资产失败：{e}"))?;

        let Some(AccAssetRow {
            id: acc_id,
            vault_id,
            is_vault_extended: is_vault_ext,
            vault_money,
            goblin_points,
            w_coin_c,
            w_coin_p,
        }) = acc
        else {
            return Ok(None);
        };

        let char_invs: Vec<(String, Option<Uuid>, i32)> = sqlx::query_as(
            r#"
            SELECT c."Name", c."InventoryId", COALESCE(inv."Money", 0)::int4
            FROM data."Character" c
            LEFT JOIN data."ItemStorage" inv ON inv."Id" = c."InventoryId"
            WHERE c."AccountId" = $1
            ORDER BY c."CharacterSlot" ASC
            "#,
        )
        .bind(acc_id)
        .fetch_all(&self.pool)
        .await
        .unwrap_or_default();

        let mut storage_labels: HashMap<Uuid, String> = HashMap::new();
        let mut storage_ids: Vec<Uuid> = Vec::new();
        if let Some(vid) = vault_id {
            storage_ids.push(vid);
            storage_labels.insert(vid, "公共仓库".to_string());
        }
        let mut total_char_money: i64 = 0;
        for (cname, inv_opt, money) in &char_invs {
            total_char_money += *money as i64;
            if let Some(iid) = inv_opt {
                storage_ids.push(*iid);
                storage_labels.insert(*iid, format!("角色 {cname}"));
            }
        }

        let mut jewel_map: HashMap<String, i64> = HashMap::new();
        let mut recent_items = Vec::new();
        if !storage_ids.is_empty() {
            let rows: Vec<(Uuid, i16, i16, i16, String, i16, f64)> = sqlx::query_as(
                r#"
                SELECT i."ItemStorageId", i."ItemSlot"::int2, d."Group"::int2, d."Number"::int2, COALESCE(d."Name", ''), i."Level"::int2, i."Durability"::float8
                FROM data."Item" i
                JOIN config."ItemDefinition" d ON d."Id" = i."DefinitionId"
                WHERE i."ItemStorageId" = ANY($1)
                ORDER BY i."ItemStorageId", i."ItemSlot" ASC
                LIMIT 400
                "#,
            )
            .bind(&storage_ids)
            .fetch_all(&self.pool)
            .await
            .unwrap_or_default();

            for (sid, slot, grp, num, raw_name, lv, dur) in rows {
                let label = storage_labels.get(&sid).cloned().unwrap_or_default();
                let is_jewel = matches!(
                    (grp, num),
                    (14, 13)
                        | (14, 14)
                        | (14, 16)
                        | (12, 15)
                        | (14, 22)
                        | (14, 31)
                        | (14, 41)
                        | (14, 42)
                        | (12, 30)
                        | (12, 31)
                        | (12, 136..=143)
                );
                if is_jewel {
                    let zh = crate::i18n::item_name_zh(Some(grp), Some(num), &raw_name, overrides);
                    let inc = if matches!((grp, num), (12, 30) | (12, 31) | (12, 136..=143)) {
                        ((lv + 1) as i64) * 10
                    } else {
                        1
                    };
                    *jewel_map.entry(zh).or_insert(0) += inc;
                }
                if recent_items.len() < 80 {
                    recent_items.push(PgAssetItemRow {
                        storage_label: label,
                        group: grp,
                        number: num,
                        raw_name,
                        level: lv,
                        durability: dur,
                        slot,
                    });
                }
            }
        }
        let mut jewel_counts: Vec<(String, i64)> = jewel_map.into_iter().collect();
        jewel_counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        Ok(Some(PgAccountAssets {
            vault_initialized: vault_id.is_some(),
            is_vault_extended: is_vault_ext,
            vault_money: vault_money.unwrap_or(0) as i64,
            total_char_money,
            goblin_points,
            w_coin_c,
            w_coin_p,
            jewel_counts,
            recent_items,
        }))
    }

    async fn resolve_target_storage(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        login_name: &str,
        target: &DeliveryTarget,
    ) -> Result<(Uuid, i32, GridSpec, String), String> {
        match target {
            DeliveryTarget::Vault => {
                let row: Option<(Option<Uuid>, bool, Option<i32>)> = sqlx::query_as(
                    r#"
                    SELECT a."VaultId", a."IsVaultExtended", v."Money"
                    FROM data."Account" a
                    LEFT JOIN data."ItemStorage" v ON v."Id" = a."VaultId"
                    WHERE lower(a."LoginName") = lower($1)
                    FOR UPDATE OF a
                    "#,
                )
                .bind(login_name.trim())
                .fetch_optional(&mut **tx)
                .await
                .map_err(|e| format!("查询公共仓库失败：{e}"))?;
                let Some((vault_opt, is_ext, money_opt)) = row else {
                    return Err("未找到目标游戏账号。".to_string());
                };
                let Some(vid) = vault_opt else {
                    return Err("该账号尚未初始化公共仓库，请先登录游戏打开一次仓库，或改选「角色背包」。".to_string());
                };
                let _: Option<(Uuid,)> = sqlx::query_as(
                    r#"SELECT "Id" FROM data."ItemStorage" WHERE "Id" = $1 FOR UPDATE"#,
                )
                .bind(vid)
                .fetch_optional(&mut **tx)
                .await
                .map_err(|e| format!("锁定仓库失败：{e}"))?;
                Ok((
                    vid,
                    money_opt.unwrap_or(0),
                    GridSpec::vault(is_ext),
                    "公共仓库".to_string(),
                ))
            }
            DeliveryTarget::Character { id, name } => {
                let row: Option<(String, Option<Uuid>, i32, Option<i32>)> = sqlx::query_as(
                    r#"
                    SELECT c."Name", c."InventoryId", c."InventoryExtensions", inv."Money"
                    FROM data."Character" c
                    JOIN data."Account" a ON a."Id" = c."AccountId"
                    LEFT JOIN data."ItemStorage" inv ON inv."Id" = c."InventoryId"
                    WHERE c."Id" = $1 AND lower(a."LoginName") = lower($2)
                    FOR UPDATE OF c
                    "#,
                )
                .bind(*id)
                .bind(login_name.trim())
                .fetch_optional(&mut **tx)
                .await
                .map_err(|e| format!("查询角色背包失败：{e}"))?;
                let Some((cname, inv_opt, ext, money_opt)) = row else {
                    return Err(format!("未找到属于该账号的角色「{name}」。"));
                };
                let Some(iid) = inv_opt else {
                    return Err(format!("角色「{cname}」背包尚未初始化，请先登录该角色进入游戏一次。"));
                };
                let _: Option<(Uuid,)> = sqlx::query_as(
                    r#"SELECT "Id" FROM data."ItemStorage" WHERE "Id" = $1 FOR UPDATE"#,
                )
                .bind(iid)
                .fetch_optional(&mut **tx)
                .await
                .map_err(|e| format!("锁定角色背包失败：{e}"))?;
                Ok((
                    iid,
                    money_opt.unwrap_or(0),
                    GridSpec::inventory(ext.clamp(0, 4) as u8),
                    format!("角色背包:{cname}"),
                ))
            }
        }
    }

    async fn load_occupied_items(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        storage_id: Uuid,
    ) -> Result<Vec<OccupiedItem>, String> {
        let rows: Vec<(i16, i16, i16)> = sqlx::query_as(
            r#"
            SELECT i."ItemSlot"::int2, COALESCE(d."Width", 1)::int2, COALESCE(d."Height", 1)::int2
            FROM data."Item" i
            LEFT JOIN config."ItemDefinition" d ON d."Id" = i."DefinitionId"
            WHERE i."ItemStorageId" = $1
            "#,
        )
        .bind(storage_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("读取存储网格占用失败：{e}"))?;
        Ok(rows
            .into_iter()
            .filter_map(|(s, w, h)| {
                u8::try_from(s).ok().map(|slot| OccupiedItem {
                    slot,
                    width: w.clamp(1, 8) as u8,
                    height: h.clamp(1, 8) as u8,
                })
            })
            .collect())
    }

    /// 预检整批道具与 Zen 是否能放入目标仓库/背包（只读回滚，不修改任何数据）
    pub async fn precheck_delivery_pg(
        &self,
        login_name: &str,
        target: &DeliveryTarget,
        total_zen: i64,
        items: &[PgNewItemSpec],
        catalog: &OpenMuCatalog,
    ) -> Result<String, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let (storage_id, cur_money, spec, target_label) =
            Self::resolve_target_storage(&mut tx, login_name, target).await?;

        if total_zen > 0 && (cur_money as i64) + total_zen > 2_000_000_000 {
            let _ = tx.rollback().await;
            return Err(format!(
                "{target_label} 金币将超过 2,000,000,000 上限（当前 {}，本次 +{}），请先转移部分金币。",
                crate::i18n::format_number(cur_money as i64),
                crate::i18n::format_number(total_zen)
            ));
        }

        let is_vault = matches!(target, DeliveryTarget::Vault);
        let mut footprints = Vec::with_capacity(items.len());
        for it in items {
            let Some(def) = catalog.get_item(it.definition_id) else {
                let _ = tx.rollback().await;
                return Err(format!("服务端道具目录中未找到「{}」，请先在后台刷新目录。", it.label_zh));
            };
            if is_vault && (def.is_bound_to_character || !def.is_storable) {
                let _ = tx.rollback().await;
                return Err(format!("「{}」为角色绑定/不可存仓物品，请选择发放至「指定角色背包」。", it.label_zh));
            }
            footprints.push(ItemFootprint {
                width: def.width,
                height: def.height,
                label: it.label_zh.clone(),
            });
        }

        if !footprints.is_empty() {
            let existing = Self::load_occupied_items(&mut tx, storage_id).await?;
            allocate_slots(&spec, &existing, &footprints).map_err(|e| e.to_string())?;
        }
        let _ = tx.rollback().await;
        Ok(target_label)
    }

    /// 原子发放游戏内道具（含技能/幸运/追加/卓越/再生/380/套装/镶嵌孔/限时）及 Zen
    pub async fn deliver_bundle_pg(
        &self,
        login_name: &str,
        target: &DeliveryTarget,
        zen: i32,
        items: &[PgNewItemSpec],
        catalog: &OpenMuCatalog,
    ) -> Result<PgDeliveryReceipt, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let (storage_id, cur_money, spec, target_label) =
            Self::resolve_target_storage(&mut tx, login_name, target).await?;

        if zen > 0 && (cur_money as i64) + (zen as i64) > 2_000_000_000 {
            let _ = tx.rollback().await;
            return Err(format!("{target_label} 金币将超过 2,000,000,000 上限。"));
        }

        let is_vault = matches!(target, DeliveryTarget::Vault);
        let mut footprints = Vec::with_capacity(items.len());
        for it in items {
            let Some(def) = catalog.get_item(it.definition_id) else {
                let _ = tx.rollback().await;
                return Err(format!("服务端道具目录中未找到「{}」。", it.label_zh));
            };
            if is_vault && (def.is_bound_to_character || !def.is_storable) {
                let _ = tx.rollback().await;
                return Err(format!("「{}」不可存仓，请选择「指定角色背包」。", it.label_zh));
            }
            footprints.push(ItemFootprint {
                width: def.width,
                height: def.height,
                label: it.label_zh.clone(),
            });
        }

        let slots = if footprints.is_empty() {
            vec![]
        } else {
            let existing = Self::load_occupied_items(&mut tx, storage_id).await?;
            allocate_slots(&spec, &existing, &footprints).map_err(|e| e.to_string())?
        };

        let luck_type = Uuid::parse_str(OPT_TYPE_LUCK).ok();
        let opt_type = Uuid::parse_str(OPT_TYPE_OPTION).ok();
        let guardian_type = Uuid::parse_str(OPT_TYPE_GUARDIAN).ok();
        let ancient_bonus_type = Uuid::parse_str(OPT_TYPE_ANCIENT_BONUS).ok();

        for (spec_item, slot) in items.iter().zip(slots.iter()) {
            let def = catalog.get_item(spec_item.definition_id).expect("checked above");
            let new_item_id = Uuid::new_v4();
            let durability = spec_item
                .durability
                .unwrap_or_else(|| def.durability.max(1) as f64);
            let expires_at = spec_item
                .expires_hours
                .filter(|h| *h > 0)
                .map(|h| Utc::now() + chrono::Duration::hours(h));
            let level = spec_item.level.min(def.max_item_level) as i16;
            let has_skill = spec_item.has_skill && def.has_skill;
            let socket_count = (spec_item.socket_count.min(def.max_sockets)) as i32;

            sqlx::query(
                r#"
                INSERT INTO data."Item"
                    ("Id", "DefinitionId", "Durability", "ExpiresAt", "HasSkill", "ItemSlot", "ItemStorageId", "Level", "PetExperience", "SocketCount")
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 0, $9)
                "#,
            )
            .bind(new_item_id)
            .bind(def.id)
            .bind(durability)
            .bind(expires_at)
            .bind(has_skill)
            .bind(*slot as i16)
            .bind(storage_id)
            .bind(level)
            .bind(socket_count)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("写入道具「{}」失败：{e}", spec_item.label_zh))?;

            let mut opt_idx = 0i32;
            let mut insert_opt = |opt_id: Uuid, opt_lv: i32| {
                let idx = opt_idx;
                opt_idx += 1;
                (Uuid::new_v4(), new_item_id, opt_id, opt_lv, idx)
            };
            let mut links_to_insert = Vec::new();

            // 幸运
            if spec_item.has_luck {
                if let Some(opt) = find_allowed_option(catalog, def, luck_type) {
                    links_to_insert.push(insert_opt(opt.id, 1));
                }
            }
            // 追加属性 (+4..+28 => level 1..=7)
            if spec_item.option_level > 0 {
                if let Some(opt) = find_allowed_option(catalog, def, opt_type) {
                    links_to_insert.push(insert_opt(opt.id, spec_item.option_level.min(7) as i32));
                }
            }
            // 卓越属性 / 翅膀属性（仅允许归属于该物品 option_def_ids 的合法词条）
            for exc_id in &spec_item.excellent_option_ids {
                if let Some(opt) = catalog.options_by_id.get(exc_id) {
                    if def.option_def_ids.contains(&opt.option_def_id) {
                        links_to_insert.push(insert_opt(*exc_id, 1));
                    }
                }
            }
            // 再生强化（仅允许归属于该物品 option_def_ids 的合法词条）
            if let Some(harm_id) = spec_item.harmony_option_id {
                if let Some(opt) = catalog.options_by_id.get(&harm_id) {
                    if def.option_def_ids.contains(&opt.option_def_id) {
                        links_to_insert.push(insert_opt(harm_id, spec_item.harmony_level.max(1) as i32));
                    }
                }
            }
            // 380 强化
            if spec_item.has_guardian_option {
                if let Some(opt) = find_allowed_option(catalog, def, guardian_type) {
                    links_to_insert.push(insert_opt(opt.id, 1));
                }
            }
            // 远古套装
            if let Some(ios_id) = spec_item.ancient_set_item_id {
                if let Some(set_item) = def.ancient_sets.iter().find(|s| s.item_of_set_id == ios_id) {
                    sqlx::query(
                        r#"INSERT INTO data."ItemItemOfItemSet" ("ItemId", "ItemOfItemSetId") VALUES ($1, $2)"#,
                    )
                    .bind(new_item_id)
                    .bind(ios_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("写入套装关联失败：{e}"))?;

                    let bonus_id = set_item
                        .bonus_option_id
                        .or_else(|| find_allowed_option(catalog, def, ancient_bonus_type).map(|o| o.id));
                    if let Some(bid) = bonus_id {
                        let lv = if spec_item.ancient_bonus_level >= 10 { 2 } else { 1 };
                        links_to_insert.push(insert_opt(bid, lv));
                    }
                }
            }

            for (link_id, item_id, opt_id, opt_lv, idx) in links_to_insert {
                sqlx::query(
                    r#"INSERT INTO data."ItemOptionLink" ("Id", "ItemId", "ItemOptionId", "Level", "Index") VALUES ($1, $2, $3, $4, $5)"#,
                )
                .bind(link_id)
                .bind(item_id)
                .bind(opt_id)
                .bind(opt_lv)
                .bind(idx)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("写入道具词条失败：{e}"))?;
            }
        }

        if zen > 0 {
            sqlx::query(r#"UPDATE data."ItemStorage" SET "Money" = "Money" + $2 WHERE "Id" = $1"#)
                .bind(storage_id)
                .bind(zen)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("发放金币失败：{e}"))?;
        }

        tx.commit().await.map_err(|e| format!("提交发放事务失败：{e}"))?;
        Ok(PgDeliveryReceipt {
            target_label,
            inserted_items: items.len(),
            added_zen: zen,
        })
    }

    async fn charge_zen_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        inv_id: Option<Uuid>,
        vault_id: Option<Uuid>,
        zen_fee: i32,
    ) -> Result<(), String> {
        if zen_fee <= 0 {
            return Ok(());
        }
        let inv_money: i32 = if let Some(iid) = inv_id {
            sqlx::query_scalar(r#"SELECT "Money" FROM data."ItemStorage" WHERE "Id" = $1 FOR UPDATE"#)
                .bind(iid)
                .fetch_optional(&mut **tx)
                .await
                .map_err(|e| e.to_string())?
                .unwrap_or(0)
        } else {
            0
        };
        if inv_money >= zen_fee {
            sqlx::query(r#"UPDATE data."ItemStorage" SET "Money" = "Money" - $2 WHERE "Id" = $1"#)
                .bind(inv_id.expect("inv present"))
                .bind(zen_fee)
                .execute(&mut **tx)
                .await
                .map_err(|e| e.to_string())?;
            return Ok(());
        }
        let rem = zen_fee - inv_money.max(0);
        let vault_money: i32 = if let Some(vid) = vault_id {
            sqlx::query_scalar(r#"SELECT "Money" FROM data."ItemStorage" WHERE "Id" = $1 FOR UPDATE"#)
                .bind(vid)
                .fetch_optional(&mut **tx)
                .await
                .map_err(|e| e.to_string())?
                .unwrap_or(0)
        } else {
            0
        };
        if vault_money < rem {
            return Err(format!(
                "金币不足：需要 {} Zen（当前角色背包 {} + 公共仓库 {}）。",
                crate::i18n::format_number(zen_fee as i64),
                crate::i18n::format_number(inv_money as i64),
                crate::i18n::format_number(vault_money as i64)
            ));
        }
        if let Some(iid) = inv_id {
            if inv_money > 0 {
                sqlx::query(r#"UPDATE data."ItemStorage" SET "Money" = 0 WHERE "Id" = $1"#)
                    .bind(iid)
                    .execute(&mut **tx)
                    .await
                    .map_err(|e| e.to_string())?;
            }
        }
        sqlx::query(r#"UPDATE data."ItemStorage" SET "Money" = "Money" - $2 WHERE "Id" = $1"#)
            .bind(vault_id.expect("vault present"))
            .bind(rem)
            .execute(&mut **tx)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 在同一个 PG 行锁事务内重读最新五维与自由点、执行守恒计算闭包、可选扣除 Zen 并提交（杜绝并发竞态丢点）
    pub async fn mutate_character_stats_atomic<F, R>(
        &self,
        char_id: Uuid,
        zen_fee: i32,
        compute: F,
    ) -> Result<(CurrentStats, R), String>
    where
        F: FnOnce(&CurrentStats) -> Result<(CurrentStats, R), String>,
    {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        type LockedCharRow = (Option<Uuid>, Option<Uuid>, i32, i32, i32);
        let row: Option<LockedCharRow> = sqlx::query_as(
            r#"
            SELECT
                c."InventoryId",
                a."VaultId",
                c."LevelUpPoints",
                COALESCE(c."UsedFruitPoints", 0)::int4,
                COALESCE(c."UsedNegFruitPoints", 0)::int4
            FROM data."Character" c
            JOIN data."Account" a ON a."Id" = c."AccountId"
            WHERE c."Id" = $1
            FOR UPDATE OF c
            "#,
        )
        .bind(char_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("锁定角色失败：{e}"))?;
        let Some((inv_id, vault_id, level_up_points, used_fruit, used_neg_fruit)) = row else {
            return Err("未找到目标角色。".to_string());
        };

        let stat_rows: Vec<(Uuid, f32)> = sqlx::query_as(
            r#"SELECT "DefinitionId", "Value" FROM data."StatAttribute" WHERE "CharacterId" = $1 FOR UPDATE"#,
        )
        .bind(char_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("锁定角色属性失败：{e}"))?;

        let mut fresh = CurrentStats {
            level: 1,
            level_up_points,
            used_fruit_points: used_fruit,
            used_neg_fruit_points: used_neg_fruit,
            ..Default::default()
        };
        for (def_id, val) in stat_rows {
            let v = val.round() as i32;
            match def_id.to_string().as_str() {
                STAT_LEVEL => fresh.level = v,
                STAT_MASTER_LEVEL => fresh.master_level = v,
                STAT_RESETS => fresh.resets = v,
                STAT_STRENGTH => fresh.strength = v,
                STAT_AGILITY => fresh.agility = v,
                STAT_VITALITY => fresh.vitality = v,
                STAT_ENERGY => fresh.energy = v,
                STAT_LEADERSHIP => fresh.leadership = v,
                _ => {}
            }
        }

        let (new_stats, out) = compute(&fresh)?;
        Self::charge_zen_in_tx(&mut tx, inv_id, vault_id, zen_fee).await?;

        sqlx::query(r#"UPDATE data."Character" SET "LevelUpPoints" = $2 WHERE "Id" = $1"#)
            .bind(char_id)
            .bind(new_stats.level_up_points.max(0))
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("更新未分配点数失败：{e}"))?;

        for (def_str, val) in [
            (STAT_STRENGTH, new_stats.strength.max(0) as f32),
            (STAT_AGILITY, new_stats.agility.max(0) as f32),
            (STAT_VITALITY, new_stats.vitality.max(0) as f32),
            (STAT_ENERGY, new_stats.energy.max(0) as f32),
            (STAT_LEADERSHIP, new_stats.leadership.max(0) as f32),
        ] {
            let def_id = Uuid::parse_str(def_str).expect("valid");
            upsert_char_stat(&mut tx, char_id, def_id, val).await?;
        }

        tx.commit().await.map_err(|e| format!("保存属性修改失败：{e}"))?;
        Ok((new_stats, out))
    }

    /// 玩家自助修改角色名（须在调用前已完成 Fail-Closed 离线检测；事务内校验归属与全局唯一性）
    pub async fn rename_character_atomic(
        &self,
        login_name: &str,
        char_id: Uuid,
        new_name: &str,
    ) -> Result<String, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let row: Option<(Uuid, String)> = sqlx::query_as(
            r#"
            SELECT c."Id", c."Name"
            FROM data."Character" c
            JOIN data."Account" a ON a."Id" = c."AccountId"
            WHERE c."Id" = $1 AND lower(a."LoginName") = lower($2)
            FOR UPDATE OF c
            "#,
        )
        .bind(char_id)
        .bind(login_name.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("校验角色归属失败：{e}"))?;
        let Some((_, old_name)) = row else {
            let _ = tx.rollback().await;
            return Err("未找到目标角色或该角色不属于当前登录账号。".to_string());
        };
        if old_name == new_name {
            let _ = tx.rollback().await;
            return Err("新角色名与当前角色名相同。".to_string());
        }
        let exists: Option<(i32,)> = sqlx::query_as(
            r#"SELECT 1 FROM data."Character" WHERE lower("Name") = lower($1) AND "Id" <> $2 LIMIT 1"#,
        )
        .bind(new_name)
        .bind(char_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("检查角色名重名失败：{e}"))?;
        if exists.is_some() {
            let _ = tx.rollback().await;
            return Err("该角色名已被其他玩家使用，请更换一个名称。".to_string());
        }
        sqlx::query(r#"UPDATE data."Character" SET "Name" = $2 WHERE "Id" = $1"#)
            .bind(char_id)
            .bind(new_name)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("保存新角色名失败：{e}"))?;
        tx.commit().await.map_err(|e| format!("提交改名事务失败：{e}"))?;
        Ok(old_name)
    }

    /// 玩家自助洗红名（可选原子扣 Zen）
    pub async fn player_clear_pk_atomic(&self, char_id: Uuid, zen_fee: i32) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let row: Option<(Option<Uuid>, Option<Uuid>, i32, i32)> = sqlx::query_as(
            r#"
            SELECT c."InventoryId", a."VaultId", c."State", c."PlayerKillCount"
            FROM data."Character" c
            JOIN data."Account" a ON a."Id" = c."AccountId"
            WHERE c."Id" = $1
            FOR UPDATE OF c
            "#,
        )
        .bind(char_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("查询角色红名状态失败：{e}"))?;
        let Some((inv_id, vault_id, state, pk)) = row else {
            return Err("未找到目标角色。".to_string());
        };
        if state <= 3 && pk <= 0 {
            return Err("该角色当前不是红名状态，无需清洗。".to_string());
        }
        Self::charge_zen_in_tx(&mut tx, inv_id, vault_id, zen_fee).await?;
        sqlx::query(
            r#"UPDATE data."Character" SET "State" = 3, "PlayerKillCount" = 0, "StateRemainingSeconds" = 0 WHERE "Id" = $1"#,
        )
        .bind(char_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("清洗红名失败：{e}"))?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn query_minigame_period_stats(
        &self,
        char_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<PgMiniGamePeriodRow>, String> {
        sqlx::query_as(
            r#"
            SELECT
                COALESCE(mg."Type", 0)::int4 AS mini_game_type,
                COUNT(*)::bigint AS game_count,
                COALESCE(SUM(r."Score"), 0)::bigint AS total_score,
                COALESCE(MAX(r."Score"), 0)::int4 AS best_score
            FROM data."MiniGameRankingEntry" r
            LEFT JOIN config."MiniGameDefinition" mg ON mg."Id" = r."MiniGameId"
            WHERE r."CharacterId" = $1 AND r."Timestamp" >= $2
            GROUP BY mg."Type"
            "#,
        )
        .bind(char_id)
        .bind(since)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取小游戏周期统计失败：{e}"))
    }

    /// 纯单条 PostgreSQL 批量采集近期活跃角色快照（含账号三类商城币存档余额，零 HTTP 扇出）
    pub async fn capture_recent_character_snapshots(
        &self,
        limit: i64,
    ) -> Result<Vec<NewCharacterSnapshot>, String> {
        let lv_id = Uuid::parse_str(STAT_LEVEL).expect("valid");
        let ml_id = Uuid::parse_str(STAT_MASTER_LEVEL).expect("valid");
        let rs_id = Uuid::parse_str(STAT_RESETS).expect("valid");
        #[derive(FromRow)]
        struct SnapRow {
            login_name: String,
            char_id: Uuid,
            char_name: String,
            level: i32,
            master_level: i32,
            resets: i32,
            experience: i64,
            master_experience: i64,
            inv_money: i64,
            vault_money: i64,
            w_coin_c: i32,
            w_coin_p: i32,
            goblin_points: i32,
        }
        let rows: Vec<SnapRow> = sqlx::query_as(
            r#"
            SELECT
                a."LoginName" AS login_name,
                c."Id" AS char_id,
                c."Name" AS char_name,
                COALESCE(ROUND(lv."Value")::int4, 1) AS level,
                COALESCE(ROUND(ml."Value")::int4, 0) AS master_level,
                COALESCE(ROUND(rs."Value")::int4, 0) AS resets,
                c."Experience" AS experience,
                c."MasterExperience" AS master_experience,
                COALESCE(inv."Money", 0)::bigint AS inv_money,
                COALESCE(v."Money", 0)::bigint AS vault_money,
                a."WCoinC" AS w_coin_c,
                a."WCoinP" AS w_coin_p,
                a."GoblinPoints" AS goblin_points
            FROM data."Character" c
            JOIN data."Account" a ON a."Id" = c."AccountId"
            LEFT JOIN data."ItemStorage" inv ON inv."Id" = c."InventoryId"
            LEFT JOIN data."ItemStorage" v ON v."Id" = a."VaultId"
            LEFT JOIN data."StatAttribute" lv ON lv."CharacterId" = c."Id" AND lv."DefinitionId" = $1
            LEFT JOIN data."StatAttribute" ml ON ml."CharacterId" = c."Id" AND ml."DefinitionId" = $2
            LEFT JOIN data."StatAttribute" rs ON rs."CharacterId" = c."Id" AND rs."DefinitionId" = $3
            WHERE a."IsBot" = false AND a."IsTemplate" = false
            ORDER BY a."LastSeenDate" DESC
            LIMIT $4
            "#,
        )
        .bind(lv_id)
        .bind(ml_id)
        .bind(rs_id)
        .bind(limit.clamp(1, 2000))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("批量采集角色快照失败：{e}"))?;

        Ok(rows
            .into_iter()
            .map(|r| NewCharacterSnapshot {
                login_name: r.login_name,
                character_id: r.char_id.to_string(),
                character_name: r.char_name,
                level: r.level,
                master_level: r.master_level,
                resets: r.resets,
                experience: r.experience,
                master_experience: r.master_experience,
                inventory_money: r.inv_money,
                vault_money: r.vault_money,
                w_coin_c: r.w_coin_c,
                w_coin_p: r.w_coin_p,
                goblin_points: r.goblin_points,
            })
            .collect())
    }

    pub async fn capture_account_character_snapshots(
        &self,
        login_name: &str,
    ) -> Result<Vec<NewCharacterSnapshot>, String> {
        let lv_id = Uuid::parse_str(STAT_LEVEL).expect("valid");
        let ml_id = Uuid::parse_str(STAT_MASTER_LEVEL).expect("valid");
        let rs_id = Uuid::parse_str(STAT_RESETS).expect("valid");
        #[derive(FromRow)]
        struct SnapRow {
            login_name: String,
            char_id: Uuid,
            char_name: String,
            level: i32,
            master_level: i32,
            resets: i32,
            experience: i64,
            master_experience: i64,
            inv_money: i64,
            vault_money: i64,
            w_coin_c: i32,
            w_coin_p: i32,
            goblin_points: i32,
        }
        let rows: Vec<SnapRow> = sqlx::query_as(
            r#"
            SELECT
                a."LoginName" AS login_name,
                c."Id" AS char_id,
                c."Name" AS char_name,
                COALESCE(ROUND(lv."Value")::int4, 1) AS level,
                COALESCE(ROUND(ml."Value")::int4, 0) AS master_level,
                COALESCE(ROUND(rs."Value")::int4, 0) AS resets,
                c."Experience" AS experience,
                c."MasterExperience" AS master_experience,
                COALESCE(inv."Money", 0)::bigint AS inv_money,
                COALESCE(v."Money", 0)::bigint AS vault_money,
                a."WCoinC" AS w_coin_c,
                a."WCoinP" AS w_coin_p,
                a."GoblinPoints" AS goblin_points
            FROM data."Character" c
            JOIN data."Account" a ON a."Id" = c."AccountId"
            LEFT JOIN data."ItemStorage" inv ON inv."Id" = c."InventoryId"
            LEFT JOIN data."ItemStorage" v ON v."Id" = a."VaultId"
            LEFT JOIN data."StatAttribute" lv ON lv."CharacterId" = c."Id" AND lv."DefinitionId" = $2
            LEFT JOIN data."StatAttribute" ml ON ml."CharacterId" = c."Id" AND ml."DefinitionId" = $3
            LEFT JOIN data."StatAttribute" rs ON rs."CharacterId" = c."Id" AND rs."DefinitionId" = $4
            WHERE lower(a."LoginName") = lower($1)
            "#,
        )
        .bind(login_name.trim())
        .bind(lv_id)
        .bind(ml_id)
        .bind(rs_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("采集个人角色快照失败：{e}"))?;

        Ok(rows
            .into_iter()
            .map(|r| NewCharacterSnapshot {
                login_name: r.login_name,
                character_id: r.char_id.to_string(),
                character_name: r.char_name,
                level: r.level,
                master_level: r.master_level,
                resets: r.resets,
                experience: r.experience,
                master_experience: r.master_experience,
                inventory_money: r.inv_money,
                vault_money: r.vault_money,
                w_coin_c: r.w_coin_c,
                w_coin_p: r.w_coin_p,
                goblin_points: r.goblin_points,
            })
            .collect())
    }

    /// 一次性按在线角色名列表查询所有在线角色的位置、地图、职业与战盟（供实时地图监控使用）
    pub async fn list_online_characters_by_names(
        &self,
        names: &[String],
    ) -> Result<Vec<PgOnlineCharInfo>, String> {
        if names.is_empty() {
            return Ok(vec![]);
        }
        let lv_id = Uuid::parse_str(STAT_LEVEL).expect("valid");
        let ml_id = Uuid::parse_str(STAT_MASTER_LEVEL).expect("valid");
        let rs_id = Uuid::parse_str(STAT_RESETS).expect("valid");
        sqlx::query_as(
            r#"
            SELECT
                c."Id" AS id,
                COALESCE(a."LoginName", '') AS login_name,
                c."Name" AS name,
                COALESCE(cc."Name", '') AS class_name,
                COALESCE(ROUND(lv."Value")::int4, 1) AS level,
                COALESCE(ROUND(ml."Value")::int4, 0) AS master_level,
                COALESCE(ROUND(rs."Value")::int4, 0) AS resets,
                gm."Number"::int4 AS map_number,
                gm."Name" AS map_name,
                c."PositionX" AS position_x,
                c."PositionY" AS position_y,
                c."State" AS hero_state,
                c."CharacterStatus" AS character_status,
                g."Name" AS guild_name
            FROM data."Character" c
            LEFT JOIN data."Account" a ON a."Id" = c."AccountId"
            LEFT JOIN config."CharacterClass" cc ON cc."Id" = c."CharacterClassId"
            LEFT JOIN config."GameMapDefinition" gm ON gm."Id" = c."CurrentMapId"
            LEFT JOIN data."StatAttribute" lv ON lv."CharacterId" = c."Id" AND lv."DefinitionId" = $2
            LEFT JOIN data."StatAttribute" ml ON ml."CharacterId" = c."Id" AND ml."DefinitionId" = $3
            LEFT JOIN data."StatAttribute" rs ON rs."CharacterId" = c."Id" AND rs."DefinitionId" = $4
            LEFT JOIN guild."GuildMember" gmem ON gmem."Id" = c."Id"
            LEFT JOIN guild."Guild" g ON g."Id" = gmem."GuildId"
            WHERE c."Name" = ANY($1)
            "#,
        )
        .bind(names)
        .bind(lv_id)
        .bind(ml_id)
        .bind(rs_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("查询在线角色地图分布失败：{e}"))
    }
}

#[derive(Debug, Clone, Default)]
pub struct LiveSettingsOverlay {
    pub playtime_active: Option<bool>,
    pub playtime_points: Option<i64>,
    pub playtime_interval_minutes: Option<i64>,
    pub playtime_include_offline: Option<bool>,
    pub potion_durabilities: std::collections::HashMap<(i16, i16), i64>,
    pub box_exc_max: Option<i64>,
    pub box_exc_chance: Option<f64>,
    pub xshop_for_sale_total: Option<i64>,
    pub xshop_giftable_count: Option<i64>,
    pub xshop_wcoin_count: Option<i64>,
    pub xshop_prices: std::collections::HashMap<i32, i64>,
}

impl OpenMuPg {
    /// 只读查询当前服务器生效的挂机赠币、药水叠加、宝箱卓越与 X 店实时价格，供 `/settings` 叠加显示。
    pub async fn fetch_live_settings_overlay(&self) -> Result<LiveSettingsOverlay, String> {
        let mut ov = LiveSettingsOverlay::default();

        // 1. GoblinPointsForPlayTimePlugIn
        let plugin_row: Option<(bool, Option<String>)> = sqlx::query_as(
            r#"SELECT "IsActive", "CustomConfiguration" FROM config."PlugInConfiguration" WHERE "TypeId" = '29a6d015-a94b-4f96-a638-6134ddc9ed0c' LIMIT 1"#,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("读取挂机插件配置失败：{e}"))?;
        if let Some((active, cfg_opt)) = plugin_row {
            ov.playtime_active = Some(active);
            if let Some(raw) = cfg_opt {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                    ov.playtime_points = v.get("Points").and_then(|x| x.as_i64());
                    ov.playtime_include_offline =
                        v.get("IncludeOfflineLeveling").and_then(|x| x.as_bool());
                    if let Some(iv) = v.get("Interval").and_then(|x| x.as_str()) {
                        let parts: Vec<i64> = iv.split(':').filter_map(|p| p.parse().ok()).collect();
                        if parts.len() >= 2 {
                            ov.playtime_interval_minutes = Some(parts[0] * 60 + parts[1]);
                        }
                    }
                }
            }
        }

        // 2. Elite potion stack durabilities
        let pots: Vec<(i16, i16, i32)> = sqlx::query_as(
            r#"SELECT "Group", "Number", "Durability"::int4 FROM config."ItemDefinition" WHERE "Group" = 14 AND "Number" IN (70, 71, 94, 133)"#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("读取精华药水配置失败：{e}"))?;
        for (g, n, d) in pots {
            ov.potion_durabilities.insert((g, n), d as i64);
        }

        // 3. Box excellent overrides (sample across the 7 target drop groups)
        let exc_row: Option<(Option<i32>, Option<f64>)> = sqlx::query_as(
            r#"
            SELECT
                MAX("ExcellentOptionsMaximumOptionsPerItem")::int4,
                MAX("ExcellentOptionsAddChance")::float8
            FROM config."ItemDropItemGroup"
            WHERE "Description" ILIKE 'Box of Kundun%'
               OR "Description" ILIKE 'Golden Box - Excellent Items%'
               OR "Description" ILIKE 'Silver Box - Excellent Items%'
            "#,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("读取宝箱卓越规则失败：{e}"))?;
        if let Some((m, c)) = exc_row {
            ov.box_exc_max = m.map(|x| x as i64);
            ov.box_exc_chance = c;
        }

        // 4. CashShop live summary & price options
        let cs_sum: Option<(i64, i64, i64)> = sqlx::query_as(
            r#"
            SELECT
                COUNT(*)::bigint,
                COUNT(*) FILTER (WHERE "IsGiftable" = true)::bigint,
                COUNT(*) FILTER (WHERE "CoinType" IN (0, 1))::bigint
            FROM config."CashShopPackage"
            WHERE "IsForSale" = true
            "#,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("读取 X 店汇总失败：{e}"))?;
        if let Some((tot, gift, wcoin)) = cs_sum {
            ov.xshop_for_sale_total = Some(tot);
            ov.xshop_giftable_count = Some(gift);
            ov.xshop_wcoin_count = Some(wcoin);
        }

        let price_rows: Vec<(i32, i32)> = sqlx::query_as(
            r#"
            SELECT pr."PriceSequence"::int4, pr."Price"::int4
            FROM config."CashShopProduct" pr
            JOIN config."CashShopPackage" pk ON pk."Id" = pr."CashShopPackageId"
            WHERE pk."IsForSale" = true
            LIMIT 500
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .unwrap_or_default();
        for (seq, price) in price_rows {
            ov.xshop_prices.insert(seq, price as i64);
        }

        Ok(ov)
    }
}

fn find_allowed_option<'a>(
    catalog: &'a OpenMuCatalog,
    def: &CatalogItemDef,
    target_type: Option<Uuid>,
) -> Option<&'a CatalogItemOption> {
    let tid = target_type?;
    for od_id in &def.option_def_ids {
        if let Some(opts) = catalog.options_by_def.get(od_id) {
            if let Some(found) = opts.iter().find(|o| o.option_type_id == tid) {
                return Some(found);
            }
        }
    }
    None
}

fn map_stat_guid_key(guid: &str) -> Option<&'static str> {
    match guid {
        STAT_STRENGTH | STAT_TOTAL_STR => Some("str"),
        STAT_AGILITY | STAT_TOTAL_AGI => Some("agi"),
        STAT_VITALITY | STAT_TOTAL_VIT => Some("vit"),
        STAT_ENERGY | STAT_TOTAL_ENE => Some("ene"),
        STAT_LEADERSHIP | STAT_TOTAL_CMD => Some("cmd"),
        STAT_LEVEL => Some("level"),
        STAT_POINTS_PER_LEVEL => Some("points_per_level"),
        STAT_MAX_HP => Some("hp"),
        STAT_MAX_MP => Some("mp"),
        STAT_MAX_SD => Some("sd"),
        STAT_MAX_AG => Some("ag"),
        STAT_MIN_PHYS => Some("min_dmg"),
        STAT_MAX_PHYS => Some("max_dmg"),
        STAT_MIN_WIZ => Some("min_wiz"),
        STAT_MAX_WIZ => Some("max_wiz"),
        STAT_DEFENSE_BASE => Some("def"),
        STAT_ATTACK_SPEED => Some("atk_speed"),
        STAT_MAGIC_SPEED => Some("magic_speed"),
        STAT_ATK_RATE_PVM => Some("atk_rate"),
        STAT_DEF_RATE_PVM => Some("def_rate"),
        _ => None,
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
