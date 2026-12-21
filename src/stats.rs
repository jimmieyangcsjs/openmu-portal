//! 零误差属性点守恒重置、自助批量加点、加点预设切换、职业衍生属性模拟与穿戴装备需求核验。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatRelationship {
    pub input_key: String,   // "str" | "agi" | "vit" | "ene" | "cmd" | "level"
    pub target_key: String,  // "hp" | "mp" | "sd" | "ag" | "min_dmg" | "max_dmg" | "min_wiz" | "max_wiz" | "def" | "atk_speed" | "magic_speed" | "atk_rate" | "def_rate"
    pub operand: f64,
    pub operator: String,    // "Multiply" | "Add"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatConstValue {
    pub key: String,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassStatMeta {
    pub class_number: u8,
    pub class_name: String,
    pub is_master_class: bool,
    pub base_strength: i32,
    pub base_agility: i32,
    pub base_vitality: i32,
    pub base_energy: i32,
    pub base_leadership: i32,
    pub leadership_increasable: bool,
    pub max_stat_value: i32,
    pub points_per_level: i32,
    pub relationships: Vec<StatRelationship>,
    pub base_consts: Vec<StatConstValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentStats {
    pub level: i32,
    pub master_level: i32,
    pub resets: i32,
    pub level_up_points: i32,
    pub strength: i32,
    pub agility: i32,
    pub vitality: i32,
    pub energy: i32,
    pub leadership: i32,
    pub used_fruit_points: i32,
    pub used_neg_fruit_points: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatDelta {
    pub strength: i32,
    pub agility: i32,
    pub vitality: i32,
    pub energy: i32,
    pub leadership: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResetPlan {
    pub new_strength: i32,
    pub new_agility: i32,
    pub new_vitality: i32,
    pub new_energy: i32,
    pub new_leadership: i32,
    pub reclaimed_points: i32,
    pub new_level_up_points: i32,
    pub total_pool_before: i64,
    pub total_pool_after: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EquippedItemReq {
    pub slot: i32,
    pub item_name_zh: String,
    pub req_level: i32,
    pub req_strength: i32,
    pub req_agility: i32,
    pub req_vitality: i32,
    pub req_energy: i32,
    pub req_leadership: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquippedReqCheck {
    pub slot: i32,
    pub item_name_zh: String,
    pub unmet: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointBreakdown {
    pub current_total_spendable: i64,
    pub current_allocated_above_base: i64,
    pub current_unspent: i64,
    pub est_level_points: i64,
    pub est_quest_points: i64,
    pub est_fruit_net_points: i64,
    pub est_reset_points: i64,
    pub est_other_diff: i64,
}

fn reclaim_single(current: i32, base: i32) -> (i32, i64) {
    if current > base {
        (base, (current as i64) - (base as i64))
    } else {
        (current, 0)
    }
}

pub fn compute_conservation_reset(meta: &ClassStatMeta, cur: &CurrentStats) -> ResetPlan {
    let (new_strength, d_str) = reclaim_single(cur.strength, meta.base_strength);
    let (new_agility, d_agi) = reclaim_single(cur.agility, meta.base_agility);
    let (new_vitality, d_vit) = reclaim_single(cur.vitality, meta.base_vitality);
    let (new_energy, d_ene) = reclaim_single(cur.energy, meta.base_energy);
    let (new_leadership, d_cmd) = if meta.leadership_increasable {
        reclaim_single(cur.leadership, meta.base_leadership)
    } else {
        (cur.leadership, 0)
    };

    let reclaimed_i64 = d_str + d_agi + d_vit + d_ene + d_cmd;
    let cur_free = (cur.level_up_points.max(0)) as i64;
    let new_free_i64 = cur_free + reclaimed_i64;

    let before_total = cur_free
        + (cur.strength as i64)
        + (cur.agility as i64)
        + (cur.vitality as i64)
        + (cur.energy as i64)
        + if meta.leadership_increasable { cur.leadership as i64 } else { 0 };
    let after_total = new_free_i64
        + (new_strength as i64)
        + (new_agility as i64)
        + (new_vitality as i64)
        + (new_energy as i64)
        + if meta.leadership_increasable { new_leadership as i64 } else { 0 };

    ResetPlan {
        new_strength,
        new_agility,
        new_vitality,
        new_energy,
        new_leadership,
        reclaimed_points: reclaimed_i64.min(i32::MAX as i64) as i32,
        new_level_up_points: new_free_i64.min(i32::MAX as i64) as i32,
        total_pool_before: before_total,
        total_pool_after: after_total,
    }
}

pub fn validate_batch_add(
    meta: &ClassStatMeta,
    cur: &CurrentStats,
    delta: &StatDelta,
) -> Result<CurrentStats, String> {
    if delta.strength < 0
        || delta.agility < 0
        || delta.vitality < 0
        || delta.energy < 0
        || delta.leadership < 0
    {
        return Err("加点数值不能为负数。".to_string());
    }
    if !meta.leadership_increasable && delta.leadership > 0 {
        return Err("当前职业不支持增加统率属性。".to_string());
    }
    let total_add = (delta.strength as i64)
        + (delta.agility as i64)
        + (delta.vitality as i64)
        + (delta.energy as i64)
        + (delta.leadership as i64);
    if total_add <= 0 {
        return Err("请至少为一项属性输入大于 0 的加点数量。".to_string());
    }
    if total_add > (cur.level_up_points.max(0) as i64) {
        return Err(format!(
            "待分配点数总和（{total_add}）超过当前剩余自由点（{}）。",
            cur.level_up_points
        ));
    }
    let cap = meta.max_stat_value.max(1) as i64;
    let check_cap = |name: &str, base: i32, add: i32| -> Result<i32, String> {
        let next = (base as i64) + (add as i64);
        if next > cap {
            return Err(format!("{name}加点后（{next}）超过服务器上限（{cap}）。"));
        }
        Ok(next as i32)
    };
    let mut next = cur.clone();
    next.strength = check_cap("力量", cur.strength, delta.strength)?;
    next.agility = check_cap("敏捷", cur.agility, delta.agility)?;
    next.vitality = check_cap("体力", cur.vitality, delta.vitality)?;
    next.energy = check_cap("智力", cur.energy, delta.energy)?;
    next.leadership = if meta.leadership_increasable {
        check_cap("统率", cur.leadership, delta.leadership)?
    } else {
        cur.leadership
    };
    next.level_up_points = ((cur.level_up_points as i64) - total_add) as i32;
    Ok(next)
}

pub fn compute_preset_apply(
    meta: &ClassStatMeta,
    cur: &CurrentStats,
    target: &StatDelta,
) -> Result<CurrentStats, String> {
    let reset = compute_conservation_reset(meta, cur);
    let min_str = reset.new_strength;
    let min_agi = reset.new_agility;
    let min_vit = reset.new_vitality;
    let min_ene = reset.new_energy;
    let min_cmd = reset.new_leadership;

    if target.strength < min_str
        || target.agility < min_agi
        || target.vitality < min_vit
        || target.energy < min_ene
        || (meta.leadership_increasable && target.leadership < min_cmd)
    {
        return Err(format!(
            "预设目标值不能低于该职业初始基础属性（力{min_str}/敏{min_agi}/体{min_vit}/智{min_ene}{}）。",
            if meta.leadership_increasable {
                format!("/统{min_cmd}")
            } else {
                String::new()
            }
        ));
    }

    let cap = meta.max_stat_value.max(1);
    if target.strength > cap
        || target.agility > cap
        || target.vitality > cap
        || target.energy > cap
        || (meta.leadership_increasable && target.leadership > cap)
    {
        return Err(format!("预设目标值超过单项属性上限（{cap}）。"));
    }

    let need_str = (target.strength as i64) - (min_str as i64);
    let need_agi = (target.agility as i64) - (min_agi as i64);
    let need_vit = (target.vitality as i64) - (min_vit as i64);
    let need_ene = (target.energy as i64) - (min_ene as i64);
    let need_cmd = if meta.leadership_increasable {
        (target.leadership as i64) - (min_cmd as i64)
    } else {
        0
    };
    let total_need = need_str + need_agi + need_vit + need_ene + need_cmd;
    let available = reset.new_level_up_points as i64;
    if total_need > available {
        return Err(format!(
            "当前总可用属性点为 {available}，套用该预设需要 {total_need} 点，还差 {} 点。",
            total_need - available
        ));
    }

    let mut next = cur.clone();
    next.strength = target.strength;
    next.agility = target.agility;
    next.vitality = target.vitality;
    next.energy = target.energy;
    next.leadership = if meta.leadership_increasable {
        target.leadership
    } else {
        cur.leadership
    };
    next.level_up_points = (available - total_need) as i32;
    Ok(next)
}

pub fn evaluate_equipped_requirements(
    equipped: &[EquippedItemReq],
    stats: &StatDelta,
    level: i32,
) -> Vec<EquippedReqCheck> {
    let mut conflicts = Vec::new();
    for item in equipped {
        let mut unmet = Vec::new();
        if item.req_level > 0 && level < item.req_level {
            unmet.push(format!("等级需 {}（当前 {}）", item.req_level, level));
        }
        if item.req_strength > 0 && stats.strength < item.req_strength {
            unmet.push(format!("力量需 {}（模拟 {}）", item.req_strength, stats.strength));
        }
        if item.req_agility > 0 && stats.agility < item.req_agility {
            unmet.push(format!("敏捷需 {}（模拟 {}）", item.req_agility, stats.agility));
        }
        if item.req_vitality > 0 && stats.vitality < item.req_vitality {
            unmet.push(format!("体力需 {}（模拟 {}）", item.req_vitality, stats.vitality));
        }
        if item.req_energy > 0 && stats.energy < item.req_energy {
            unmet.push(format!("智力需 {}（模拟 {}）", item.req_energy, stats.energy));
        }
        if item.req_leadership > 0 && stats.leadership < item.req_leadership {
            unmet.push(format!("统率需 {}（模拟 {}）", item.req_leadership, stats.leadership));
        }
        if !unmet.is_empty() {
            conflicts.push(EquippedReqCheck {
                slot: item.slot,
                item_name_zh: item.item_name_zh.clone(),
                unmet,
            });
        }
    }
    conflicts
}

pub fn estimate_point_breakdown(
    meta: &ClassStatMeta,
    cur: &CurrentStats,
    quest_bonus_points: i32,
    reset_bonus_points: i32,
) -> PointBreakdown {
    let reset = compute_conservation_reset(meta, cur);
    let current_allocated_above_base = reset.reclaimed_points as i64;
    let current_unspent = cur.level_up_points.max(0) as i64;
    let current_total_spendable = current_allocated_above_base + current_unspent;
    let est_level_points = ((cur.level.max(1) - 1) as i64) * (meta.points_per_level.max(0) as i64);
    let est_quest_points = quest_bonus_points.max(0) as i64;
    let est_fruit_net_points = (cur.used_fruit_points as i64) - (cur.used_neg_fruit_points as i64);
    let est_reset_points = reset_bonus_points.max(0) as i64;
    let est_sum = est_level_points + est_quest_points + est_fruit_net_points + est_reset_points;
    let est_other_diff = current_total_spendable - est_sum;

    PointBreakdown {
        current_total_spendable,
        current_allocated_above_base,
        current_unspent,
        est_level_points,
        est_quest_points,
        est_fruit_net_points,
        est_reset_points,
        est_other_diff,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blade_master_meta() -> ClassStatMeta {
        ClassStatMeta {
            class_number: 7,
            class_name: "Blade Master".into(),
            is_master_class: true,
            base_strength: 28,
            base_agility: 20,
            base_vitality: 25,
            base_energy: 10,
            base_leadership: 0,
            leadership_increasable: false,
            max_stat_value: 65535,
            points_per_level: 5,
            relationships: vec![],
            base_consts: vec![],
        }
    }

    fn lord_emperor_meta() -> ClassStatMeta {
        ClassStatMeta {
            class_number: 19,
            class_name: "Lord Emperor".into(),
            is_master_class: true,
            base_strength: 26,
            base_agility: 20,
            base_vitality: 20,
            base_energy: 15,
            base_leadership: 25,
            leadership_increasable: true,
            max_stat_value: 65535,
            points_per_level: 7,
            relationships: vec![],
            base_consts: vec![],
        }
    }

    #[test]
    fn conservation_reset_preserves_exact_points_for_blade_master_with_quests_fruits_and_resets() {
        let meta = blade_master_meta();
        // Lv.400 3转神骑士，含220魔轮补差+3转送点+果实+5转赠送，假设当前共投入 5200 点 + 未分配 137 点
        let cur = CurrentStats {
            level: 400,
            master_level: 120,
            resets: 5,
            level_up_points: 137,
            strength: 28 + 2000,
            agility: 20 + 1500,
            vitality: 25 + 1200,
            energy: 10 + 500,
            leadership: 0,
            used_fruit_points: 50,
            used_neg_fruit_points: 10,
        };
        let plan = compute_conservation_reset(&meta, &cur);
        assert_eq!(plan.reclaimed_points, 5200);
        assert_eq!(plan.new_level_up_points, 5337);
        assert_eq!(plan.new_strength, 28);
        assert_eq!(plan.new_agility, 20);
        assert_eq!(plan.new_vitality, 25);
        assert_eq!(plan.new_energy, 10);
        assert_eq!(plan.new_leadership, 0);
        assert_eq!(plan.total_pool_before, plan.total_pool_after);

        let bd = estimate_point_breakdown(&meta, &cur, 250, 3000);
        assert_eq!(bd.current_total_spendable, 5337);
        assert_eq!(bd.est_fruit_net_points, 40);
    }

    #[test]
    fn conservation_reset_reclaims_leadership_only_for_dark_lord_line() {
        let dl = lord_emperor_meta();
        let cur_dl = CurrentStats {
            level: 400,
            level_up_points: 10,
            strength: 26 + 500,
            agility: 20 + 400,
            vitality: 20 + 300,
            energy: 15 + 200,
            leadership: 25 + 600,
            ..Default::default()
        };
        let plan_dl = compute_conservation_reset(&dl, &cur_dl);
        assert_eq!(plan_dl.reclaimed_points, 2000);
        assert_eq!(plan_dl.new_leadership, 25);
        assert_eq!(plan_dl.new_level_up_points, 2010);
        assert_eq!(plan_dl.total_pool_before, plan_dl.total_pool_after);

        let bm = blade_master_meta();
        let cur_bm = CurrentStats {
            level: 400,
            level_up_points: 10,
            strength: 28 + 100,
            agility: 20,
            vitality: 25,
            energy: 10,
            leadership: 50, // 非圣导即使存在异常非零统率也不被误洗
            ..Default::default()
        };
        let plan_bm = compute_conservation_reset(&bm, &cur_bm);
        assert_eq!(plan_bm.reclaimed_points, 100);
        assert_eq!(plan_bm.new_leadership, 50);
    }

    #[test]
    fn conservation_reset_never_subtracts_points_when_stat_below_base() {
        let bm = blade_master_meta();
        let cur = CurrentStats {
            level: 100,
            level_up_points: 50,
            strength: 10, // 异常低于基础值 28
            agility: 20 + 200,
            vitality: 25,
            energy: 10,
            leadership: 0,
            ..Default::default()
        };
        let plan = compute_conservation_reset(&bm, &cur);
        assert_eq!(plan.reclaimed_points, 200);
        assert_eq!(plan.new_level_up_points, 250);
        assert_eq!(plan.new_strength, 10); // 不凭空篡改低于基础值的异常属性，也绝不倒扣自由点
    }

    #[test]
    fn batch_add_rejects_overflow_negative_or_non_dl_leadership() {
        let bm = blade_master_meta();
        let cur = CurrentStats {
            level: 200,
            level_up_points: 100,
            strength: 28,
            agility: 20,
            vitality: 25,
            energy: 10,
            ..Default::default()
        };
        assert!(validate_batch_add(&bm, &cur, &StatDelta { strength: -1, ..Default::default() }).is_err());
        assert!(validate_batch_add(&bm, &cur, &StatDelta { leadership: 10, ..Default::default() }).is_err());
        assert!(validate_batch_add(&bm, &cur, &StatDelta { strength: 101, ..Default::default() }).is_err());
        let ok = validate_batch_add(&bm, &cur, &StatDelta { strength: 60, agility: 40, ..Default::default() }).unwrap();
        assert_eq!(ok.strength, 88);
        assert_eq!(ok.agility, 60);
        assert_eq!(ok.level_up_points, 0);
    }

    #[test]
    fn preset_apply_conserves_points_and_rejects_when_pool_insufficient() {
        let bm = blade_master_meta();
        let cur = CurrentStats {
            level: 300,
            level_up_points: 50,
            strength: 28 + 300,
            agility: 20 + 200,
            vitality: 25,
            energy: 10,
            ..Default::default()
        };
        // 总可用池 = 550
        let too_high = StatDelta {
            strength: 28 + 400,
            agility: 20 + 200,
            vitality: 25,
            energy: 10,
            leadership: 0,
        };
        assert!(compute_preset_apply(&bm, &cur, &too_high).is_err());

        let ok = compute_preset_apply(
            &bm,
            &cur,
            &StatDelta {
                strength: 28 + 100,
                agility: 20 + 400,
                vitality: 25 + 20,
                energy: 10,
                leadership: 0,
            },
        )
        .unwrap();
        assert_eq!(ok.strength, 128);
        assert_eq!(ok.agility, 420);
        assert_eq!(ok.vitality, 45);
        assert_eq!(ok.level_up_points, 30);
    }

    #[test]
    fn equipped_gear_requirement_check_flags_unmet_stats() {
        let gear = vec![
            EquippedItemReq {
                slot: 3,
                item_name_zh: "龙王之铠 +13".into(),
                req_level: 100,
                req_strength: 500,
                req_agility: 200,
                req_vitality: 0,
                req_energy: 0,
                req_leadership: 0,
            },
            EquippedItemReq {
                slot: 7,
                item_name_zh: "暴风之翼 +13".into(),
                req_level: 400,
                req_strength: 0,
                req_agility: 0,
                req_vitality: 0,
                req_energy: 0,
                req_leadership: 0,
            },
        ];
        let conflicts = evaluate_equipped_requirements(
            &gear,
            &StatDelta { strength: 420, agility: 300, vitality: 100, energy: 50, leadership: 0 },
            400,
        );
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].slot, 3);
        assert!(conflicts[0].unmet[0].contains("力量"));
    }
}
