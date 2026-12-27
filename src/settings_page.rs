use axum::extract::State;
use axum::http::{header, HeaderMap};
use axum::response::{Html, IntoResponse};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::handlers::{get_player_session, make_ctx, AppState};
use crate::i18n::format_number;
use crate::icons;
use crate::pg::LiveSettingsOverlay;
use crate::views::{self, esc};

const SERVER_SETTINGS_JSON: &str = include_str!("../static/server_settings.json");
const SETTINGS_JS: &str = include_str!("../static/settings.js");
const LIVE_CACHE_TTL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedSettingsPayload {
    pub json: Value,
    pub is_live: bool,
}

fn escape_script_json(raw: &str) -> String {
    raw.replace("</", "<\\/")
        .replace("<!--", "<\\!--")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

pub fn base_settings_json() -> Value {
    serde_json::from_str(SERVER_SETTINGS_JSON).expect("bundled static/server_settings.json must be valid JSON")
}

/// 将实时 PostgreSQL 读取到的服规 / X 店在售数与价格叠加到内置快照（不覆盖缺失译文）。
pub fn apply_live_overlay(mut data: Value, ov: &LiveSettingsOverlay) -> Value {
    if let Some(pt) = data.get_mut("playtime_reward").and_then(Value::as_object_mut) {
        if let Some(active) = ov.playtime_active {
            pt.insert("enabled".to_string(), Value::Bool(active));
        }
        if let Some(points) = ov.playtime_points {
            pt.insert("points".to_string(), Value::from(points));
        }
        if let Some(mins) = ov.playtime_interval_minutes {
            pt.insert("interval_minutes".to_string(), Value::from(mins));
        }
        if let Some(off) = ov.playtime_include_offline {
            pt.insert("include_offline_leveling".to_string(), Value::Bool(off));
        }
    }

    if let Some(pots) = data.get_mut("potions_255").and_then(Value::as_array_mut) {
        for p in pots.iter_mut() {
            let g = p.get("g").and_then(Value::as_i64).unwrap_or(-1) as i16;
            let n = p.get("n").and_then(Value::as_i64).unwrap_or(-1) as i16;
            if let Some(&dur) = ov.potion_durabilities.get(&(g, n)) {
                if let Some(obj) = p.as_object_mut() {
                    obj.insert("dur".to_string(), Value::from(dur));
                }
            }
        }
    }

    if let Some(bx) = data.get_mut("box_exc_override").and_then(Value::as_object_mut) {
        if let Some(max_opts) = ov.box_exc_max {
            bx.insert("exc_max".to_string(), Value::from(max_opts));
        }
        if let Some(chance) = ov.box_exc_chance {
            bx.insert("exc_chance".to_string(), Value::from(chance));
        }
    }

    if let Some(xshop) = data.get_mut("xshop").and_then(Value::as_object_mut) {
        if let Some(cnt) = ov.xshop_for_sale_total {
            xshop.insert("total_packages".to_string(), Value::from(cnt));
        }
        if let Some(gift_cnt) = ov.xshop_giftable_count {
            xshop.insert("live_giftable_count".to_string(), Value::from(gift_cnt));
        }
        if let Some(wcoin_cnt) = ov.xshop_wcoin_count {
            if let Some(cur) = data.get_mut("currency").and_then(Value::as_object_mut) {
                cur.insert("wcoin_enabled".to_string(), Value::Bool(wcoin_cnt > 0));
                cur.insert("single_currency_mode".to_string(), Value::Bool(wcoin_cnt == 0));
            }
        }
        // Apply any live price updates keyed by PriceSequence
        if !ov.xshop_prices.is_empty() {
            if let Some(pkgs) = data
                .get_mut("xshop")
                .and_then(|v| v.get_mut("packages"))
                .and_then(Value::as_array_mut)
            {
                for pkg in pkgs.iter_mut() {
                    let mut min_p: Option<i64> = None;
                    let mut max_p: Option<i64> = None;
                    if let Some(opts) = pkg.get_mut("options").and_then(Value::as_array_mut) {
                        for opt in opts.iter_mut() {
                            if let Some(pseq) = opt.get("price_seq").and_then(Value::as_i64) {
                                if let Some(&live_price) = ov.xshop_prices.get(&(pseq as i32)) {
                                    if let Some(obj) = opt.as_object_mut() {
                                        obj.insert("price".to_string(), Value::from(live_price));
                                    }
                                }
                            }
                            if let Some(p) = opt.get("price").and_then(Value::as_i64) {
                                min_p = Some(min_p.map_or(p, |m| m.min(p)));
                                max_p = Some(max_p.map_or(p, |m| m.max(p)));
                            }
                        }
                    }
                    if let Some(obj) = pkg.as_object_mut() {
                        if let Some(m) = min_p {
                            obj.insert("min_price".to_string(), Value::from(m));
                        }
                        if let Some(m) = max_p {
                            obj.insert("max_price".to_string(), Value::from(m));
                        }
                    }
                }
            }
        }
    }

    data
}

pub async fn load_effective_settings_payload(state: &AppState) -> CachedSettingsPayload {
    {
        let guard = state.settings_cache.lock().expect("settings cache poisoned");
        if let Some((payload, exp)) = guard.as_ref() {
            if *exp > Instant::now() {
                return payload.clone();
            }
        }
    }

    let base = base_settings_json();
    let payload = if let Some(ref pg) = state.pg {
        match pg.fetch_live_settings_overlay().await {
            Ok(ov) => CachedSettingsPayload {
                json: apply_live_overlay(base, &ov),
                is_live: true,
            },
            Err(e) => {
                tracing::warn!("实时读取服规/X店设置失败，回退内置快照：{e}");
                CachedSettingsPayload {
                    json: base,
                    is_live: false,
                }
            }
        }
    } else {
        CachedSettingsPayload {
            json: base,
            is_live: false,
        }
    };

    let mut guard = state.settings_cache.lock().expect("settings cache poisoned");
    *guard = Some((payload.clone(), Instant::now() + LIVE_CACHE_TTL));
    payload
}

pub async fn settings_js_get() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        SETTINGS_JS,
    )
}

