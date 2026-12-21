use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::db::{CharacterSnapshotRow, Db, RedeemLogRow};
use crate::i18n::{beijing_offset, format_utc_to_beijing};
use crate::pg::{OpenMuPg, PgMiniGamePeriodRow};
use crate::redeem::{parse_log_rewards, RewardEntry};

#[derive(Debug, Clone, Serialize)]
pub struct DailyEarningsBucket {
    pub label: String,
    pub exp_gain: i64,
    pub zen_delta: i64,
    pub level_gain: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MiniGameEarningsItem {
    pub kind_zh: String,
    pub game_count: i64,
    pub total_score: i64,
    pub best_score: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PeriodEarnings {
    pub days: i64,
    pub has_enough_snapshots: bool,
    pub snapshot_count: usize,
    pub first_captured_bj: Option<String>,
    pub last_captured_bj: Option<String>,
    pub level_delta: i64,
    pub master_level_delta: i64,
    pub resets_delta: i64,
    pub exp_gain: i64,
    pub master_exp_gain: i64,
    pub inventory_zen_delta: i64,
    pub vault_zen_delta: i64,
    pub total_zen_delta: i64,
    pub wcoin_c_delta: i64,
    pub wcoin_p_delta: i64,
    pub goblin_points_delta: i64,
    pub redeem_count: i64,
    pub redeem_wc_c: i64,
    pub redeem_wc_p: i64,
    pub redeem_gp: i64,
    pub redeem_zen: i64,
    pub redeem_items_count: i64,
    pub minigames: Vec<MiniGameEarningsItem>,
    pub daily_buckets: Vec<DailyEarningsBucket>,
}

pub struct SnapshotCoordinator {
    last_account_capture: Mutex<HashMap<String, Instant>>,
    debounce: Duration,
}

impl SnapshotCoordinator {
    pub fn new() -> Self {
        Self {
            last_account_capture: Mutex::new(HashMap::new()),
            debounce: Duration::from_secs(600),
        }
    }

    pub async fn maybe_capture_for_account(&self, db: &Db, pg: &OpenMuPg, login_name: &str) {
        let key = login_name.trim().to_ascii_lowercase();
        if key.is_empty() {
            return;
        }
        {
            let mut map = self
                .last_account_capture
                .lock()
                .expect("snapshot debounce lock poisoned");
            let now = Instant::now();
            if let Some(last) = map.get(&key) {
                if now.duration_since(*last) < self.debounce {
                    return;
                }
            }
            if map.len() > 2_000 {
                let d = self.debounce;
                map.retain(|_, ts| now.duration_since(*ts) < d);
            }
            map.insert(key, now);
        }

        if let Ok(rows) = pg.capture_account_character_snapshots(login_name).await {
            if !rows.is_empty() {
                let _ = db.insert_character_snapshots(&rows).await;
            }
        }
    }

    pub async fn collect_recent_once(db: &Db, pg: &OpenMuPg) {
        if let Ok(rows) = pg.capture_recent_character_snapshots(500).await {
            if !rows.is_empty() {
                let _ = db.insert_character_snapshots(&rows).await;
            }
        }
        let _ = db.prune_old_snapshots(90).await;
    }
}

pub fn minigame_type_zh(mini_game_type: i32) -> &'static str {
    match mini_game_type {
        1 => "血色城堡",
        2 => "恶魔广场",
        3 => "赤色要塞",
        4 => "幻影寺院",
        5 => "帝国守卫战",
        6 => "生魂广场",
        7 => "坎特鲁遗址",
        _ => "副本活动",
    }
}

pub fn compute_period_earnings(
    snapshots: &[CharacterSnapshotRow],
    minigames: &[PgMiniGamePeriodRow],
    redeem_logs: &[RedeemLogRow],
    days: i64,
    now: DateTime<Utc>,
) -> PeriodEarnings {
    let days_clamped = days.clamp(1, 30);
    let bj = beijing_offset();
    let today_bj = now.with_timezone(&bj).date_naive();
    let cutoff = now - chrono::Duration::days(days_clamped);

    let mut daily_map: HashMap<NaiveDate, (i64, i64, i64)> = HashMap::new();

    let snapshot_count = snapshots.len();
    let has_enough_snapshots = snapshot_count >= 2;
    let first_captured_bj = snapshots
        .first()
        .map(|s| format_utc_to_beijing(&s.captured_at));
    let last_captured_bj = snapshots
        .last()
        .map(|s| format_utc_to_beijing(&s.captured_at));

    let mut level_delta = 0i64;
    let mut master_level_delta = 0i64;
    let mut resets_delta = 0i64;
    let mut exp_gain = 0i64;
    let mut master_exp_gain = 0i64;
    let mut inventory_zen_delta = 0i64;
    let mut vault_zen_delta = 0i64;
    let mut wcoin_c_delta = 0i64;
    let mut wcoin_p_delta = 0i64;
    let mut goblin_points_delta = 0i64;

    if has_enough_snapshots {
        let first = &snapshots[0];
        let last = &snapshots[snapshot_count - 1];
        level_delta = (last.level - first.level) as i64;
        master_level_delta = (last.master_level - first.master_level) as i64;
        resets_delta = (last.resets - first.resets) as i64;
        inventory_zen_delta = last.inventory_money - first.inventory_money;
        vault_zen_delta = last.vault_money - first.vault_money;
        wcoin_c_delta = (last.w_coin_c - first.w_coin_c) as i64;
        wcoin_p_delta = (last.w_coin_p - first.w_coin_p) as i64;
        goblin_points_delta = (last.goblin_points - first.goblin_points) as i64;

        for pair in snapshots.windows(2) {
            let prev = &pair[0];
            let cur = &pair[1];
            let step_exp = (cur.experience - prev.experience).max(0);
            let step_mexp = (cur.master_experience - prev.master_experience).max(0);
            let step_zen = (cur.inventory_money - prev.inventory_money)
                + (cur.vault_money - prev.vault_money);
            let step_lv = ((cur.level - prev.level) as i64).max(0);

            exp_gain = exp_gain.saturating_add(step_exp);
            master_exp_gain = master_exp_gain.saturating_add(step_mexp);

            if let Ok(dt) = DateTime::parse_from_rfc3339(&cur.captured_at) {
                let d = dt.with_timezone(&bj).date_naive();
                let entry = daily_map.entry(d).or_insert((0, 0, 0));
                entry.0 = entry.0.saturating_add(step_exp);
                entry.1 = entry.1.saturating_add(step_zen);
                entry.2 = entry.2.saturating_add(step_lv);
            }
        }
    }

    let mut redeem_count = 0i64;
    let mut redeem_wc_c = 0i64;
    let mut redeem_wc_p = 0i64;
    let mut redeem_gp = 0i64;
    let mut redeem_zen = 0i64;
    let mut redeem_items_count = 0i64;

    for log in redeem_logs {
        if log.status != "succeeded" {
            continue;
        }
        let within = DateTime::parse_from_rfc3339(&log.created_at)
            .map(|dt| dt.with_timezone(&Utc) >= cutoff)
            .unwrap_or(false);
        if !within {
            continue;
        }
        redeem_count += 1;
        if let Ok(entries) = parse_log_rewards(log) {
            for e in entries {
                match e {
                    RewardEntry::Coin { coin_type, amount } if amount > 0 => match coin_type.as_str() {
                        "WCoinC" => redeem_wc_c += amount as i64,
                        "WCoinP" => redeem_wc_p += amount as i64,
                        "GoblinPoints" => redeem_gp += amount as i64,
                        _ => {}
                    },
                    RewardEntry::Zen { amount } if amount > 0 => {
                        redeem_zen = redeem_zen.saturating_add(amount as i64);
                    }
                    RewardEntry::Item { quantity, .. } => {
                        redeem_items_count += (quantity.max(1)) as i64;
                    }
                    _ => {}
                }
            }
        }
    }

    let minigames_out: Vec<MiniGameEarningsItem> = minigames
        .iter()
        .map(|m| MiniGameEarningsItem {
            kind_zh: minigame_type_zh(m.mini_game_type).to_string(),
            game_count: m.game_count,
            total_score: m.total_score,
            best_score: m.best_score,
        })
        .collect();

    let daily_buckets: Vec<DailyEarningsBucket> = (0..days_clamped)
        .rev()
        .map(|offset| {
            let day = today_bj - chrono::Duration::days(offset);
            let (eg, zd, lg) = daily_map.get(&day).copied().unwrap_or((0, 0, 0));
            DailyEarningsBucket {
                label: day.format("%m/%d").to_string(),
                exp_gain: eg,
                zen_delta: zd,
                level_gain: lg,
            }
        })
        .collect();

    PeriodEarnings {
        days: days_clamped,
        has_enough_snapshots,
        snapshot_count,
        first_captured_bj,
        last_captured_bj,
        level_delta,
        master_level_delta,
        resets_delta,
        exp_gain,
        master_exp_gain,
        inventory_zen_delta,
        vault_zen_delta,
        total_zen_delta: inventory_zen_delta + vault_zen_delta,
        wcoin_c_delta,
        wcoin_p_delta,
        goblin_points_delta,
        redeem_count,
        redeem_wc_c,
        redeem_wc_p,
        redeem_gp,
        redeem_zen,
        redeem_items_count,
        minigames: minigames_out,
        daily_buckets,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(
        ts: &str,
        level: i32,
        resets: i32,
        exp: i64,
        inv_zen: i64,
        vault_zen: i64,
    ) -> CharacterSnapshotRow {
        CharacterSnapshotRow {
            id: 1,
            login_name: "hero".to_string(),
            character_id: "char-1".to_string(),
            character_name: "DarkKnight".to_string(),
            captured_at: ts.to_string(),
            level,
            master_level: 0,
            resets,
            experience: exp,
            master_experience: 0,
            inventory_money: inv_zen,
            vault_money: vault_zen,
            w_coin_c: 100,
            w_coin_p: 0,
            goblin_points: 50,
        }
    }

    #[test]
    fn period_earnings_computes_exp_level_reset_zen_deltas_and_daily_buckets() {
        let now = DateTime::parse_from_rfc3339("2026-06-07T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let snaps = vec![
            snap("2026-06-05T02:00:00Z", 200, 1, 10_000_000, 1_000_000, 5_000_000),
            snap("2026-06-06T02:00:00Z", 260, 1, 25_000_000, 2_500_000, 5_000_000),
            snap("2026-06-07T02:00:00Z", 310, 2, 42_000_000, 4_000_000, 7_000_000),
        ];
        let minigames = vec![PgMiniGamePeriodRow {
            mini_game_type: 1,
            game_count: 3,
            total_score: 45_000,
            best_score: 20_000,
        }];
        let logs = vec![RedeemLogRow {
            id: 1,
            code_id: Some(1),
            code_text: "GIFT-1".to_string(),
            login_name: "hero".to_string(),
            coin_type: "WCoinC".to_string(),
            amount: 300,
            reward_summary: "300 WCoinC".to_string(),
            reward_payload: String::new(),
            delivery_target: "商城账号".to_string(),
            items_delivered: 0,
            coin_progress_json: String::new(),
            reference: "r1".to_string(),
            grant_id: None,
            status: "succeeded".to_string(),
            error_message: None,
            created_at: "2026-06-06T10:00:00Z".to_string(),
            updated_at: "2026-06-06T10:00:00Z".to_string(),
        }];

        let res = compute_period_earnings(&snaps, &minigames, &logs, 7, now);
        assert!(res.has_enough_snapshots);
        assert_eq!(res.level_delta, 110);
        assert_eq!(res.resets_delta, 1);
        assert_eq!(res.exp_gain, 32_000_000);
        assert_eq!(res.inventory_zen_delta, 3_000_000);
        assert_eq!(res.vault_zen_delta, 2_000_000);
        assert_eq!(res.total_zen_delta, 5_000_000);
        assert_eq!(res.redeem_count, 1);
        assert_eq!(res.redeem_wc_c, 300);
        assert_eq!(res.minigames.len(), 1);
        assert_eq!(res.daily_buckets.len(), 7);
    }

    #[test]
    fn period_earnings_handles_single_initial_snapshot_gracefully() {
        let now = DateTime::parse_from_rfc3339("2026-06-07T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let snaps = vec![snap("2026-06-07T11:00:00Z", 200, 1, 10_000_000, 1_000_000, 5_000_000)];
        let res = compute_period_earnings(&snaps, &[], &[], 7, now);
        assert!(!res.has_enough_snapshots);
        assert_eq!(res.snapshot_count, 1);
        assert_eq!(res.exp_gain, 0);
        assert_eq!(res.level_delta, 0);
        assert_eq!(res.daily_buckets.len(), 7);
    }
}
