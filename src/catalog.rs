//! OpenMU 动态配置目录缓存与简体中文检索（随服务端 PostgreSQL config.* 自动更新）。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use uuid::Uuid;

use crate::i18n::{
    ancient_set_zh, attribute_name_zh, item_group_zh, item_name_zh, map_name_zh_with, option_type_zh,
};
use crate::pg::OpenMuPg;
use crate::stats::ClassStatMeta;

/// OpenMU `ResetFeaturePlugIn` 固定插件 TypeId
pub const RESET_FEATURE_PLUGIN_ID: &str = "6a9d585d-79d7-4674-b6ea-7e87392fa501";

// OpenMU ItemOptionTypes.cs 固定 OptionTypeId
pub const OPT_TYPE_EXCELLENT: &str = "6487c498-58e0-48e5-b409-35d7598313fc";
pub const OPT_TYPE_WING: &str = "55cb57a7-4fc6-47bb-9fee-84e6c4ebce95";
pub const OPT_TYPE_LUCK: &str = "3e3e9be8-4e16-4f27-a7cf-986d48454d76";
pub const OPT_TYPE_OPTION: &str = "f193f91e-86d7-4456-add8-a3667e731303";
pub const OPT_TYPE_HARMONY: &str = "0ca234f0-4a0f-4fa1-8e07-cfb89c1ec94f";
pub const OPT_TYPE_ANCIENT_BONUS: &str = "5e2c10ef-e580-48d5-a48b-0ffcd0678966";
pub const OPT_TYPE_GUARDIAN: &str = "4aa95715-1ed3-453d-8d1d-093b281416ca";

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CatalogItemOption {
    pub id: Uuid,
    pub option_def_id: Uuid,
    pub option_type_id: Uuid,
    pub option_type_name: String,
    pub number: i32,
    pub target_attribute: String,
    pub value: f32,
    pub aggregate: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CatalogAncientSetItem {
    pub item_of_set_id: Uuid,
    pub set_group_id: Uuid,
    pub set_name: String,
    pub discriminator: i32,
    pub bonus_option_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CatalogItemDef {
    pub id: Uuid,
    pub group: i16,
    pub number: i16,
    pub raw_name: String,
    pub width: u8,
    pub height: u8,
    pub durability: u8,
    pub max_item_level: u8,
    pub max_sockets: u8,
    pub has_skill: bool,
    pub is_active: bool,
    pub is_bound_to_character: bool,
    pub is_storable: bool,
    pub drop_level: u8,
    pub option_def_ids: Vec<Uuid>,
    pub ancient_sets: Vec<CatalogAncientSetItem>,
    pub req_level: i32,
    pub req_strength: i32,
    pub req_agility: i32,
    pub req_vitality: i32,
    pub req_energy: i32,
    pub req_leadership: i32,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CatalogMapDef {
    pub id: Uuid,
    pub number: i32,
    pub raw_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedResetTier {
    pub min_reset_count: i32,
    pub value: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedResetConfig {
    pub enabled: bool,
    pub reset_limit: Option<i32>,
    pub required_level: i32,
    pub level_after_reset: i32,
    pub required_money: i32,
    pub multiply_money_by_reset: bool,
    pub reset_stats: bool,
    pub points_per_reset: i32,
    pub multiply_points_by_reset: bool,
    pub replace_points_per_reset: bool,
    pub points_tiers: Vec<ParsedResetTier>,
    pub level_tiers: Vec<ParsedResetTier>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NextResetPreview {
    pub next_reset_count: i32,
    pub required_level: i32,
    pub required_zen: i64,
    pub points_for_reset: i32,
    pub total_points_after_reset: i32,
    pub limit_reached: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogSearchItem {
    pub id: String,
    pub group: i16,
    pub number: i16,
    pub group_zh: String,
    pub raw_name: String,
    pub name_zh: String,
    pub width: u8,
    pub height: u8,
    pub durability: u8,
    pub max_item_level: u8,
    pub max_sockets: u8,
    pub has_skill: bool,
    pub is_storable: bool,
    pub is_bound_to_character: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogOptionChoice {
    pub id: String,
    pub option_type: String,
    pub label_zh: String,
    pub number: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogAncientChoice {
    pub item_of_set_id: String,
    pub set_name_zh: String,
    pub raw_name: String,
    pub discriminator: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogItemDetailDto {
    pub item: CatalogSearchItem,
    pub can_luck: bool,
    pub can_option: bool,
    pub max_option_level: u8,
    pub excellent_options: Vec<CatalogOptionChoice>,
    pub harmony_options: Vec<CatalogOptionChoice>,
    pub can_guardian: bool,
    pub ancient_sets: Vec<CatalogAncientChoice>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UntranslatedEntry {
    pub category: String,
    pub source_key: String,
    pub raw_name: String,
    pub extra: String,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct OpenMuCatalog {
    pub synced_at: Option<String>,
    pub items: Vec<CatalogItemDef>,
    pub items_by_id: HashMap<Uuid, usize>,
    pub items_by_gn: HashMap<(i16, i16), usize>,
    pub options_by_def: HashMap<Uuid, Vec<CatalogItemOption>>,
    pub options_by_id: HashMap<Uuid, CatalogItemOption>,
    pub classes_by_name: HashMap<String, ClassStatMeta>,
    pub classes_by_id: HashMap<Uuid, ClassStatMeta>,
    pub maps: Vec<CatalogMapDef>,
    pub maps_by_number: HashMap<i32, CatalogMapDef>,
    pub reset_config: Option<ParsedResetConfig>,
}

#[derive(Clone, Default)]
pub struct CatalogCache {
    inner: Arc<RwLock<Arc<OpenMuCatalog>>>,
}

impl CatalogCache {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(Arc::new(OpenMuCatalog::default()))),
        }
    }

    pub fn snapshot(&self) -> Arc<OpenMuCatalog> {
        self.inner
            .read()
            .expect("catalog lock poisoned")
            .clone()
    }

    pub async fn refresh_from_pg(&self, pg: &OpenMuPg) -> Result<Arc<OpenMuCatalog>, String> {
        let loaded = Arc::new(pg.load_catalog_raw().await?);
        *self.inner.write().expect("catalog lock poisoned") = loaded.clone();
        Ok(loaded)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawResetTier {
    #[serde(default)]
    minimum_reset_count: i32,
    #[serde(default)]
    points_granted: i32,
    #[serde(default)]
    required_level: i32,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
struct RawResetConfig {
    reset_limit: Option<i32>,
    #[serde(default = "default_req_level")]
    required_level: i32,
    #[serde(default = "default_after_level")]
    level_after_reset: i32,
    #[serde(default = "default_req_money")]
    required_money: i32,
    #[serde(default = "default_true")]
    multiply_required_money_by_reset_count: bool,
    #[serde(default = "default_true")]
    reset_stats: bool,
    #[serde(default = "default_ppr")]
    points_per_reset: i32,
    #[serde(default = "default_true")]
    multiply_points_by_reset_count: bool,
    #[serde(default = "default_true")]
    replace_points_per_reset: bool,
    #[serde(default)]
    points_tiers: Vec<RawResetTier>,
    #[serde(default)]
    required_level_tiers: Vec<RawResetTier>,
}

fn default_req_level() -> i32 {
    400
}
fn default_after_level() -> i32 {
    10
}
fn default_req_money() -> i32 {
    1
}
fn default_ppr() -> i32 {
    1500
}
fn default_true() -> bool {
    true
}

pub fn parse_reset_plugin_config(enabled: bool, raw_json: &str) -> ParsedResetConfig {
    let raw: RawResetConfig = serde_json::from_str(raw_json).unwrap_or_default();
    let points_tiers = raw
        .points_tiers
        .into_iter()
        .map(|t| ParsedResetTier {
            min_reset_count: t.minimum_reset_count,
            value: t.points_granted.max(0),
        })
        .collect();
    let level_tiers = raw
        .required_level_tiers
        .into_iter()
        .map(|t| ParsedResetTier {
            min_reset_count: t.minimum_reset_count,
            value: t.required_level.max(1),
        })
        .collect();
    ParsedResetConfig {
        enabled,
        reset_limit: raw.reset_limit,
        required_level: raw.required_level.max(1),
        level_after_reset: raw.level_after_reset.max(1),
        required_money: raw.required_money.max(0),
        multiply_money_by_reset: raw.multiply_required_money_by_reset_count,
        reset_stats: raw.reset_stats,
        points_per_reset: raw.points_per_reset.max(0),
        multiply_points_by_reset: raw.multiply_points_by_reset_count,
        replace_points_per_reset: raw.replace_points_per_reset,
        points_tiers,
        level_tiers,
    }
}

fn matching_tier(tiers: &[ParsedResetTier], reset_count: i32) -> Option<i32> {
    tiers
        .iter()
        .filter(|t| t.min_reset_count <= reset_count)
        .max_by_key(|t| t.min_reset_count)
        .map(|t| t.value)
}

fn points_for_reset_n(cfg: &ParsedResetConfig, next_reset_count: i32) -> i32 {
    if let Some(v) = matching_tier(&cfg.points_tiers, next_reset_count) {
        return v.max(0);
    }
    let mut p = cfg.points_per_reset as i64;
    if cfg.multiply_points_by_reset {
        p *= next_reset_count.max(1) as i64;
    }
    p.clamp(0, i32::MAX as i64) as i32
}

pub fn calculate_next_reset(cfg: &ParsedResetConfig, current_resets: i32) -> NextResetPreview {
    let next = current_resets.max(0) + 1;
    let required_level = matching_tier(&cfg.level_tiers, next).unwrap_or(cfg.required_level);
    let mut required_zen = cfg.required_money.max(0) as i64;
    if cfg.multiply_money_by_reset {
        required_zen = required_zen.saturating_mul(next as i64);
    }
    let points_for_reset = points_for_reset_n(cfg, next);
    let total_points_after_reset = if cfg.points_tiers.is_empty() {
        points_for_reset
    } else {
        let mut sum: i64 = 0;
        for r in 1..=next {
            sum = sum.saturating_add(points_for_reset_n(cfg, r) as i64);
        }
        sum.min(i32::MAX as i64) as i32
    };
    let limit_reached = cfg.reset_limit.is_some_and(|lim| lim > 0 && next > lim);
    NextResetPreview {
        next_reset_count: next,
        required_level,
        required_zen,
        points_for_reset,
        total_points_after_reset,
        limit_reached,
    }
}

pub fn estimate_total_reset_points(cfg: Option<&ParsedResetConfig>, current_resets: i32) -> i32 {
    let Some(c) = cfg else {
        return 0;
    };
    if !c.enabled || current_resets <= 0 {
        return 0;
    }
    if c.points_tiers.is_empty() {
        points_for_reset_n(c, current_resets)
    } else {
        let mut sum: i64 = 0;
        for r in 1..=current_resets {
            sum = sum.saturating_add(points_for_reset_n(c, r) as i64);
        }
        sum.min(i32::MAX as i64) as i32
    }
}

impl OpenMuCatalog {
    pub fn rebuild_indexes(&mut self) {
        self.items_by_id.clear();
        self.items_by_gn.clear();
        for (idx, it) in self.items.iter().enumerate() {
            self.items_by_id.insert(it.id, idx);
            self.items_by_gn.insert((it.group, it.number), idx);
        }
        self.maps_by_number.clear();
        for m in &self.maps {
            self.maps_by_number.insert(m.number, m.clone());
        }
    }

    pub fn get_item(&self, id: Uuid) -> Option<&CatalogItemDef> {
        self.items_by_id.get(&id).and_then(|&i| self.items.get(i))
    }

    pub fn get_item_by_gn(&self, group: i16, number: i16) -> Option<&CatalogItemDef> {
        self.items_by_gn
            .get(&(group, number))
            .and_then(|&i| self.items.get(i))
    }

    pub fn format_option_zh(opt: &CatalogItemOption) -> String {
        let attr_zh = attribute_name_zh(&opt.target_attribute);
        let type_zh = option_type_zh(&opt.option_type_name);
        if opt.value != 0.0 {
            let val_str = if opt.aggregate == "Multiplicate" {
                let pct = ((opt.value - 1.0) * 100.0).round();
                if pct.abs() >= 1.0 {
                    format!("{pct:+.0}%")
                } else {
                    format!("×{:.2}", opt.value)
                }
            } else if opt.value.abs() < 1.0 && opt.value != 0.0 {
                format!("{:+.0}%", opt.value * 100.0)
            } else {
                format!("{:+.0}", opt.value)
            };
            format!("{attr_zh} {val_str}")
        } else if !opt.target_attribute.is_empty() {
            attr_zh
        } else {
            format!("{type_zh} #{}", opt.number)
        }
    }

    pub fn search_items(
        &self,
        group: Option<i16>,
        q: &str,
        overrides: &HashMap<(String, String), String>,
        limit: usize,
    ) -> Vec<CatalogSearchItem> {
        let kw = q.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for it in &self.items {
            if !it.is_active {
                continue;
            }
            if let Some(g) = group {
                if it.group != g {
                    continue;
                }
            }
            let name_zh = item_name_zh(Some(it.group), Some(it.number), &it.raw_name, overrides);
            if !kw.is_empty() {
                let gn = format!("{}:{}", it.group, it.number);
                let matched = name_zh.to_ascii_lowercase().contains(&kw)
                    || it.raw_name.to_ascii_lowercase().contains(&kw)
                    || gn == kw;
                if !matched {
                    continue;
                }
            }
            out.push(CatalogSearchItem {
                id: it.id.to_string(),
                group: it.group,
                number: it.number,
                group_zh: item_group_zh(it.group).to_string(),
                raw_name: it.raw_name.clone(),
                name_zh,
                width: it.width,
                height: it.height,
                durability: it.durability,
                max_item_level: it.max_item_level,
                max_sockets: it.max_sockets,
                has_skill: it.has_skill,
                is_storable: it.is_storable,
                is_bound_to_character: it.is_bound_to_character,
            });
            if out.len() >= limit {
                break;
            }
        }
        out
    }

    pub fn get_item_detail(
        &self,
        id: Uuid,
        overrides: &HashMap<(String, String), String>,
    ) -> Option<CatalogItemDetailDto> {
        let it = self.get_item(id)?;
        let exc_type = Uuid::parse_str(OPT_TYPE_EXCELLENT).ok();
        let wing_type = Uuid::parse_str(OPT_TYPE_WING).ok();
        let luck_type = Uuid::parse_str(OPT_TYPE_LUCK).ok();
        let opt_type = Uuid::parse_str(OPT_TYPE_OPTION).ok();
        let harmony_type = Uuid::parse_str(OPT_TYPE_HARMONY).ok();
        let guardian_type = Uuid::parse_str(OPT_TYPE_GUARDIAN).ok();

        let mut can_luck = false;
        let mut can_option = false;
        let mut can_guardian = false;
        let mut excellent_options = Vec::new();
        let mut harmony_options = Vec::new();

        for def_id in &it.option_def_ids {
            if let Some(opts) = self.options_by_def.get(def_id) {
                for opt in opts {
                    if Some(opt.option_type_id) == luck_type {
                        can_luck = true;
                    } else if Some(opt.option_type_id) == opt_type {
                        can_option = true;
                    } else if Some(opt.option_type_id) == guardian_type {
                        can_guardian = true;
                    } else if Some(opt.option_type_id) == exc_type || Some(opt.option_type_id) == wing_type {
                        excellent_options.push(CatalogOptionChoice {
                            id: opt.id.to_string(),
                            option_type: option_type_zh(&opt.option_type_name),
                            label_zh: Self::format_option_zh(opt),
                            number: opt.number,
                        });
                    } else if Some(opt.option_type_id) == harmony_type {
                        harmony_options.push(CatalogOptionChoice {
                            id: opt.id.to_string(),
                            option_type: option_type_zh(&opt.option_type_name),
                            label_zh: Self::format_option_zh(opt),
                            number: opt.number,
                        });
                    }
                }
            }
        }

        let ancient_sets = it
            .ancient_sets
            .iter()
            .map(|a| CatalogAncientChoice {
                item_of_set_id: a.item_of_set_id.to_string(),
                set_name_zh: ancient_set_zh(&a.set_name, overrides),
                raw_name: a.set_name.clone(),
                discriminator: a.discriminator,
            })
            .collect();

        Some(CatalogItemDetailDto {
            item: CatalogSearchItem {
                id: it.id.to_string(),
                group: it.group,
                number: it.number,
                group_zh: item_group_zh(it.group).to_string(),
                raw_name: it.raw_name.clone(),
                name_zh: item_name_zh(Some(it.group), Some(it.number), &it.raw_name, overrides),
                width: it.width,
                height: it.height,
                durability: it.durability,
                max_item_level: it.max_item_level,
                max_sockets: it.max_sockets,
                has_skill: it.has_skill,
                is_storable: it.is_storable,
                is_bound_to_character: it.is_bound_to_character,
            },
            can_luck,
            can_option,
            max_option_level: if can_option { 7 } else { 0 },
            excellent_options,
            harmony_options,
            can_guardian,
            ancient_sets,
        })
    }

    pub fn list_untranslated(
        &self,
        overrides: &HashMap<(String, String), String>,
        limit: usize,
    ) -> Vec<UntranslatedEntry> {
        let mut out = Vec::new();
        for it in &self.items {
            if !it.is_active {
                continue;
            }
            let zh = item_name_zh(Some(it.group), Some(it.number), &it.raw_name, overrides);
            if zh == it.raw_name && it.raw_name.is_ascii() {
                out.push(UntranslatedEntry {
                    category: "item".to_string(),
                    source_key: format!("{}:{}", it.group, it.number),
                    raw_name: it.raw_name.clone(),
                    extra: item_group_zh(it.group).to_string(),
                });
                if out.len() >= limit {
                    return out;
                }
            }
        }
        for m in &self.maps {
            let zh = map_name_zh_with(Some(&m.raw_name), overrides);
            if zh == m.raw_name && m.raw_name.is_ascii() {
                out.push(UntranslatedEntry {
                    category: "map".to_string(),
                    source_key: m.raw_name.clone(),
                    raw_name: m.raw_name.clone(),
                    extra: format!("地图 #{}", m.number),
                });
                if out.len() >= limit {
                    return out;
                }
            }
        }
        out
    }

    pub fn class_meta_for(&self, class_name: &str) -> ClassStatMeta {
        let (base, _) = crate::i18n::parse_localized_string(class_name);
        if let Some(meta) = self
            .classes_by_name
            .get(class_name)
            .or_else(|| self.classes_by_name.get(base))
        {
            return meta.clone();
        }
        default_class_meta(base)
    }
}

/// 当尚未同步目录时的 S6E3 职业基础值兜底（实际有 PG 连接时会用 OpenMU `config."CharacterClass"` 覆盖）
pub fn default_class_meta(class_name: &str) -> ClassStatMeta {
    let (num, b_str, b_agi, b_vit, b_ene, b_cmd, dl, ppl, master) = match class_name {
        "Dark Wizard" => (0, 18, 18, 15, 30, 0, false, 5, false),
        "Soul Master" => (1, 18, 18, 15, 30, 0, false, 5, false),
        "Grand Master" => (3, 18, 18, 15, 30, 0, false, 5, true),
        "Dark Knight" => (4, 28, 20, 25, 10, 0, false, 5, false),
        "Blade Knight" => (5, 28, 20, 25, 10, 0, false, 5, false),
        "Blade Master" => (7, 28, 20, 25, 10, 0, false, 5, true),
        "Fairy Elf" => (8, 22, 25, 20, 15, 0, false, 5, false),
        "Muse Elf" => (9, 22, 25, 20, 15, 0, false, 5, false),
        "High Elf" => (11, 22, 25, 20, 15, 0, false, 5, true),
        "Magic Gladiator" => (12, 26, 26, 26, 26, 0, false, 7, false),
        "Duel Master" => (15, 26, 26, 26, 26, 0, false, 7, true),
        "Dark Lord" => (16, 26, 20, 20, 15, 25, true, 7, false),
        "Lord Emperor" => (19, 26, 20, 20, 15, 25, true, 7, true),
        "Summoner" => (20, 21, 21, 18, 23, 0, false, 5, false),
        "Bloody Summoner" => (21, 21, 21, 18, 23, 0, false, 5, false),
        "Dimension Master" => (23, 21, 21, 18, 23, 0, false, 5, true),
        "Rage Fighter" => (24, 32, 27, 25, 20, 0, false, 7, false),
        "Fist Master" => (27, 32, 27, 25, 20, 0, false, 7, true),
        _ => (0, 20, 20, 20, 20, 0, false, 5, false),
    };
    ClassStatMeta {
        class_number: num,
        class_name: class_name.to_string(),
        is_master_class: master,
        base_strength: b_str,
        base_agility: b_agi,
        base_vitality: b_vit,
        base_energy: b_ene,
        base_leadership: b_cmd,
        leadership_increasable: dl,
        max_stat_value: 65535,
        points_per_level: ppl,
        relationships: vec![],
        base_consts: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openmu_reset_plugin_configuration_legacy_and_tiered() {
        let legacy_json = r#"{
            "ResetLimit": 100,
            "RequiredLevel": 400,
            "LevelAfterReset": 10,
            "RequiredMoney": 1000000,
            "MultiplyRequiredMoneyByResetCount": true,
            "ResetStats": true,
            "PointsPerReset": 500,
            "MultiplyPointsByResetCount": true,
            "ReplacePointsPerReset": true
        }"#;
        let cfg = parse_reset_plugin_config(true, legacy_json);
        assert!(cfg.enabled);
        let p = calculate_next_reset(&cfg, 2);
        assert_eq!(p.next_reset_count, 3);
        assert_eq!(p.required_level, 400);
        assert_eq!(p.required_zen, 3_000_000);
        assert_eq!(p.points_for_reset, 1500);
        assert_eq!(p.total_points_after_reset, 1500);

        let tiered_json = r#"{
            "ResetLimit": 50,
            "RequiredLevel": 400,
            "RequiredLevelTiers": [
                {"MinimumResetCount": 1, "RequiredLevel": 350},
                {"MinimumResetCount": 10, "RequiredLevel": 400}
            ],
            "PointsTiers": [
                {"MinimumResetCount": 1, "PointsGranted": 600},
                {"MinimumResetCount": 3, "PointsGranted": 400}
            ]
        }"#;
        let tcfg = parse_reset_plugin_config(true, tiered_json);
        let tp = calculate_next_reset(&tcfg, 2); // next = 3: tier1(600)+tier2(600)+tier3(400) = 1600
        assert_eq!(tp.required_level, 350);
        assert_eq!(tp.points_for_reset, 400);
        assert_eq!(tp.total_points_after_reset, 1600);
    }

    #[test]
    fn catalog_search_matches_both_chinese_and_english_and_lists_untranslated() {
        let mut cat = OpenMuCatalog::default();
        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        cat.items.push(CatalogItemDef {
            id: id1,
            group: 14,
            number: 13,
            raw_name: "Jewel of Bless".into(),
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
            id: id2,
            group: 0,
            number: 99,
            raw_name: "Custom Mythic Blade".into(),
            width: 2,
            height: 4,
            durability: 100,
            max_item_level: 15,
            max_sockets: 5,
            has_skill: true,
            is_active: true,
            is_bound_to_character: false,
            is_storable: true,
            drop_level: 100,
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
        let ov = HashMap::new();
        let res_zh = cat.search_items(None, "祝福", &ov, 20);
        assert_eq!(res_zh.len(), 1);
        assert_eq!(res_zh[0].name_zh, "祝福宝石");
        let res_en = cat.search_items(Some(0), "mythic", &ov, 20);
        assert_eq!(res_en.len(), 1);

        let untrans = cat.list_untranslated(&ov, 20);
        assert_eq!(untrans.len(), 1);
        assert_eq!(untrans[0].source_key, "0:99");
    }
}