pub async fn settings_data_get(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let payload = load_effective_settings_payload(&state).await;
    Json(serde_json::json!({
        "source": if payload.is_live { "live_pg" } else { "snapshot" },
        "data": payload.json,
    }))
}

pub async fn settings_page_get(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Html<String> {
    let sess = get_player_session(&state, &headers);
    let site_settings = state.db.get_effective_settings(&state.cfg).await;
    let payload = load_effective_settings_payload(&state).await;
    let ctx = make_ctx(&site_settings, "settings", "当前设置与 X 店", sess.as_ref());
    Html(views::layout(&ctx, &settings_page_body(&payload.json, payload.is_live)))
}

pub fn settings_page_body(data: &Value, is_live: bool) -> String {
    let cur_name = data["currency"]["name"].as_str().unwrap_or("小霸王币");
    let client_ver = data["client_version"].as_str().unwrap_or("v1.0.5");
    let server_branch = data["server_branch"].as_str().unwrap_or("OpenMU-YANG");
    let pt_enabled = data["playtime_reward"]["enabled"].as_bool().unwrap_or(true);
    let pt_points = data["playtime_reward"]["points"].as_i64().unwrap_or(30);
    let pt_mins = data["playtime_reward"]["interval_minutes"].as_i64().unwrap_or(60);
    let pt_offline = data["playtime_reward"]["include_offline_leveling"].as_bool().unwrap_or(false);
    let exc_max = data["box_exc_override"]["exc_max"].as_i64().unwrap_or(6);
    let exc_chance_pct = (data["box_exc_override"]["exc_chance"].as_f64().unwrap_or(0.7) * 100.0).round() as i64;
    let exc_avg = data["box_exc_override"]["avg_options"].as_f64().unwrap_or(4.5);
    let total_pkgs = data["xshop"]["total_packages"].as_i64().unwrap_or(98);
    let total_opts = data["xshop"]["total_options"].as_i64().unwrap_or(130);
    let gift_caveat = data["xshop"]["gifting_caveat"].as_str().unwrap_or("");
    let exp_rate = data["game_rates"]["experience_rate"].as_i64().unwrap_or(1);
    let master_exp_rate = data["game_rates"]["master_experience_rate"].as_i64().unwrap_or(1);
    let max_lv = data["game_rates"]["max_level"].as_i64().unwrap_or(400);
    let max_mlv = data["game_rates"]["max_master_level"].as_i64().unwrap_or(200);
    let max_chars = data["game_rates"]["max_characters_per_account"].as_i64().unwrap_or(5);
    let updated_at = data["updated_at"].as_str().unwrap_or("2026-12-27");

    let source_badge = if is_live {
        r#"<span class="badge badge-green">已连接实时库</span>"#
    } else {
        r#"<span class="badge badge-gold">配置快照</span>"#
    };

    // Build category tabs with package counts
    let mut cat_counts: HashMap<i64, usize> = HashMap::new();
    if let Some(pkgs) = data["xshop"]["packages"].as_array() {
        for p in pkgs {
            if let Some(cs) = p["cat_seq"].as_i64() {
                *cat_counts.entry(cs).or_insert(0) += 1;
            }
        }
    }
    let mut cat_tabs = format!(
        r#"<button type="button" role="tab" class="drops-tab xshop-cat-tab active" data-cat="all" aria-selected="true">全部商品 ({total_pkgs})</button>"#
    );
    if let Some(cats) = data["xshop"]["categories"].as_array() {
        for c in cats {
            let seq = c["seq"].as_i64().unwrap_or(0);
            let name = c["name"].as_str().unwrap_or("");
            let cnt = cat_counts.get(&seq).copied().unwrap_or(0);
            let _ = write!(
                cat_tabs,
                r#"<button type="button" role="tab" class="drops-tab xshop-cat-tab" data-cat="{seq}" aria-selected="false">{} ({cnt})</button>"#,
                esc(name)
            );
        }
    }

    // Potions list
    let mut potions_html = String::new();
    if let Some(pots) = data["potions_255"].as_array() {
        for p in pots {
            let g = p["g"].as_i64().unwrap_or(14);
            let n = p["n"].as_i64().unwrap_or(0);
            let zh = p["zh"].as_str().unwrap_or("");
            let dur = p["dur"].as_i64().unwrap_or(255);
            let _ = write!(
                potions_html,
                r#"<span class="jewel-pill"><span>{} <span class="mono muted">({g}/{n})</span></span><strong>{dur} 瓶/组</strong></span>"#,
                esc(zh)
            );
        }
    }

    // Exc distribution bar chart
    let mut dist_html = String::new();
    if let Some(dist) = data["box_exc_override"]["distribution"].as_array() {
        let max_pct = dist
            .iter()
            .filter_map(|d| d["pct"].as_f64())
            .fold(0.0_f64, f64::max)
            .max(1.0);
        for d in dist {
            let cnt = d["count"].as_i64().unwrap_or(1);
            let pct = d["pct"].as_f64().unwrap_or(0.0);
            let width = ((pct / max_pct) * 100.0).clamp(2.0, 100.0);
            let hi_cls = if cnt == exc_max { " full" } else { "" };
            let _ = write!(
                dist_html,
                r#"<div class="exc-dist-row{hi_cls}">
  <span class="exc-dist-k">{cnt} 条卓越</span>
  <div class="exc-dist-bar"><span style="width:{width:.1}%"></span></div>
  <span class="exc-dist-v mono">{pct:.2}%</span>
</div>"#
            );
        }
    }

    // Buff groups
    let mut buff_groups_html = String::new();
    if let Some(groups) = data["buff_rules"]["stop_by_death_groups"].as_array() {
        for g in groups {
            let _ = write!(buff_groups_html, r#"<li>{}</li>"#, esc(g.as_str().unwrap_or("")));
        }
    }

    // Changelog
    let mut cl_html = String::new();
    if let Some(items) = data["changelog"].as_array() {
        for it in items {
            let scope = it["scope"].as_str().unwrap_or("更新");
            let tag = it["tag"].as_str().unwrap_or("");
            let title = it["title"].as_str().unwrap_or("");
            let detail = it["detail"].as_str().unwrap_or("");
            let b_cls = if scope == "客户端" {
                "badge-blue"
            } else if scope == "掉落定制" {
                "badge-amber"
            } else {
                "badge-green"
            };
            let _ = write!(
                cl_html,
                r#"<article class="drops-subcard">
  <div class="inline-form" style="margin-bottom:6px;gap:6px">
    <span class="badge {b_cls}">{}</span>
    <span class="badge badge-gray mono">{}</span>
  </div>
  <h4>{}</h4>
  <p class="muted" style="margin:0;font-size:0.84rem">{}</p>
</article>"#,
                esc(scope),
                esc(tag),
                esc(title),
                esc(detail)
            );
        }
    }

    let raw_json = escape_script_json(&serde_json::to_string(data).unwrap_or_else(|_| "{}".to_string()));

    let pt_desc = if pt_enabled {
        format!(
            "每 <strong>{pt_mins} 分钟</strong>赠送 <strong>{} {cur_name}</strong>（{}）",
            format_number(pt_points),
            if pt_offline { "含离线挂机" } else { "仅真实在线" }
        )
    } else {
        "当前已暂停在线挂机赠币".to_string()
    };

    format!(
        r#"<div class="drops-app" id="settings-app">
  <script type="application/json" id="settings-data-json">{raw_json}</script>

  <div class="page-head">
    <div>
      <h1>{}<span>当前设置与 X 店清单</span> {source_badge}</h1>
      <p>汇总本服当前规则、客户端 <strong>{client_ver}</strong> / 服务端 <strong>{server_branch}</strong> 最新同步内容，以及游戏内 X 店全部在售商品（{updated_at} 更新）。</p>
    </div>
    <div class="inline-form">
      <a class="btn btn-sm" href="/drops#boxes">{}<span>宝箱掉落池</span></a>
      <a class="btn btn-sm btn-primary" href="/redeem">{}<span>兑换 {cur_name}</span></a>
    </div>
  </div>

  <div class="grid grid-5 drops-kpis" aria-label="核心设置概览">
    <div class="stat-card"><div class="label">统一积分货币</div><div class="value gold">{cur_name}</div><div class="sub">W币 C/P 已停用</div></div>
    <div class="stat-card"><div class="label">在线挂机赠币</div><div class="value green">{pt_points} / 时</div><div class="sub">仅真实在线发放</div></div>
    <div class="stat-card"><div class="label">X 店在售商品</div><div class="value">{total_pkgs} 款</div><div class="sub">共 {total_opts} 个规格档位</div></div>
    <div class="stat-card"><div class="label">宝箱卓越上限</div><div class="value drops-exc-txt">{exc_max} 条 ({exc_chance_pct}%)</div><div class="sub">平均 {exc_avg:.1} 条 / 7 个宝箱</div></div>
    <div class="stat-card"><div class="label">精华药水堆叠</div><div class="value amber">255 瓶</div><div class="sub">单格 255 瓶不占包</div></div>
  </div>

  <div class="grid grid-2" style="margin-bottom:18px">
    <section class="card gold" style="margin-bottom:0">
      <div class="card-head"><h2>{}<span>单币制经济与挂机规则</span></h2><span class="badge badge-gold">公益单币制</span></div>
      <ul class="drops-opt-list" style="gap:7px">
        <li><strong>统一货币「{cur_name}」</strong>：全服商城与兑换码统一使用 <strong>{cur_name}</strong>（原哥布林点数/哥布林币），已停用并清空 W币C / W币P。</li>
        <li><strong>在线时长奖励</strong>：{pt_desc}。</li>
        <li><strong>倍率与等级上限</strong>：经验倍率 <strong>{exp_rate}×</strong> · 大师经验 <strong>{master_exp_rate}×</strong> · 最高等级 <strong>Lv.{max_lv}</strong> · 大师 <strong>{max_mlv}</strong> · 每账号最多 <strong>{max_chars}</strong> 个角色。</li>
        <li><strong>洗点与限时规范</strong>：X 店已下架全部洗点果实（请前往<a href="/account">个人中心</a>使用免费零误差守恒洗点）；限时装备/宠物/饰品统一为 <strong>30 天</strong>单规格。</li>
        <li><strong>中文命名支持</strong>：角色名 UTF-8 ≤10 字节（最多 <strong>3 个汉字</strong>），战盟名 ≤8 字节（最多 <strong>2 个汉字</strong>）。</li>
      </ul>
    </section>

    <section class="card" style="margin-bottom:0">
      <div class="card-head"><h2>{}<span>长效 Buff 持久化与 255 叠加药水</span></h2><span class="badge badge-green">已热生效</span></div>
      <ul class="drops-opt-list" style="gap:7px;margin-bottom:12px">
        <li><strong>真 7 天 / 30 天直发</strong>：已修复 OpenMU 32 位毫秒定时器 24.85 天溢出上限，商城购买 Buff 直接激活对应时长（同类型续期、同槽位替换）。</li>
        <li><strong>跨下线/重启持久化</strong>：生效中的 Buff 写入 <code>CharacterActiveEffect</code> 持久表，下线、换线与重启均不丢失。</li>
        <li><strong>17 种消耗 Buff 死亡不掉</strong>：
          <ul style="margin:4px 0 0;padding-inline-start:18px;color:var(--muted);font-size:0.82rem">{buff_groups_html}</ul>
        </li>
      </ul>
      <div class="drops-set-label">255 瓶堆叠药水清单</div>
      <div class="jewel-strip">{potions_html}</div>
    </section>
  </div>

  <section class="card" style="margin-bottom:18px">
    <div class="card-head">
      <h2>{}<span>宝箱卓越全属性定制（昆顿 +1～+5 / 金箱 / 银箱）</span></h2>
      <a class="btn btn-sm" href="/drops#boxes">{}<span>查看完整掉落池明细</span></a>
    </div>
    <div class="grid grid-2" style="align-items:center">
      <div>
        <p class="muted" style="margin-bottom:10px">常规野外怪物保持 Season 6 默认规则（金币 50% / 普通 30% / 宝石 0.1% / 卓越 0.01%）。以下 <strong>7 个宝箱掉落组</strong> 已开放最高 <strong>{exc_max} 条卓越属性</strong>：第 1 条 <strong>100% 必出</strong>，第 2～{exc_max} 条每条独立追加概率 <strong>{exc_chance_pct}%</strong>（平均 <strong>{exc_avg:.2} 条</strong>）。</p>
        <div class="drops-tags">
          <span class="dtag exc static">昆顿宝箱 +1</span>
          <span class="dtag exc static">昆顿宝箱 +2</span>
          <span class="dtag exc static">昆顿宝箱 +3</span>
          <span class="dtag exc static">昆顿宝箱 +4</span>
          <span class="dtag exc static">昆顿宝箱 +5</span>
          <span class="dtag jwl static">金箱 (14/123)</span>
          <span class="dtag ar static">银箱 (14/124)</span>
        </div>
      </div>
      <div class="drops-subcard">
        <h4>卓越词条数量概率分布（1 + Bin(5, 0.70)）</h4>
        <div class="exc-dist-list">{dist_html}</div>
      </div>
    </div>
  </section>

  <section class="card" id="xshop">
    <div class="card-head">
      <h2>{}<span>当前 X 店全部在售商品（{total_pkgs} 款 / {total_opts} 档）</span></h2>
      <span class="badge badge-gold">按 X 键打开 · 仅收{cur_name}</span>
    </div>

    <div class="drops-rule-note" style="margin-top:0;margin-bottom:12px">
      {}<span><strong>提示：</strong>{}</span>
    </div>

    <div class="drops-tabs" role="tablist" aria-label="X店商品分类">{cat_tabs}</div>

    <div class="drops-toolbar" style="margin-bottom:12px">
      <div class="drops-search-wrap">
        <span class="drops-search-ico">{}</span>
        <input id="xshop-q" type="search" placeholder="搜索商品名 / 效果说明 / 道具编号（如：印章、昆顿、14/70、钥匙、熊猫、翅膀）..." autocomplete="off">
      </div>
      <select id="xshop-spec" aria-label="筛选规格">
        <option value="all">全部规格</option>
        <option value="7d">含 7 天档</option>
        <option value="30d">含 30 天档</option>
        <option value="255">255 瓶/组</option>
        <option value="multi">多档可选</option>
        <option value="qty">永久/按次</option>
      </select>
      <select id="xshop-sort" aria-label="排序方式">
        <option value="default">默认分类顺序</option>
        <option value="price_asc">价格从低到高</option>
        <option value="price_desc">价格从高到低</option>
      </select>
      <button type="button" class="btn btn-sm" id="xshop-reset">清空筛选</button>
      <span class="drops-count" id="xshop-count">共 {total_pkgs} 款礼包</span>
    </div>

    <div id="xshop-table-wrap">
      <div class="empty">正在载入 X 店商品清单…</div>
    </div>
  </section>

  <section class="card">
    <div class="card-head">
      <h2>{}<span>近期客户端与服务端更新摘要</span></h2>
      <span class="badge badge-gray mono">{client_ver} · {server_branch}</span>
    </div>
    <div class="grid grid-3">{cl_html}</div>
  </section>
</div>
<script src="/static/settings.js"></script>"#,
        icons::sliders(20),
        icons::package(14),
        icons::ticket(14),
        icons::coins(16),
        icons::sparkles(16),
        icons::shield(16),
        icons::book(14),
        icons::package(16),
        icons::info(15),
        esc(gift_caveat),
        icons::search(15),
        icons::history(16),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::EffectiveSettings;
    use crate::views::LayoutCtx;

    fn test_site_settings() -> EffectiveSettings {
        EffectiveSettings {
            site_title: "测试门户".to_string(),
            game_domain: "secret.internal.example".to_string(),
            game_port: 55901,
            client_download_url: None,
            client_version: "v1.0.5".to_string(),
            banner_notice: None,
            allow_registration: true,
            allow_redeem: true,
            register_closed_message: String::new(),
            allow_stat_reset: true,
            daily_stat_reset_limit: 0,
            stat_reset_fee_type: "free".to_string(),
            stat_reset_fee_amount: 0,
            allow_batch_add_stats: true,
            allow_self_unstuck: true,
            allow_self_clear_pk: true,
            clear_pk_fee_type: "free".to_string(),
            clear_pk_fee_amount: 0,
            live_map_refresh_secs: 30,
            show_home_highlights: true,
        }
    }

    #[test]
    fn settings_json_valid_has_98_packages_and_zero_secrets() {
        let data = base_settings_json();
        assert_eq!(data["currency"]["name"], "小霸王币");
        assert_eq!(data["xshop"]["total_packages"], 98);
        assert_eq!(data["xshop"]["packages"].as_array().unwrap().len(), 98);
        assert_eq!(data["xshop"]["total_options"], 130);
        assert_eq!(data["box_exc_override"]["exc_max"], 6);
        assert!(!SERVER_SETTINGS_JSON.contains("secret.internal.example"));
        assert!(!SERVER_SETTINGS_JSON.contains("112.81.28.54"));
        assert!(!SERVER_SETTINGS_JSON.contains("10.0.0.100"));
    }

    #[test]
    fn settings_page_renders_xshop_and_never_leaks_game_domain_or_port() {
        let settings = test_site_settings();
        let ctx = LayoutCtx {
            settings: &settings,
            active: "settings",
            player_login: None,
            player_csrf: None,
            title: "当前设置与 X 店",
        };
        let data = base_settings_json();
        let html = views::layout(&ctx, &settings_page_body(&data, false));
        assert!(html.contains("/static/settings.js"));
        assert!(html.contains("小霸王币"));
        assert!(html.contains("98 款"));
        assert!(html.contains("经验印章"));
        assert!(html.contains("16.81%"));
        assert!(!html.contains("secret.internal.example"));
        assert!(!html.contains("55901"));
    }

    #[test]
    fn live_overlay_updates_playtime_durability_and_xshop_price() {
        let base = base_settings_json();
        let mut durs = HashMap::new();
        durs.insert((14, 70), 255);
        let mut prices = HashMap::new();
        prices.insert(9001, 188);
        let ov = LiveSettingsOverlay {
            playtime_active: Some(true),
            playtime_points: Some(40),
            playtime_interval_minutes: Some(60),
            playtime_include_offline: Some(false),
            potion_durabilities: durs,
            box_exc_max: Some(6),
            box_exc_chance: Some(0.75),
            xshop_for_sale_total: Some(98),
            xshop_giftable_count: Some(98),
            xshop_wcoin_count: Some(0),
            xshop_prices: prices,
        };
        let merged = apply_live_overlay(base, &ov);
        assert_eq!(merged["playtime_reward"]["points"], 40);
        assert_eq!(merged["box_exc_override"]["exc_chance"], 0.75);
        assert_eq!(merged["xshop"]["packages"][0]["options"][0]["price"], 188);
        assert_eq!(merged["xshop"]["packages"][0]["min_price"], 188);
    }
}
