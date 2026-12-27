use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

use crate::catalog::OpenMuCatalog;
use crate::db::{CodeInspectResult, Db, RedeemCodeRow, RedeemLogRow, RedeemReserveError};
use crate::i18n::{
    ancient_set_zh, class_name_zh, coin_type_label, format_number, format_utc_to_beijing,
    item_name_zh,
};
use crate::openmu::{GrantOutcome, OpenMuClient};
use crate::pg::{OpenMuPg, PgNewItemSpec};

pub use crate::pg::DeliveryTarget;

pub const MAX_BATCH_CODES: usize = 20;

fn default_qty() -> u8 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RewardEntry {
    Coin {
        coin_type: String,
        amount: i32,
    },
    Zen {
        amount: i32,
    },
    Item {
        definition_id: String,
        #[serde(default)]
        group: i16,
        #[serde(default)]
        number: i16,
        #[serde(default)]
        name_en: String,
        #[serde(default)]
        level: u8,
        #[serde(default)]
        durability: Option<f64>,
        #[serde(default)]
        has_skill: bool,
        #[serde(default)]
        has_luck: bool,
        #[serde(default)]
        option_level: u8,
        #[serde(default)]
        excellent_option_ids: Vec<String>,
        #[serde(default)]
        ancient_set_item_id: Option<String>,
        #[serde(default)]
        ancient_bonus_level: u8,
        #[serde(default)]
        socket_count: u8,
        #[serde(default)]
        harmony_option_id: Option<String>,
        #[serde(default)]
        harmony_level: u8,
        #[serde(default)]
        has_guardian_option: bool,
        #[serde(default)]
        expires_hours: Option<i64>,
        #[serde(default = "default_qty")]
        quantity: u8,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoinGrantProgress {
    pub index: usize,
    pub coin_type: String,
    pub amount: i32,
    pub reference: String,
    pub status: String,
    pub grant_id: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewRewardLine {
    pub kind: String,
    pub label_zh: String,
    pub detail_zh: String,
    pub tags: Vec<String>,
    pub requires_character_inventory: bool,
    pub footprint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewCodeItem {
    pub code: String,
    pub status: String,
    pub status_label_zh: String,
    pub message: String,
    pub note: String,
    pub already_used_at_bj: Option<String>,
    pub expires_at_bj: Option<String>,
    pub remaining_uses: i64,
    pub rewards: Vec<PreviewRewardLine>,
    pub summary_zh: String,
    pub needs_pg_delivery: bool,
    pub vault_allowed: bool,
    pub vault_block_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewCharOption {
    pub id: String,
    pub name: String,
    pub class_zh: String,
    pub level: i32,
    pub resets: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchPreviewResponse {
    pub ok: bool,
    pub message: Option<String>,
    pub items: Vec<PreviewCodeItem>,
    pub duplicate_codes: Vec<String>,
    pub truncated_count: usize,
    pub valid_count: usize,
    pub needs_delivery_target: bool,
    pub vault_allowed: bool,
    pub vault_block_reason: Option<String>,
    pub account_online: Option<bool>,
    pub pg_available: bool,
    pub characters: Vec<PreviewCharOption>,
    pub total_goblin_points: i64,
    pub total_zen: i64,
    pub total_item_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfirmCodeResult {
    pub code: String,
    pub ok: bool,
    pub status: String,
    pub message: String,
    pub summary_zh: String,
    pub delivery_target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchConfirmResponse {
    pub ok: bool,
    pub message: String,
    pub succeeded_count: usize,
    pub failed_count: usize,
    pub uncertain_count: usize,
    pub results: Vec<ConfirmCodeResult>,
}

pub struct RedeemDeps<'a> {
    pub db: &'a Db,
    pub pg: Option<&'a OpenMuPg>,
    pub openmu: &'a OpenMuClient,
    pub catalog: &'a OpenMuCatalog,
}

pub fn parse_batch_codes_with_truncation(raw: &str, max_count: usize) -> (Vec<String>, Vec<String>, usize) {
    let mut seen = HashSet::new();
    let mut dup_seen = HashSet::new();
    let mut unique = Vec::new();
    let mut duplicates = Vec::new();
    let mut truncated = 0usize;

    for token in raw.split(|c: char| {
        c == '\n'
            || c == '\r'
            || c == ','
            || c == '，'
            || c == ';'
            || c == '；'
            || c == '\t'
            || c == ' '
    }) {
        let code = token.trim().to_ascii_uppercase();
        if code.is_empty() {
            continue;
        }
        if !seen.insert(code.clone()) {
            if dup_seen.insert(code.clone()) {
                duplicates.push(code);
            }
            continue;
        }
        if unique.len() < max_count {
            unique.push(code);
        } else {
            truncated += 1;
        }
    }

    (unique, duplicates, truncated)
}

/// 将用户输入的单条/批量兑换码按换行、中英文逗号、分号、空格拆分、去重并转为大写，限制上限。
pub fn parse_batch_codes(raw: &str, max_count: usize) -> (Vec<String>, Vec<String>) {
    let (u, d, _) = parse_batch_codes_with_truncation(raw, max_count);
    (u, d)
}

pub fn parse_code_rewards(row: &RedeemCodeRow) -> Result<Vec<RewardEntry>, String> {
    if row.reward_kind.eq_ignore_ascii_case("coin") {
        return Ok(vec![RewardEntry::Coin {
            coin_type: row.coin_type.clone(),
            amount: row.amount as i32,
        }]);
    }
    if row.reward_payload.trim().is_empty() {
        return Err("兑换码礼包内容为空或已损坏，无法发放。".to_string());
    }
    let parsed = serde_json::from_str::<Vec<RewardEntry>>(&row.reward_payload)
        .map_err(|e| format!("解析兑换码奖励内容失败：{e}"))?;
    if parsed.is_empty() {
        return Err("兑换码礼包内容为空，无法发放。".to_string());
    }
    Ok(parsed)
}

pub fn parse_log_rewards(log: &RedeemLogRow) -> Result<Vec<RewardEntry>, String> {
    if log.reward_payload.trim().is_empty() {
        if matches!(log.coin_type.as_str(), "WCoinC" | "WCoinP" | "GoblinPoints") && log.amount != 0 {
            return Ok(vec![RewardEntry::Coin {
                coin_type: log.coin_type.clone(),
                amount: log.amount as i32,
            }]);
        }
        return Err("该记录缺少礼包奖励明细，无法安全自动补发，请人工核对。".to_string());
    }
    let parsed = serde_json::from_str::<Vec<RewardEntry>>(&log.reward_payload)
        .map_err(|e| format!("解析兑换记录奖励内容失败：{e}"))?;
    if parsed.is_empty() {
        return Err("该记录的礼包奖励明细为空，无法自动补发。".to_string());
    }
    Ok(parsed)
}

pub fn validate_reward_entries(
    entries: &[RewardEntry],
    catalog: &OpenMuCatalog,
) -> Result<(), String> {
    if entries.is_empty() {
        return Err("礼包内容不能为空，请至少添加 1 项奖励。".to_string());
    }
    if entries.len() > 24 {
        return Err("单个兑换码最多包含 24 条奖励项。".to_string());
    }
    let mut total_items: usize = 0;
    let mut total_zen: i64 = 0;
    for entry in entries {
        match entry {
            RewardEntry::Coin { coin_type, amount } => {
                if !matches!(coin_type.as_str(), "WCoinC" | "WCoinP" | "GoblinPoints") {
                    return Err(format!("不支持的商城币种：{coin_type}"));
                }
                if *amount <= 0 || *amount > 10_000_000 {
                    return Err("商城币数量必须在 1 ~ 10,000,000 之间。".to_string());
                }
            }
            RewardEntry::Zen { amount } => {
                if *amount <= 0 || *amount > 2_000_000_000 {
                    return Err("金币 (Zen) 数量必须在 1 ~ 2,000,000,000 之间。".to_string());
                }
                total_zen = total_zen.saturating_add(*amount as i64);
                if total_zen > 2_000_000_000 {
                    return Err("单个礼包内金币 (Zen) 总额不能超过 2,000,000,000 上限。".to_string());
                }
            }
            RewardEntry::Item {
                definition_id,
                quantity,
                level,
                option_level,
                socket_count,
                excellent_option_ids,
                harmony_option_id,
                ..
            } => {
                let qty = (*quantity).max(1) as usize;
                if qty > 20 {
                    return Err("单项道具数量不能超过 20。".to_string());
                }
                total_items += qty;
                if total_items > 40 {
                    return Err("单个兑换码包含的道具总件数不能超过 40 件。".to_string());
                }
                let def_id = Uuid::parse_str(definition_id)
                    .map_err(|_| format!("道具定义 ID 格式无效：{definition_id}"))?;
                if catalog.items.is_empty() {
                    return Err("尚未同步 OpenMU 服务端道具目录，请先在「道具目录与汉化」页点击同步。".to_string());
                }
                let Some(def) = catalog.get_item(def_id) else {
                    return Err(format!("服务端道具目录中未找到道具 ID：{definition_id}"));
                };
                if *level > def.max_item_level {
                    return Err(format!(
                        "道具强化等级 +{} 超过服务端允许上限 +{}。",
                        level, def.max_item_level
                    ));
                }
                if *option_level > 7 {
                    return Err("追加等级不能超过 7 (+28)。".to_string());
                }
                if *socket_count > def.max_sockets {
                    return Err(format!(
                        "镶嵌孔数 {} 超过该装备允许上限 {}。",
                        socket_count, def.max_sockets
                    ));
                }
                for exc_str in excellent_option_ids {
                    let eid = Uuid::parse_str(exc_str)
                        .map_err(|_| format!("无效的卓越词条 ID：{exc_str}"))?;
                    let Some(opt) = catalog.options_by_id.get(&eid) else {
                        return Err(format!("未找到卓越词条 ID：{exc_str}"));
                    };
                    if !def.option_def_ids.contains(&opt.option_def_id) {
                        return Err(format!("所选卓越词条不适用于该物品（{}）。", def.raw_name));
                    }
                }
                if let Some(ref h_str) = harmony_option_id {
                    let hid = Uuid::parse_str(h_str)
                        .map_err(|_| format!("无效的再生词条 ID：{h_str}"))?;
                    let Some(opt) = catalog.options_by_id.get(&hid) else {
                        return Err(format!("未找到再生词条 ID：{h_str}"));
                    };
                    if !def.option_def_ids.contains(&opt.option_def_id) {
                        return Err(format!("所选再生词条不适用于该物品（{}）。", def.raw_name));
                    }
                }
            }
        }
    }
    Ok(())
}

fn describe_reward_line(
    entry: &RewardEntry,
    catalog: &OpenMuCatalog,
    overrides: &HashMap<(String, String), String>,
) -> PreviewRewardLine {
    match entry {
        RewardEntry::Coin { coin_type, amount } => PreviewRewardLine {
            kind: "coin".to_string(),
            label_zh: coin_type_label(coin_type).to_string(),
            detail_zh: format!("+{}", format_number(*amount as i64)),
            tags: vec![coin_type.clone()],
            requires_character_inventory: false,
            footprint: None,
        },
        RewardEntry::Zen { amount } => PreviewRewardLine {
            kind: "zen".to_string(),
            label_zh: "金币 (Zen)".to_string(),
            detail_zh: format!("+{} Zen", format_number(*amount as i64)),
            tags: vec!["游戏内金币".to_string()],
            requires_character_inventory: false,
            footprint: None,
        },
        RewardEntry::Item {
            definition_id,
            group,
            number,
            name_en,
            level,
            has_skill,
            has_luck,
            option_level,
            excellent_option_ids,
            ancient_set_item_id,
            ancient_bonus_level,
            socket_count,
            harmony_option_id,
            harmony_level,
            has_guardian_option,
            expires_hours,
            quantity,
            ..
        } => {
            let def = Uuid::parse_str(definition_id)
                .ok()
                .and_then(|u| catalog.get_item(u))
                .or_else(|| catalog.get_item_by_gn(*group, *number));

            let (g, n, raw_name, bound_or_unstorable, footprint) = match def {
                Some(d) => (
                    d.group,
                    d.number,
                    d.raw_name.as_str(),
                    d.is_bound_to_character || !d.is_storable,
                    Some(format!("{}×{}", d.width, d.height)),
                ),
                None => (*group, *number, name_en.as_str(), false, None),
            };

            let base_zh = item_name_zh(Some(g), Some(n), raw_name, overrides);
            let qty = (*quantity).max(1);
            let mut label = base_zh;
            if *level > 0 {
                label.push_str(&format!(" +{level}"));
            }
            if qty > 1 {
                label.push_str(&format!(" ×{qty}"));
            }

            let mut tags = Vec::new();
            if *has_skill {
                tags.push("附带技能".to_string());
            }
            if *has_luck {
                tags.push("幸运".to_string());
            }
            if *option_level > 0 {
                tags.push(format!("追加+{}", (*option_level as u32) * 4));
            }
            for exc_str in excellent_option_ids {
                if let Ok(eid) = Uuid::parse_str(exc_str) {
                    if let Some(opt) = catalog.options_by_id.get(&eid) {
                        tags.push(format!("卓越·{}", OpenMuCatalog::format_option_zh(opt)));
                    } else {
                        tags.push("卓越属性".to_string());
                    }
                }
            }
            if let Some(ref set_str) = ancient_set_item_id {
                if let (Some(d), Ok(sid)) = (def, Uuid::parse_str(set_str)) {
                    if let Some(st) = d.ancient_sets.iter().find(|s| s.item_of_set_id == sid) {
                        let sname = ancient_set_zh(&st.set_name, overrides);
                        let bonus = if *ancient_bonus_level >= 10 { "+10" } else { "+5" };
                        tags.push(format!("套装·{sname}({bonus})"));
                    } else {
                        tags.push("远古套装".to_string());
                    }
                }
            }
            if let Some(ref harm_str) = harmony_option_id {
                if let Ok(hid) = Uuid::parse_str(harm_str) {
                    if let Some(opt) = catalog.options_by_id.get(&hid) {
                        tags.push(format!(
                            "再生·{}(Lv.{})",
                            OpenMuCatalog::format_option_zh(opt),
                            (*harmony_level).max(1)
                        ));
                    } else {
                        tags.push("再生强化".to_string());
                    }
                }
            }
            if *has_guardian_option {
                tags.push("380守护强化".to_string());
            }
            if *socket_count > 0 {
                tags.push(format!("{socket_count} 镶嵌孔"));
            }
            if let Some(h) = expires_hours.filter(|v| *v > 0) {
                tags.push(format!("限时 {h} 小时"));
            }
            if bound_or_unstorable {
                tags.push("仅限角色背包".to_string());
            }

            let detail_zh = if tags.is_empty() {
                "标准物品".to_string()
            } else {
                tags.join(" · ")
            };

            PreviewRewardLine {
                kind: "item".to_string(),
                label_zh: label,
                detail_zh,
                tags,
                requires_character_inventory: bound_or_unstorable,
                footprint,
            }
        }
    }
}

pub fn summarize_rewards_zh(
    entries: &[RewardEntry],
    catalog: &OpenMuCatalog,
    overrides: &HashMap<(String, String), String>,
) -> String {
    if entries.is_empty() {
        return "空礼包".to_string();
    }
    let parts: Vec<String> = entries
        .iter()
        .map(|entry| match entry {
            RewardEntry::Coin { coin_type, amount } => {
                format!("{} {}", format_number(*amount as i64), coin_type_label(coin_type))
            }
            RewardEntry::Zen { amount } => {
                format!("{} Zen", format_number(*amount as i64))
            }
            RewardEntry::Item { .. } => {
                let line = describe_reward_line(entry, catalog, overrides);
                line.label_zh
            }
        })
        .collect();
    parts.join(" + ")
}

pub fn classify_code_preview(
    code_text: &str,
    inspect: &CodeInspectResult,
    catalog: &OpenMuCatalog,
    overrides: &HashMap<(String, String), String>,
    now: DateTime<Utc>,
) -> PreviewCodeItem {
    let Some(ref row) = inspect.code else {
        return PreviewCodeItem {
            code: code_text.to_string(),
            status: "not_found".to_string(),
            status_label_zh: "不存在".to_string(),
            message: "兑换码不存在，请核对是否输入有误。".to_string(),
            note: String::new(),
            already_used_at_bj: None,
            expires_at_bj: None,
            remaining_uses: 0,
            rewards: vec![],
            summary_zh: String::new(),
            needs_pg_delivery: false,
            vault_allowed: true,
            vault_block_reason: None,
        };
    };

    let entries = match parse_code_rewards(row) {
        Ok(e) => e,
        Err(err) => {
            return PreviewCodeItem {
                code: row.code.clone(),
                status: "error".to_string(),
                status_label_zh: "配置异常".to_string(),
                message: err,
                note: row.note.clone(),
                already_used_at_bj: inspect.already_used_at.as_deref().map(format_utc_to_beijing),
                expires_at_bj: row.expires_at.as_deref().map(format_utc_to_beijing),
                remaining_uses: (row.max_uses - row.used_count).max(0),
                rewards: vec![],
                summary_zh: String::new(),
                needs_pg_delivery: false,
                vault_allowed: true,
                vault_block_reason: None,
            };
        }
    };
    let rewards: Vec<PreviewRewardLine> = entries
        .iter()
        .map(|e| describe_reward_line(e, catalog, overrides))
        .collect();
    let summary_zh = summarize_rewards_zh(&entries, catalog, overrides);
    let needs_pg_delivery = entries
        .iter()
        .any(|e| matches!(e, RewardEntry::Zen { .. } | RewardEntry::Item { .. }));
    let bound_item = rewards.iter().find(|r| r.requires_character_inventory);
    let vault_allowed = bound_item.is_none();
    let vault_block_reason = bound_item.map(|r| {
        format!(
            "包含角色绑定/不可存仓物品「{}」，仅支持发放至指定角色背包。",
            r.label_zh
        )
    });

    let expires_at_bj = row.expires_at.as_deref().map(format_utc_to_beijing);
    let already_used_at_bj = inspect.already_used_at.as_deref().map(format_utc_to_beijing);
    let remaining_uses = (row.max_uses - row.used_count).max(0);

    // 优先判断当前账号是否已兑换过该码，给出清晰的使用时间提示
    if row.per_account_once == 1 {
        if let Some(ref used_bj) = already_used_at_bj {
            return PreviewCodeItem {
                code: row.code.clone(),
                status: "already_used_by_me".to_string(),
                status_label_zh: "你已兑换过".to_string(),
                message: format!("当前账号已于 {used_bj} 兑换过该兑换码（每人限兑一次）。"),
                note: row.note.clone(),
                already_used_at_bj,
                expires_at_bj,
                remaining_uses,
                rewards,
                summary_zh,
                needs_pg_delivery,
                vault_allowed,
                vault_block_reason,
            };
        }
    }

    if row.enabled == 0 {
        return PreviewCodeItem {
            code: row.code.clone(),
            status: "disabled".to_string(),
            status_label_zh: "已禁用".to_string(),
            message: "该兑换码已被管理员禁用。".to_string(),
            note: row.note.clone(),
            already_used_at_bj,
            expires_at_bj,
            remaining_uses,
            rewards,
            summary_zh,
            needs_pg_delivery,
            vault_allowed,
            vault_block_reason,
        };
    }

    if let Some(ref exp_str) = row.expires_at {
        if let Ok(exp_dt) = DateTime::parse_from_rfc3339(exp_str) {
            if exp_dt.with_timezone(&Utc) <= now {
                return PreviewCodeItem {
                    code: row.code.clone(),
                    status: "expired".to_string(),
                    status_label_zh: "已过期".to_string(),
                    message: format!(
                        "该兑换码已于 {} 过期。",
                        expires_at_bj.as_deref().unwrap_or(exp_str)
                    ),
                    note: row.note.clone(),
                    already_used_at_bj,
                    expires_at_bj,
                    remaining_uses,
                    rewards,
                    summary_zh,
                    needs_pg_delivery,
                    vault_allowed,
                    vault_block_reason,
                };
            }
        }
    }

    if row.used_count >= row.max_uses {
        return PreviewCodeItem {
            code: row.code.clone(),
            status: "exhausted".to_string(),
            status_label_zh: "已被领完".to_string(),
            message: "该兑换码的可用次数已全部领完。".to_string(),
            note: row.note.clone(),
            already_used_at_bj,
            expires_at_bj,
            remaining_uses: 0,
            rewards,
            summary_zh,
            needs_pg_delivery,
            vault_allowed,
            vault_block_reason,
        };
    }

    PreviewCodeItem {
        code: row.code.clone(),
        status: "valid".to_string(),
        status_label_zh: "可兑换".to_string(),
        message: "校验通过，确认后立即发放。".to_string(),
        note: row.note.clone(),
        already_used_at_bj,
        expires_at_bj,
        remaining_uses,
        rewards,
        summary_zh,
        needs_pg_delivery,
        vault_allowed,
        vault_block_reason,
    }
}

pub fn build_pg_item_specs(
    entries: &[RewardEntry],
    catalog: &OpenMuCatalog,
    overrides: &HashMap<(String, String), String>,
) -> Result<(i64, Vec<PgNewItemSpec>), String> {
    let mut total_zen: i64 = 0;
    let mut specs = Vec::new();

    for entry in entries {
        match entry {
            RewardEntry::Coin { .. } => {}
            RewardEntry::Zen { amount } => {
                if *amount > 0 {
                    total_zen = total_zen.saturating_add(*amount as i64);
                }
            }
            RewardEntry::Item {
                definition_id,
                group,
                number,
                name_en,
                level,
                durability,
                has_skill,
                has_luck,
                option_level,
                excellent_option_ids,
                ancient_set_item_id,
                ancient_bonus_level,
                socket_count,
                harmony_option_id,
                harmony_level,
                has_guardian_option,
                expires_hours,
                quantity,
            } => {
                let def = Uuid::parse_str(definition_id)
                    .ok()
                    .and_then(|u| catalog.get_item(u))
                    .or_else(|| catalog.get_item_by_gn(*group, *number))
                    .ok_or_else(|| {
                        format!(
                            "服务端目录未找到道具「{}」，请联系管理员刷新道具目录。",
                            item_name_zh(Some(*group), Some(*number), name_en, overrides)
                        )
                    })?;

                let label_zh = item_name_zh(Some(def.group), Some(def.number), &def.raw_name, overrides);
                let exc_uuids: Vec<Uuid> = excellent_option_ids
                    .iter()
                    .filter_map(|s| Uuid::parse_str(s).ok())
                    .collect();
                let ancient_uuid = ancient_set_item_id
                    .as_deref()
                    .and_then(|s| Uuid::parse_str(s).ok());
                let harmony_uuid = harmony_option_id
                    .as_deref()
                    .and_then(|s| Uuid::parse_str(s).ok());

                let qty = (*quantity).clamp(1, 20);
                for _ in 0..qty {
                    specs.push(PgNewItemSpec {
                        definition_id: def.id,
                        label_zh: label_zh.clone(),
                        level: *level,
                        durability: *durability,
                        has_skill: *has_skill,
                        has_luck: *has_luck,
                        option_level: *option_level,
                        excellent_option_ids: exc_uuids.clone(),
                        ancient_set_item_id: ancient_uuid,
                        ancient_bonus_level: *ancient_bonus_level,
                        socket_count: *socket_count,
                        harmony_option_id: harmony_uuid,
                        harmony_level: *harmony_level,
                        has_guardian_option: *has_guardian_option,
                        expires_hours: *expires_hours,
                    });
                }
            }
        }
    }

    Ok((total_zen, specs))
}

pub fn merge_coin_progress(
    entries: &[RewardEntry],
    base_reference: &str,
    existing_json: &str,
) -> Vec<CoinGrantProgress> {
    let existing: Vec<CoinGrantProgress> = if existing_json.trim().is_empty() {
        vec![]
    } else {
        serde_json::from_str(existing_json).unwrap_or_default()
    };
    let existing_by_idx: HashMap<usize, CoinGrantProgress> = existing
        .into_iter()
        .map(|p| (p.index, p))
        .collect();

    let coin_entries: Vec<(&str, i32)> = entries
        .iter()
        .filter_map(|e| match e {
            RewardEntry::Coin { coin_type, amount } if *amount > 0 => {
                Some((coin_type.as_str(), *amount))
            }
            _ => None,
        })
        .collect();

    let is_single_legacy = coin_entries.len() == 1 && entries.len() == 1;

    coin_entries
        .into_iter()
        .enumerate()
        .map(|(idx, (coin_type, amount))| {
            if let Some(prev) = existing_by_idx.get(&idx) {
                return prev.clone();
            }
            let reference = if is_single_legacy {
                base_reference.to_string()
            } else {
                format!("{base_reference}-c{idx}")
            };
            CoinGrantProgress {
                index: idx,
                coin_type: coin_type.to_string(),
                amount,
                reference,
                status: "pending".to_string(),
                grant_id: None,
                error: None,
            }
        })
        .collect()
}

pub fn build_retry_plan(
    log: &RedeemLogRow,
    entries: &[RewardEntry],
) -> (bool, Vec<CoinGrantProgress>) {
    let has_pg = entries
        .iter()
        .any(|e| matches!(e, RewardEntry::Zen { .. } | RewardEntry::Item { .. }));
    let needs_pg_retry = has_pg && log.items_delivered == 0;
    let coin_plan = merge_coin_progress(entries, &log.reference, &log.coin_progress_json);
    (needs_pg_retry, coin_plan)
}

pub fn format_delivery_target_tag(target: Option<&DeliveryTarget>) -> String {
    match target {
        None => "商城账号".to_string(),
        Some(DeliveryTarget::Vault) => "公共仓库".to_string(),
        Some(DeliveryTarget::Character { id, name }) => format!("角色背包:{name}({id})"),
    }
}

pub fn parse_delivery_target_tag(tag: &str) -> Option<DeliveryTarget> {
    let t = tag.trim();
    if t.is_empty() || t == "商城账号" {
        return None;
    }
    if t == "公共仓库" || t.eq_ignore_ascii_case("vault") {
        return Some(DeliveryTarget::Vault);
    }
    if let Some(rest) = t.strip_prefix("角色背包:") {
        if let (Some(lp), Some(rp)) = (rest.rfind('('), rest.rfind(')')) {
            if rp > lp {
                let name = rest[..lp].trim().to_string();
                if let Ok(id) = Uuid::parse_str(rest[lp + 1..rp].trim()) {
                    return Some(DeliveryTarget::Character { id, name });
                }
            }
        }
    }
    None
}

pub async fn preview_batch_codes(
    deps: RedeemDeps<'_>,
    login_name: &str,
    raw_input: &str,
) -> BatchPreviewResponse {
    let (codes, duplicate_codes, truncated_count) =
        parse_batch_codes_with_truncation(raw_input, MAX_BATCH_CODES);
    if codes.is_empty() {
        return BatchPreviewResponse {
            ok: false,
            message: Some("请先输入至少 1 个兑换码。".to_string()),
            items: vec![],
            duplicate_codes,
            truncated_count,
            valid_count: 0,
            needs_delivery_target: false,
            vault_allowed: true,
            vault_block_reason: None,
            account_online: None,
            pg_available: deps.pg.is_some(),
            characters: vec![],
            total_goblin_points: 0,
            total_zen: 0,
            total_item_count: 0,
        };
    }

    let overrides = deps.db.load_i18n_override_map().await.unwrap_or_default();
    let now = Utc::now();
    let mut items = Vec::with_capacity(codes.len());
    let mut valid_count = 0usize;
    let mut needs_delivery_target = false;
    let mut vault_allowed = true;
    let mut vault_block_reason: Option<String> = None;
    let mut total_goblin_points: i64 = 0;
    let mut total_zen: i64 = 0;
    let mut total_item_count: usize = 0;

    for code in &codes {
        let inspect = match deps.db.inspect_code_for_account(code, login_name).await {
            Ok(res) => res,
            Err(e) => {
                items.push(PreviewCodeItem {
                    code: code.clone(),
                    status: "error".to_string(),
                    status_label_zh: "校验失败".to_string(),
                    message: format!("读取兑换码失败：{e}"),
                    note: String::new(),
                    already_used_at_bj: None,
                    expires_at_bj: None,
                    remaining_uses: 0,
                    rewards: vec![],
                    summary_zh: String::new(),
                    needs_pg_delivery: false,
                    vault_allowed: true,
                    vault_block_reason: None,
                });
                continue;
            }
        };

        let preview = classify_code_preview(code, &inspect, deps.catalog, &overrides, now);
        if preview.status == "valid" {
            valid_count += 1;
            if preview.needs_pg_delivery {
                needs_delivery_target = true;
            }
            if !preview.vault_allowed {
                vault_allowed = false;
                if vault_block_reason.is_none() {
                    vault_block_reason = preview.vault_block_reason.clone();
                }
            }
            if let Some(ref row) = inspect.code {
                if let Ok(entries) = parse_code_rewards(row) {
                    for e in &entries {
                        match e {
                            RewardEntry::Zen { amount } => {
                                total_zen = total_zen.saturating_add((*amount).max(0) as i64);
                            }
                            RewardEntry::Item { quantity, .. } => {
                                total_item_count += (*quantity).max(1) as usize;
                            }
                            RewardEntry::Coin { coin_type, amount } => {
                                if coin_type == "GoblinPoints" {
                                    total_goblin_points = total_goblin_points.saturating_add((*amount).max(0) as i64);
                                }
                            }
                        }
                    }
                }
            }
        }
        items.push(preview);
    }

    let mut characters = Vec::new();
    let mut account_online = None;
    if needs_delivery_target {
        if let Some(pg) = deps.pg {
            if let Ok(chars) = pg.list_account_characters_for_player(login_name).await {
                characters = chars
                    .into_iter()
                    .map(|c| PreviewCharOption {
                        id: c.id.to_string(),
                        name: c.name,
                        class_zh: class_name_zh(&c.class_name).to_string(),
                        level: c.level,
                        resets: c.resets,
                    })
                    .collect();
            }
        }
        if deps.openmu.has_operator_key() {
            account_online = deps.openmu.is_account_online(login_name).await.ok();
        }
    }

    BatchPreviewResponse {
        ok: true,
        message: None,
        items,
        duplicate_codes,
        truncated_count,
        valid_count,
        needs_delivery_target,
        vault_allowed,
        vault_block_reason,
        account_online,
        pg_available: deps.pg.is_some(),
        characters,
        total_goblin_points,
        total_zen,
        total_item_count,
    }
}

pub async fn confirm_batch_codes(
    deps: RedeemDeps<'_>,
    login_name: &str,
    raw_codes: &[String],
    target: Option<DeliveryTarget>,
) -> BatchConfirmResponse {
    let joined = raw_codes.join("\n");
    let (codes, _) = parse_batch_codes(&joined, MAX_BATCH_CODES);
    if codes.is_empty() {
        return BatchConfirmResponse {
            ok: false,
            message: "未提供有效的兑换码。".to_string(),
            succeeded_count: 0,
            failed_count: 0,
            uncertain_count: 0,
            results: vec![],
        };
    }

    let overrides = deps.db.load_i18n_override_map().await.unwrap_or_default();
    let now = Utc::now();

    // 1. 先只读检查所有待兑换码，汇总所有需要写 PG 的道具与 Zen
    struct PreparedCode {
        code: String,
        entries: Vec<RewardEntry>,
        summary_zh: String,
        payload_json: String,
        zen: i64,
        pg_items: Vec<PgNewItemSpec>,
    }

    let mut prepared: Vec<PreparedCode> = Vec::new();
    let mut results: Vec<ConfirmCodeResult> = Vec::new();
    let mut combined_zen: i64 = 0;
    let mut combined_items: Vec<PgNewItemSpec> = Vec::new();

    for code in &codes {
        let inspect = match deps.db.inspect_code_for_account(code, login_name).await {
            Ok(i) => i,
            Err(e) => {
                results.push(ConfirmCodeResult {
                    code: code.clone(),
                    ok: false,
                    status: "failed".to_string(),
                    message: format!("读取兑换码失败：{e}"),
                    summary_zh: String::new(),
                    delivery_target: String::new(),
                });
                continue;
            }
        };
        let preview = classify_code_preview(code, &inspect, deps.catalog, &overrides, now);
        if preview.status != "valid" {
            results.push(ConfirmCodeResult {
                code: preview.code,
                ok: false,
                status: preview.status,
                message: preview.message,
                summary_zh: preview.summary_zh,
                delivery_target: String::new(),
            });
            continue;
        }
        let row = inspect.code.expect("valid code must exist");
        let entries = match parse_code_rewards(&row) {
            Ok(e) => e,
            Err(e) => {
                results.push(ConfirmCodeResult {
                    code: row.code,
                    ok: false,
                    status: "failed".to_string(),
                    message: e,
                    summary_zh: preview.summary_zh,
                    delivery_target: String::new(),
                });
                continue;
            }
        };
        let (zen, pg_items) = match build_pg_item_specs(&entries, deps.catalog, &overrides) {
            Ok(v) => v,
            Err(e) => {
                results.push(ConfirmCodeResult {
                    code: row.code,
                    ok: false,
                    status: "failed".to_string(),
                    message: e,
                    summary_zh: preview.summary_zh,
                    delivery_target: String::new(),
                });
                continue;
            }
        };
        combined_zen = combined_zen.saturating_add(zen);
        combined_items.extend(pg_items.iter().cloned());
        let payload_json = serde_json::to_string(&entries).unwrap_or_default();
        prepared.push(PreparedCode {
            code: row.code,
            entries,
            summary_zh: preview.summary_zh,
            payload_json,
            zen,
            pg_items,
        });
    }

    if prepared.is_empty() {
        let failed_count = results.len();
        return BatchConfirmResponse {
            ok: false,
            message: "没有可立即兑换的有效兑换码，请查看各条状态说明。".to_string(),
            succeeded_count: 0,
            failed_count,
            uncertain_count: 0,
            results,
        };
    }

    let needs_pg = combined_zen > 0 || !combined_items.is_empty();
    let mut resolved_target_label = "商城账号".to_string();

    // 2. 只要包含游戏内道具或 Zen，必须在预占任何兑换码库存前完成离线检查 + 合并 2D 碰撞预检（零吞码）
    if needs_pg {
        let Some(pg) = deps.pg else {
            return BatchConfirmResponse {
                ok: false,
                message: "服务器未启用游戏数据库直连（OPENMU_PG_URL），暂无法发放游戏内道具或金币；本次未消耗任何兑换码。".to_string(),
                succeeded_count: 0,
                failed_count: prepared.len() + results.len(),
                uncertain_count: 0,
                results,
            };
        };
        let Some(ref tgt) = target else {
            return BatchConfirmResponse {
                ok: false,
                message: "本次兑换包含游戏内道具或金币，请先选择发放至「公共仓库」或「指定角色背包」；本次未消耗任何兑换码。".to_string(),
                succeeded_count: 0,
                failed_count: prepared.len() + results.len(),
                uncertain_count: 0,
                results,
            };
        };
        if deps.openmu.has_operator_key() {
            match deps.openmu.is_account_online(login_name).await {
                Ok(true) => {
                    return BatchConfirmResponse {
                        ok: false,
                        message: "检测到你的游戏账号当前处于在线状态，为防止仓库/背包数据被回档覆盖，请先退出游戏角色后再点击确认兑换（本次未消耗任何兑换码）。".to_string(),
                        succeeded_count: 0,
                        failed_count: prepared.len() + results.len(),
                        uncertain_count: 0,
                        results,
                    };
                }
                Ok(false) => {}
                Err(e) => {
                    return BatchConfirmResponse {
                        ok: false,
                        message: format!("无法确认游戏账号离线状态（OpenMU 运维接口通信异常：{e}），为防仓库/背包回档已中止兑换（本次未消耗任何兑换码）。"),
                        succeeded_count: 0,
                        failed_count: prepared.len() + results.len(),
                        uncertain_count: 0,
                        results,
                    };
                }
            }
        }
        match pg
            .precheck_delivery_pg(login_name, tgt, combined_zen, &combined_items, deps.catalog)
            .await
        {
            Ok(lbl) => resolved_target_label = lbl,
            Err(err) => {
                return BatchConfirmResponse {
                    ok: false,
                    message: format!("发放预检未通过：{err}（本次未消耗任何兑换码）。"),
                    succeeded_count: 0,
                    failed_count: prepared.len() + results.len(),
                    uncertain_count: 0,
                    results,
                };
            }
        }
    }

    let delivery_tag = if needs_pg {
        format_delivery_target_tag(target.as_ref())
    } else {
        "商城账号".to_string()
    };

    // 3. 逐码原子预占与发放（单码隔离，互不连坐）
    let mut succeeded_count = 0usize;
    let mut failed_count = results.len();
    let mut uncertain_count = 0usize;

    for item in prepared {
        let code_needs_pg = item.zen > 0 || !item.pg_items.is_empty();
        let code_target_tag = if code_needs_pg {
            delivery_tag.clone()
        } else {
            "商城账号".to_string()
        };
        let code_target_display = if code_needs_pg {
            resolved_target_label.clone()
        } else {
            "商城账号".to_string()
        };

        let resv = match deps
            .db
            .reserve_redeem_v2(
                &item.code,
                login_name,
                &code_target_tag,
                &item.summary_zh,
                &item.payload_json,
            )
            .await
        {
            Ok(r) => r,
            Err(err) => {
                failed_count += 1;
                let msg = match err {
                    RedeemReserveError::NotFound => "兑换码不存在。".to_string(),
                    RedeemReserveError::Disabled => "该兑换码已被禁用。".to_string(),
                    RedeemReserveError::Expired => "该兑换码已过期。".to_string(),
                    RedeemReserveError::Exhausted => "该兑换码已被领完。".to_string(),
                    RedeemReserveError::AlreadyUsedByAccount => "当前账号已兑换过该码。".to_string(),
                    RedeemReserveError::Db(e) => format!("预占兑换码失败：{e}"),
                };
                results.push(ConfirmCodeResult {
                    code: item.code,
                    ok: false,
                    status: "failed".to_string(),
                    message: msg,
                    summary_zh: item.summary_zh,
                    delivery_target: code_target_display,
                });
                continue;
            }
        };

        // 3a. 游戏内道具与 Zen 写入 PostgreSQL
        let mut items_ok = false;
        if code_needs_pg {
            let pg = deps.pg.expect("checked above");
            let tgt = target.as_ref().expect("checked above");
            match pg
                .deliver_bundle_pg(
                    login_name,
                    tgt,
                    item.zen.min(i32::MAX as i64) as i32,
                    &item.pg_items,
                    deps.catalog,
                )
                .await
            {
                Ok(_) => {
                    items_ok = true;
                    if let Err(db_err) = deps.db.mark_redeem_items_delivered(resv.log_id).await {
                        let msg = format!("游戏内道具已写入，但记录状态保存失败（请勿重试以免重复发道具）：{db_err}");
                        let _ = deps.db.mark_redeem_uncertain(resv.log_id, &msg).await;
                        uncertain_count += 1;
                        results.push(ConfirmCodeResult {
                            code: item.code,
                            ok: false,
                            status: "uncertain".to_string(),
                            message: msg,
                            summary_zh: item.summary_zh,
                            delivery_target: code_target_display,
                        });
                        continue;
                    }
                }
                Err(err) => {
                    let _ = deps
                        .db
                        .rollback_redeem_failed(resv.log_id, Some(resv.code_id), &err)
                        .await;
                    failed_count += 1;
                    results.push(ConfirmCodeResult {
                        code: item.code,
                        ok: false,
                        status: "failed".to_string(),
                        message: format!("道具/金币写入失败（已退还兑换码次数）：{err}"),
                        summary_zh: item.summary_zh,
                        delivery_target: code_target_display,
                    });
                    continue;
                }
            }
        }

        // 3b. 商城币逐项幂等发放并持久化子项进度
        let mut coin_progress = merge_coin_progress(&item.entries, &resv.reference, "");
        let mut any_coin_succeeded = false;
        let mut any_uncertain = false;
        let mut first_error: Option<String> = None;
        let mut last_grant_id: Option<String> = None;

        for idx in 0..coin_progress.len() {
            let reason = if resv.note.trim().is_empty() {
                format!("兑换码 {}", resv.code_text)
            } else {
                format!("兑换码 {} ({})", resv.code_text, resv.note)
            };
            let (ct, amt, ref_id) = (
                coin_progress[idx].coin_type.clone(),
                coin_progress[idx].amount,
                coin_progress[idx].reference.clone(),
            );
            match deps
                .openmu
                .grant_coins(login_name, &ct, amt, &reason, &ref_id)
                .await
            {
                GrantOutcome::Granted(gid) | GrantOutcome::AlreadyGranted(gid) => {
                    coin_progress[idx].status = "succeeded".to_string();
                    coin_progress[idx].grant_id = gid.clone();
                    coin_progress[idx].error = None;
                    any_coin_succeeded = true;
                    if gid.is_some() {
                        last_grant_id = gid;
                    }
                }
                GrantOutcome::Rejected(msg) => {
                    coin_progress[idx].status = "rejected".to_string();
                    coin_progress[idx].error = Some(msg.clone());
                    if first_error.is_none() {
                        first_error = Some(msg);
                    }
                }
                GrantOutcome::Uncertain(msg) => {
                    coin_progress[idx].status = "uncertain".to_string();
                    coin_progress[idx].error = Some(msg.clone());
                    any_uncertain = true;
                    if first_error.is_none() {
                        first_error = Some(msg);
                    }
                }
            }
            if let Ok(json) = serde_json::to_string(&coin_progress) {
                if let Err(db_err) = deps.db.update_redeem_coin_progress(resv.log_id, &json).await {
                    any_uncertain = true;
                    if first_error.is_none() {
                        first_error = Some(format!("写入发币进度失败：{db_err}"));
                    }
                }
            }
        }

        let all_coins_ok = coin_progress.iter().all(|c| c.status == "succeeded");
        if all_coins_ok {
            let _ = deps
                .db
                .mark_redeem_succeeded(resv.log_id, last_grant_id.as_deref())
                .await;
            succeeded_count += 1;
            results.push(ConfirmCodeResult {
                code: item.code,
                ok: true,
                status: "succeeded".to_string(),
                message: format!("兑换成功！奖励已发放至「{code_target_display}」。"),
                summary_zh: item.summary_zh,
                delivery_target: code_target_display,
            });
        } else if !items_ok && !any_coin_succeeded && !any_uncertain {
            let err_msg = first_error.unwrap_or_else(|| "商城币发放被服务端拒绝。".to_string());
            let _ = deps
                .db
                .rollback_redeem_failed(resv.log_id, Some(resv.code_id), &err_msg)
                .await;
            failed_count += 1;
            results.push(ConfirmCodeResult {
                code: item.code,
                ok: false,
                status: "failed".to_string(),
                message: format!("兑换失败（已自动退还该码次数）：{err_msg}"),
                summary_zh: item.summary_zh,
                delivery_target: code_target_display,
            });
        } else {
            let err_msg = first_error
                .unwrap_or_else(|| "部分商城币发放状态未知，等待管理员后台安全补发。".to_string());
            let _ = deps.db.mark_redeem_uncertain(resv.log_id, &err_msg).await;
            uncertain_count += 1;
            results.push(ConfirmCodeResult {
                code: item.code,
                ok: false,
                status: "uncertain".to_string(),
                message: format!(
                    "已锁定记录，{}请联系管理员在后台点击「幂等重试」安全补齐剩余部分（不会重复发放道具）。",
                    if items_ok { "游戏内道具已发放，但商城币部分超时：" } else { "商城币请求超时：" }
                ),
                summary_zh: item.summary_zh,
                delivery_target: code_target_display,
            });
        }
    }

    let ok = succeeded_count > 0 && failed_count == 0 && uncertain_count == 0;
    let message = if ok {
        format!("全部 {succeeded_count} 个兑换码均已成功发放！")
    } else {
        format!(
            "批量兑换完成：成功 {succeeded_count} 个，失败 {failed_count} 个，待补发 {uncertain_count} 个。"
        )
    };

    BatchConfirmResponse {
        ok,
        message,
        succeeded_count,
        failed_count,
        uncertain_count,
        results,
    }
}

/// 管理员后台安全幂等补发：绝不重复发放已写入的道具/Zen，也绝不重复调用已成功的商城币子项。
pub async fn retry_redeem_log_idempotent(
    deps: RedeemDeps<'_>,
    log: &RedeemLogRow,
) -> Result<String, String> {
    if log.status == "succeeded" {
        return Ok("该记录此前已成功发放，无需重试。".to_string());
    }
    let overrides = deps.db.load_i18n_override_map().await.unwrap_or_default();
    let entries = parse_log_rewards(log)?;
    let (needs_pg_retry, mut coin_plan) = build_retry_plan(log, &entries);

    if needs_pg_retry {
        let pg = deps
            .pg
            .ok_or_else(|| "未配置 OPENMU_PG_URL，无法补发游戏内道具/金币。".to_string())?;
        let target = parse_delivery_target_tag(&log.delivery_target)
            .unwrap_or(DeliveryTarget::Vault);
        if deps.openmu.has_operator_key() {
            match deps.openmu.is_account_online(&log.login_name).await {
                Ok(true) => {
                    return Err("目标玩家当前在线，请先踢下线或待其离线后再补发游戏内道具。".to_string());
                }
                Ok(false) => {}
                Err(e) => {
                    return Err(format!("无法确认玩家离线状态（Operator 接口异常：{e}），为防回档已中止补发。"));
                }
            }
        }
        let (zen, specs) = build_pg_item_specs(&entries, deps.catalog, &overrides)?;
        pg.deliver_bundle_pg(
            &log.login_name,
            &target,
            zen.min(i32::MAX as i64) as i32,
            &specs,
            deps.catalog,
        )
        .await?;
        deps.db.mark_redeem_items_delivered(log.id).await?;
    }

    let mut last_grant_id = log.grant_id.clone();
    let mut errors = Vec::new();
    for idx in 0..coin_plan.len() {
        if coin_plan[idx].status == "succeeded" {
            continue;
        }
        let reason = format!("管理员补发 {}", log.code_text);
        let (ct, amt, ref_id) = (
            coin_plan[idx].coin_type.clone(),
            coin_plan[idx].amount,
            coin_plan[idx].reference.clone(),
        );
        match deps
            .openmu
            .grant_coins(&log.login_name, &ct, amt, &reason, &ref_id)
            .await
        {
            GrantOutcome::Granted(gid) | GrantOutcome::AlreadyGranted(gid) => {
                coin_plan[idx].status = "succeeded".to_string();
                coin_plan[idx].grant_id = gid.clone();
                coin_plan[idx].error = None;
                if gid.is_some() {
                    last_grant_id = gid;
                }
            }
            GrantOutcome::Rejected(msg) => {
                coin_plan[idx].status = "rejected".to_string();
                coin_plan[idx].error = Some(msg.clone());
                errors.push(msg);
            }
            GrantOutcome::Uncertain(msg) => {
                coin_plan[idx].status = "uncertain".to_string();
                coin_plan[idx].error = Some(msg.clone());
                errors.push(msg);
            }
        }
        if let Ok(json) = serde_json::to_string(&coin_plan) {
            let _ = deps.db.update_redeem_coin_progress(log.id, &json).await;
        }
    }

    if coin_plan.iter().all(|c| c.status == "succeeded") {
        deps.db
            .mark_redeem_succeeded(log.id, last_grant_id.as_deref())
            .await?;
        Ok("补发成功，全部奖励已到账。".to_string())
    } else {
        let joined_err = errors.join("；");
        let _ = deps.db.mark_redeem_uncertain(log.id, &joined_err).await;
        Err(format!("部分子项仍未成功：{joined_err}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{CatalogItemDef, OpenMuCatalog};

    fn sample_catalog() -> (OpenMuCatalog, Uuid, Uuid) {
        let bless_id = Uuid::new_v4();
        let bound_ring_id = Uuid::new_v4();
        let mut cat = OpenMuCatalog::default();
        cat.items.push(CatalogItemDef {
            id: bless_id,
            group: 14,
            number: 13,
            raw_name: "Jewel of Bless".to_string(),
            width: 1,
            height: 1,
            durability: 1,
            max_item_level: 0,
            max_sockets: 0,
            has_skill: false,
            is_active: true,
            is_bound_to_character: false,
            is_storable: true,
            drop_level: 25,
            option_def_ids: vec![],
            ancient_sets: vec![],
            req_level: 0,
            req_strength: 0,
            req_agility: 0,
            req_vitality: 0,
            req_energy: 0,
            req_leadership: 0,
        });
        cat.items.push(CatalogItemDef {
            id: bound_ring_id,
            group: 13,
            number: 80,
            raw_name: "Bound Starter Ring".to_string(),
            width: 1,
            height: 1,
            durability: 100,
            max_item_level: 0,
            max_sockets: 0,
            has_skill: false,
            is_active: true,
            is_bound_to_character: true,
            is_storable: false,
            drop_level: 1,
            option_def_ids: vec![],
            ancient_sets: vec![],
            req_level: 0,
            req_strength: 0,
            req_agility: 0,
            req_vitality: 0,
            req_energy: 0,
            req_leadership: 0,
        });
        cat.rebuild_indexes();
        (cat, bless_id, bound_ring_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn make_code_row(
        code: &str,
        enabled: i64,
        used_count: i64,
        max_uses: i64,
        per_account_once: i64,
        expires_at: Option<&str>,
        reward_kind: &str,
        reward_payload: &str,
    ) -> RedeemCodeRow {
        RedeemCodeRow {
            id: 1,
            code: code.to_string(),
            coin_type: "WCoinC".to_string(),
            amount: 500,
            reward_kind: reward_kind.to_string(),
            reward_payload: reward_payload.to_string(),
            template_id: None,
            max_uses,
            used_count,
            per_account_once,
            note: "开服礼包".to_string(),
            enabled,
            expires_at: expires_at.map(str::to_string),
            created_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn parse_batch_codes_splits_dedups_uppercases_and_caps_at_20() {
        let mut raw = String::from(" mu-0001 , mu-0002;MU-0001\nmu-0003，mu-0002 ");
        for i in 4..=25 {
            raw.push_str(&format!("\nmu-{i:04}"));
        }
        let (unique, dups) = parse_batch_codes(&raw, MAX_BATCH_CODES);
        assert_eq!(unique.len(), 20);
        assert_eq!(unique[0], "MU-0001");
        assert_eq!(unique[1], "MU-0002");
        assert_eq!(unique[2], "MU-0003");
        assert_eq!(dups, vec!["MU-0001".to_string(), "MU-0002".to_string()]);
    }

    #[test]
    fn preview_classifies_valid_already_used_with_timestamp_expired_disabled_not_found_and_duplicate() {
        let (cat, _, _) = sample_catalog();
        let overrides = HashMap::new();
        let now = DateTime::parse_from_rfc3339("2026-06-01T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);

        let nf = classify_code_preview(
            "NO-SUCH",
            &CodeInspectResult {
                code: None,
                already_used_at: None,
            },
            &cat,
            &overrides,
            now,
        );
        assert_eq!(nf.status, "not_found");

        let used_row = make_code_row("USED-1", 1, 1, 10, 1, None, "coin", "");
        let used = classify_code_preview(
            "USED-1",
            &CodeInspectResult {
                code: Some(used_row),
                already_used_at: Some("2026-06-01T01:30:00Z".to_string()),
            },
            &cat,
            &overrides,
            now,
        );
        assert_eq!(used.status, "already_used_by_me");
        assert!(used.already_used_at_bj.as_deref().unwrap().contains("2026-06-01 09:30"));

        let dis_row = make_code_row("DIS-1", 0, 0, 10, 1, None, "coin", "");
        let dis = classify_code_preview(
            "DIS-1",
            &CodeInspectResult {
                code: Some(dis_row),
                already_used_at: None,
            },
            &cat,
            &overrides,
            now,
        );
        assert_eq!(dis.status, "disabled");

        let exp_row = make_code_row("EXP-1", 1, 0, 10, 1, Some("2026-05-31T00:00:00Z"), "coin", "");
        let exp = classify_code_preview(
            "EXP-1",
            &CodeInspectResult {
                code: Some(exp_row),
                already_used_at: None,
            },
            &cat,
            &overrides,
            now,
        );
        assert_eq!(exp.status, "expired");

        let exh_row = make_code_row("EXH-1", 1, 5, 5, 1, None, "coin", "");
        let exh = classify_code_preview(
            "EXH-1",
            &CodeInspectResult {
                code: Some(exh_row),
                already_used_at: None,
            },
            &cat,
            &overrides,
            now,
        );
        assert_eq!(exh.status, "exhausted");

        let ok_row = make_code_row("OK-1", 1, 2, 10, 1, Some("2026-07-01T00:00:00Z"), "coin", "");
        let ok = classify_code_preview(
            "OK-1",
            &CodeInspectResult {
                code: Some(ok_row),
                already_used_at: None,
            },
            &cat,
            &overrides,
            now,
        );
        assert_eq!(ok.status, "valid");
        assert_eq!(ok.remaining_uses, 8);
    }

    #[test]
    fn preview_forbids_vault_when_any_item_is_bound_or_non_storable() {
        let (cat, bless_id, bound_id) = sample_catalog();
        let overrides = HashMap::new();
        let now = Utc::now();

        let payload = serde_json::to_string(&vec![
            RewardEntry::Item {
                definition_id: bless_id.to_string(),
                group: 14,
                number: 13,
                name_en: "Jewel of Bless".to_string(),
                level: 0,
                durability: None,
                has_skill: false,
                has_luck: false,
                option_level: 0,
                excellent_option_ids: vec![],
                ancient_set_item_id: None,
                ancient_bonus_level: 0,
                socket_count: 0,
                harmony_option_id: None,
                harmony_level: 0,
                has_guardian_option: false,
                expires_hours: None,
                quantity: 2,
            },
            RewardEntry::Item {
                definition_id: bound_id.to_string(),
                group: 13,
                number: 80,
                name_en: "Bound Starter Ring".to_string(),
                level: 0,
                durability: None,
                has_skill: false,
                has_luck: false,
                option_level: 0,
                excellent_option_ids: vec![],
                ancient_set_item_id: None,
                ancient_bonus_level: 0,
                socket_count: 0,
                harmony_option_id: None,
                harmony_level: 0,
                has_guardian_option: false,
                expires_hours: None,
                quantity: 1,
            },
        ])
        .unwrap();

        let row = make_code_row("BOUND-1", 1, 0, 10, 1, None, "bundle", &payload);
        let preview = classify_code_preview(
            "BOUND-1",
            &CodeInspectResult {
                code: Some(row),
                already_used_at: None,
            },
            &cat,
            &overrides,
            now,
        );
        assert_eq!(preview.status, "valid");
        assert!(preview.needs_pg_delivery);
        assert!(!preview.vault_allowed);
        assert!(preview.vault_block_reason.is_some());
    }

    #[test]
    fn coin_progress_tracking_skips_already_succeeded_entries_on_retry_and_never_redelivers_items() {
        let entries = vec![
            RewardEntry::Zen { amount: 1_000_000 },
            RewardEntry::Coin {
                coin_type: "WCoinC".to_string(),
                amount: 100,
            },
            RewardEntry::Coin {
                coin_type: "GoblinPoints".to_string(),
                amount: 50,
            },
        ];
        let existing = serde_json::to_string(&vec![
            CoinGrantProgress {
                index: 0,
                coin_type: "WCoinC".to_string(),
                amount: 100,
                reference: "portal-abc-c0".to_string(),
                status: "succeeded".to_string(),
                grant_id: Some("g-1".to_string()),
                error: None,
            },
            CoinGrantProgress {
                index: 1,
                coin_type: "GoblinPoints".to_string(),
                amount: 50,
                reference: "portal-abc-c1".to_string(),
                status: "uncertain".to_string(),
                grant_id: None,
                error: Some("timeout".to_string()),
            },
        ])
        .unwrap();

        let log = RedeemLogRow {
            id: 9,
            code_id: Some(1),
            code_text: "BUNDLE-1".to_string(),
            login_name: "hero".to_string(),
            coin_type: "Bundle".to_string(),
            amount: 0,
            reward_summary: "test".to_string(),
            reward_payload: serde_json::to_string(&entries).unwrap(),
            delivery_target: "公共仓库".to_string(),
            items_delivered: 1,
            coin_progress_json: existing,
            reference: "portal-abc".to_string(),
            grant_id: None,
            status: "uncertain".to_string(),
            error_message: Some("timeout".to_string()),
            created_at: "2026-06-01T00:00:00Z".to_string(),
            updated_at: "2026-06-01T00:00:00Z".to_string(),
        };

        let (needs_pg_retry, plan) = build_retry_plan(&log, &entries);
        assert!(!needs_pg_retry, "already delivered items/Zen must never be redelivered");
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].status, "succeeded");
        assert_eq!(plan[1].status, "uncertain");
        let pending_refs: Vec<&str> = plan
            .iter()
            .filter(|c| c.status != "succeeded")
            .map(|c| c.reference.as_str())
            .collect();
        assert_eq!(pending_refs, vec!["portal-abc-c1"]);
    }

    #[test]
    fn summarize_rewards_zh_renders_chinese_bundle_description() {
        let (cat, bless_id, _) = sample_catalog();
        let overrides = HashMap::new();
        let entries = vec![
            RewardEntry::Coin {
                coin_type: "WCoinC".to_string(),
                amount: 200,
            },
            RewardEntry::Zen { amount: 500_000 },
            RewardEntry::Item {
                definition_id: bless_id.to_string(),
                group: 14,
                number: 13,
                name_en: "Jewel of Bless".to_string(),
                level: 0,
                durability: None,
                has_skill: false,
                has_luck: false,
                option_level: 0,
                excellent_option_ids: vec![],
                ancient_set_item_id: None,
                ancient_bonus_level: 0,
                socket_count: 0,
                harmony_option_id: None,
                harmony_level: 0,
                has_guardian_option: false,
                expires_hours: None,
                quantity: 5,
            },
        ];
        let summary = summarize_rewards_zh(&entries, &cat, &overrides);
        assert!(summary.contains("200"), "summary={summary}");
        assert!(summary.contains("500,000 Zen"), "summary={summary}");
        assert!(summary.contains("祝福宝石"), "summary={summary}");
        assert!(summary.contains("×5"), "summary={summary}");
    }

    #[test]
    fn empty_or_corrupt_bundle_payload_is_rejected_and_marked_error_in_preview() {
        let (cat, _, _) = sample_catalog();
        let overrides = HashMap::new();
        let now = Utc::now();

        let empty_bundle = make_code_row("BAD-EMPTY", 1, 0, 10, 1, None, "bundle", "");
        assert!(parse_code_rewards(&empty_bundle).is_err());

        let preview = classify_code_preview(
            "BAD-EMPTY",
            &CodeInspectResult {
                code: Some(empty_bundle),
                already_used_at: None,
            },
            &cat,
            &overrides,
            now,
        );
        assert_eq!(preview.status, "error");
    }

    #[test]
    fn parse_log_rewards_rejects_empty_bundle_payload_instead_of_faking_zero_coin() {
        let log = RedeemLogRow {
            id: 1,
            code_id: Some(1),
            code_text: "B-1".to_string(),
            login_name: "hero".to_string(),
            coin_type: "Bundle".to_string(),
            amount: 0,
            reward_summary: String::new(),
            reward_payload: String::new(),
            delivery_target: "公共仓库".to_string(),
            items_delivered: 0,
            coin_progress_json: String::new(),
            reference: "r1".to_string(),
            grant_id: None,
            status: "uncertain".to_string(),
            error_message: None,
            created_at: "2026-06-01T00:00:00Z".to_string(),
            updated_at: "2026-06-01T00:00:00Z".to_string(),
        };
        assert!(parse_log_rewards(&log).is_err());
    }
}
