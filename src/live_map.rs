use chrono::Utc;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::time::{Duration, Instant};

use crate::catalog::OpenMuCatalog;
use crate::i18n::{beijing_offset, class_name_zh, hero_state_label, map_name_zh_with};
use crate::openmu::OpenMuClient;
use crate::pg::{OpenMuPg, PgOnlineCharInfo};

#[derive(Debug, Clone, Serialize)]
pub struct LiveMapPlayer {
    pub character_name: String,
    pub login_name: String,
    pub class_zh: String,
    pub level: i32,
    pub master_level: i32,
    pub resets: i32,
    pub map_number: i32,
    pub map_name_zh: String,
    pub map_name_raw: String,
    pub x: u8,
    pub y: u8,
    pub hero_state_zh: String,
    pub guild_name: String,
    pub server_label: String,
    pub coord_live: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveMapGroup {
    pub map_number: i32,
    pub map_name_zh: String,
    pub map_name_raw: String,
    pub player_count: usize,
    pub players: Vec<LiveMapPlayer>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveMapSnapshot {
    pub fetched_at_bj: String,
    pub fetched_at_unix: i64,
    pub source: String,
    pub source_label_zh: String,
    pub total_online: usize,
    pub maps: Vec<LiveMapGroup>,
    pub players: Vec<LiveMapPlayer>,
    pub throttled: bool,
    pub cooldown_remaining_secs: u64,
    pub note: Option<String>,
}

pub struct LiveMapService {
    cache: tokio::sync::Mutex<Option<(LiveMapSnapshot, Instant)>>,
    ttl: Duration,
    force_cooldown: Duration,
}

impl LiveMapService {
    pub fn new() -> Self {
        Self::with_timings(Duration::from_secs(5), Duration::from_secs(3))
    }

    pub fn with_timings(ttl: Duration, force_cooldown: Duration) -> Self {
        Self {
            cache: tokio::sync::Mutex::new(None),
            ttl,
            force_cooldown,
        }
    }

    pub async fn get_or_fetch<F, Fut>(
        &self,
        force: bool,
        fetcher: F,
    ) -> Result<LiveMapSnapshot, String>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<LiveMapSnapshot, String>>,
    {
        let mut guard = self.cache.lock().await;
        if let Some((ref cached, fetched_at)) = *guard {
            let elapsed = fetched_at.elapsed();
            if !force && elapsed < self.ttl {
                let mut out = cached.clone();
                out.throttled = false;
                out.cooldown_remaining_secs = 0;
                return Ok(out);
            }
            if force && elapsed < self.force_cooldown {
                let rem = self.force_cooldown.saturating_sub(elapsed);
                let mut out = cached.clone();
                out.throttled = true;
                out.cooldown_remaining_secs = rem.as_secs().max(1);
                return Ok(out);
            }
        }

        let mut fresh = fetcher().await?;
        fresh.throttled = false;
        fresh.cooldown_remaining_secs = 0;
        *guard = Some((fresh.clone(), Instant::now()));
        Ok(fresh)
    }

    pub async fn get_snapshot(
        &self,
        openmu: &OpenMuClient,
        pg: Option<&OpenMuPg>,
        catalog: &OpenMuCatalog,
        overrides: &HashMap<(String, String), String>,
        force: bool,
    ) -> Result<LiveMapSnapshot, String> {
        self.get_or_fetch(force, || async {
            fetch_live_map_uncached(openmu, pg, catalog, overrides).await
        })
        .await
    }
}

pub fn group_players_by_map(players: &[LiveMapPlayer]) -> Vec<LiveMapGroup> {
    let mut by_map: BTreeMap<i32, LiveMapGroup> = BTreeMap::new();
    for p in players {
        let entry = by_map.entry(p.map_number).or_insert_with(|| LiveMapGroup {
            map_number: p.map_number,
            map_name_zh: p.map_name_zh.clone(),
            map_name_raw: p.map_name_raw.clone(),
            player_count: 0,
            players: Vec::new(),
        });
        entry.player_count += 1;
        entry.players.push(p.clone());
    }

    let mut groups: Vec<LiveMapGroup> = by_map.into_values().collect();
    for g in &mut groups {
        g.players.sort_by(|a, b| {
            b.level
                .cmp(&a.level)
                .then_with(|| a.character_name.cmp(&b.character_name))
        });
    }
    groups.sort_by(|a, b| {
        b.player_count
            .cmp(&a.player_count)
            .then_with(|| a.map_number.cmp(&b.map_number))
    });
    groups
}

async fn fetch_live_map_uncached(
    openmu: &OpenMuClient,
    pg: Option<&OpenMuPg>,
    catalog: &OpenMuCatalog,
    overrides: &HashMap<(String, String), String>,
) -> Result<LiveMapSnapshot, String> {
    let now = Utc::now();
    let fetched_at_bj = now
        .with_timezone(&beijing_offset())
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    let fetched_at_unix = now.timestamp();

    let map_name_by_num: HashMap<i32, String> = catalog
        .maps
        .iter()
        .map(|m| (m.number, m.raw_name.clone()))
        .collect();

    // 通道 1（高精度首选）：OpenMU MCP players_list，读取游戏进程内存中的实时坐标
    if openmu.has_mcp_url() {
        if let Ok(mcp_players) = openmu.mcp_list_live_players().await {
            let char_names: Vec<String> = mcp_players
                .iter()
                .filter_map(|p| p.character.clone())
                .filter(|s| !s.is_empty())
                .collect();
            let pg_map: HashMap<String, PgOnlineCharInfo> = if let Some(pg_client) = pg {
                pg_client
                    .list_online_characters_by_names(&char_names)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .map(|c| (c.name.to_ascii_lowercase(), c))
                    .collect()
            } else {
                HashMap::new()
            };

            let mut players = Vec::with_capacity(mcp_players.len());
            for mp in mcp_players {
                let char_name = mp
                    .character
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("(选人界面) {}", mp.account));
                let pg_info = pg_map.get(&char_name.to_ascii_lowercase());
                let map_num = mp
                    .map
                    .or_else(|| pg_info.and_then(|c| c.map_number))
                    .unwrap_or(-1);
                let map_raw = map_name_by_num
                    .get(&map_num)
                    .cloned()
                    .or_else(|| pg_info.and_then(|c| c.map_name.clone()))
                    .unwrap_or_else(|| {
                        if map_num >= 0 {
                            format!("Map #{map_num}")
                        } else {
                            "选人界面".to_string()
                        }
                    });
                let map_zh = if map_num < 0 {
                    "选人界面 / 大厅".to_string()
                } else {
                    map_name_zh_with(Some(&map_raw), overrides)
                };

                players.push(LiveMapPlayer {
                    character_name: char_name,
                    login_name: mp.account,
                    class_zh: pg_info
                        .map(|c| class_name_zh(&c.class_name).to_string())
                        .unwrap_or_else(|| "-".to_string()),
                    level: mp.level.or_else(|| pg_info.map(|c| c.level)).unwrap_or(0),
                    master_level: pg_info.map(|c| c.master_level).unwrap_or(0),
                    resets: pg_info.map(|c| c.resets).unwrap_or(0),
                    map_number: map_num,
                    map_name_zh: map_zh,
                    map_name_raw: map_raw,
                    x: mp
                        .x
                        .or_else(|| pg_info.map(|c| c.position_x as i32))
                        .unwrap_or(0)
                        .clamp(0, 255) as u8,
                    y: mp
                        .y
                        .or_else(|| pg_info.map(|c| c.position_y as i32))
                        .unwrap_or(0)
                        .clamp(0, 255) as u8,
                    hero_state_zh: pg_info
                        .map(|c| hero_state_label(c.hero_state).to_string())
                        .unwrap_or_else(|| "正常".to_string()),
                    guild_name: pg_info
                        .and_then(|c| c.guild_name.clone())
                        .unwrap_or_default(),
                    server_label: if mp.server_id >= 0 {
                        format!("{} 线", mp.server_id + 1)
                    } else {
                        "-".to_string()
                    },
                    coord_live: mp.live_data_available && mp.x.is_some() && mp.y.is_some(),
                });
            }

            let total_online = players.len();
            let maps = group_players_by_map(&players);
            return Ok(LiveMapSnapshot {
                fetched_at_bj,
                fetched_at_unix,
                source: "mcp".to_string(),
                source_label_zh: "内存实时坐标 (MCP)".to_string(),
                total_online,
                maps,
                players,
                throttled: false,
                cooldown_remaining_secs: 0,
                note: None,
            });
        }
    }

    // 通道 2（零改造默认方案）：OpenMU Operator /api/status (playersList) + PG 单次 ANY($1) 查询
    if openmu.has_operator_key() {
        let status = openmu.operator_server_status().await?;
        let names = status.players_list;
        if let Some(pg_client) = pg {
            let pg_chars = pg_client.list_online_characters_by_names(&names).await?;
            let by_name: HashMap<String, PgOnlineCharInfo> = pg_chars
                .into_iter()
                .map(|c| (c.name.to_ascii_lowercase(), c))
                .collect();

            let mut players = Vec::with_capacity(names.len());
            for name in &names {
                if let Some(c) = by_name.get(&name.to_ascii_lowercase()) {
                    let map_num = c.map_number.unwrap_or(0);
                    let map_raw = c
                        .map_name
                        .clone()
                        .or_else(|| map_name_by_num.get(&map_num).cloned())
                        .unwrap_or_else(|| format!("Map #{map_num}"));
                    let map_zh = map_name_zh_with(Some(&map_raw), overrides);
                    players.push(LiveMapPlayer {
                        character_name: c.name.clone(),
                        login_name: c.login_name.clone(),
                        class_zh: class_name_zh(&c.class_name).to_string(),
                        level: c.level,
                        master_level: c.master_level,
                        resets: c.resets,
                        map_number: map_num,
                        map_name_zh: map_zh,
                        map_name_raw: map_raw,
                        x: c.position_x.clamp(0, 255) as u8,
                        y: c.position_y.clamp(0, 255) as u8,
                        hero_state_zh: hero_state_label(c.hero_state).to_string(),
                        guild_name: c.guild_name.clone().unwrap_or_default(),
                        server_label: "在线".to_string(),
                        coord_live: false,
                    });
                } else {
                    players.push(LiveMapPlayer {
                        character_name: name.clone(),
                        login_name: String::new(),
                        class_zh: "-".to_string(),
                        level: 0,
                        master_level: 0,
                        resets: 0,
                        map_number: -1,
                        map_name_zh: "未同步位置".to_string(),
                        map_name_raw: String::new(),
                        x: 0,
                        y: 0,
                        hero_state_zh: "正常".to_string(),
                        guild_name: String::new(),
                        server_label: "在线".to_string(),
                        coord_live: false,
                    });
                }
            }

            let total_online = players.len().max(status.players.max(0) as usize);
            let maps = group_players_by_map(&players);
            return Ok(LiveMapSnapshot {
                fetched_at_bj,
                fetched_at_unix,
                source: "status_pg".to_string(),
                source_label_zh: "实时在线名单 · 最近存档坐标".to_string(),
                total_online,
                maps,
                players,
                throttled: false,
                cooldown_remaining_secs: 0,
                note: Some("当前通过 Operator API 获取实时在线角色名单，并结合 PostgreSQL 读取最近一次切图/自动存盘坐标；如需毫秒级实时移动坐标，可在 OpenMU 启用 MCP 并在 .env 开启 OPENMU_MCP_ENABLED=true。".to_string()),
            });
        } else {
            let players: Vec<LiveMapPlayer> = names
                .into_iter()
                .map(|name| LiveMapPlayer {
                    character_name: name,
                    login_name: String::new(),
                    class_zh: "-".to_string(),
                    level: 0,
                    master_level: 0,
                    resets: 0,
                    map_number: -1,
                    map_name_zh: "未配置 PG（无地图坐标）".to_string(),
                    map_name_raw: String::new(),
                    x: 0,
                    y: 0,
                    hero_state_zh: "正常".to_string(),
                    guild_name: String::new(),
                    server_label: "在线".to_string(),
                    coord_live: false,
                })
                .collect();
            let total_online = players.len();
            let maps = group_players_by_map(&players);
            return Ok(LiveMapSnapshot {
                fetched_at_bj,
                fetched_at_unix,
                source: "status_only".to_string(),
                source_label_zh: "实时在线名单（未连接 PG）".to_string(),
                total_online,
                maps,
                players,
                throttled: false,
                cooldown_remaining_secs: 0,
                note: Some("未配置 OPENMU_PG_URL，仅展示在线角色名，无法查询地图与坐标。".to_string()),
            });
        }
    }

    // 未配置 Operator Key：退化为仅展示在线总数与配置提示
    let total_online = openmu
        .status()
        .await
        .map(|s| s.players.max(0) as usize)
        .unwrap_or(0);
    Ok(LiveMapSnapshot {
        fetched_at_bj,
        fetched_at_unix,
        source: "unconfigured".to_string(),
        source_label_zh: "未配置 Operator API".to_string(),
        total_online,
        maps: vec![],
        players: vec![],
        throttled: false,
        cooldown_remaining_secs: 0,
        note: Some("请在 .env 中配置 OPENMU_OPERATOR_KEY（需 OpenMU Operator/Viewer 权限）以获取实时在线玩家名单与各地图分布；若同时启用 OpenMU MCP，可设置 OPENMU_MCP_ENABLED=true 获取实时移动坐标。".to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    fn sample_player(name: &str, map_number: i32, map_zh: &str, x: u8, y: u8) -> LiveMapPlayer {
        LiveMapPlayer {
            character_name: name.to_string(),
            login_name: name.to_lowercase(),
            class_zh: "骑士".to_string(),
            level: 300,
            master_level: 0,
            resets: 1,
            map_number,
            map_name_zh: map_zh.to_string(),
            map_name_raw: map_zh.to_string(),
            x,
            y,
            hero_state_zh: "正常".to_string(),
            guild_name: String::new(),
            server_label: "1线".to_string(),
            coord_live: true,
        }
    }

    #[tokio::test]
    async fn live_map_cache_respects_ttl_and_3s_force_refresh_cooldown() {
        let svc = LiveMapService::with_timings(Duration::from_secs(5), Duration::from_secs(3));
        let calls = Arc::new(AtomicUsize::new(0));

        let make_snap = |n: usize| LiveMapSnapshot {
            fetched_at_bj: "2026-06-07 20:00:00".to_string(),
            fetched_at_unix: 1_780_000_000,
            source: "mcp".to_string(),
            source_label_zh: "内存实时坐标".to_string(),
            total_online: n,
            maps: vec![],
            players: vec![],
            throttled: false,
            cooldown_remaining_secs: 0,
            note: None,
        };

        let c1 = calls.clone();
        let s1 = svc
            .get_or_fetch(false, move || async move {
                let n = c1.fetch_add(1, Ordering::SeqCst) + 1;
                Ok(make_snap(n))
            })
            .await
            .unwrap();
        assert_eq!(s1.total_online, 1);
        assert!(!s1.throttled);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let c2 = calls.clone();
        let s2 = svc
            .get_or_fetch(false, move || async move {
                c2.fetch_add(1, Ordering::SeqCst);
                Ok(make_snap(99))
            })
            .await
            .unwrap();
        assert_eq!(s2.total_online, 1);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let c3 = calls.clone();
        let s3 = svc
            .get_or_fetch(true, move || async move {
                c3.fetch_add(1, Ordering::SeqCst);
                Ok(make_snap(99))
            })
            .await
            .unwrap();
        assert_eq!(s3.total_online, 1);
        assert!(s3.throttled);
        assert!(s3.cooldown_remaining_secs >= 1);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn live_map_groups_players_by_map_sorted_by_population_desc() {
        let players = vec![
            sample_player("A", 0, "勇者大陆", 125, 125),
            sample_player("B", 2, "冰风谷", 210, 40),
            sample_player("C", 2, "冰风谷", 212, 42),
            sample_player("D", 2, "冰风谷", 214, 45),
            sample_player("E", 3, "仙踪林", 174, 111),
            sample_player("F", 3, "仙踪林", 176, 112),
        ];
        let groups = group_players_by_map(&players);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].map_number, 2);
        assert_eq!(groups[0].player_count, 3);
        assert_eq!(groups[1].map_number, 3);
        assert_eq!(groups[1].player_count, 2);
        assert_eq!(groups[2].map_number, 0);
        assert_eq!(groups[2].player_count, 1);
    }
}
