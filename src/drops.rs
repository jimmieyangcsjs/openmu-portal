use axum::extract::State;
use axum::http::{header, HeaderMap};
use axum::response::{Html, IntoResponse};
use std::sync::Arc;

use crate::handlers::{get_player_session, make_ctx, AppState};
use crate::icons;
use crate::views;

const DROPS_DATA_JSON: &str = include_str!("../static/drops_data.json");
const DROPS_JS: &str = include_str!("../static/drops.js");

pub async fn drops_data_get() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        DROPS_DATA_JSON,
    )
}

pub async fn drops_js_get() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        DROPS_JS,
    )
}

pub async fn drops_page_get(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Html<String> {
    let sess = get_player_session(&state, &headers);
    let settings = state.db.get_effective_settings(&state.cfg).await;
    let ctx = make_ctx(&settings, "drops", "掉落与图鉴", sess.as_ref());
    Html(views::layout(&ctx, &drops_page_body()))
}

pub fn drops_page_body() -> String {
    format!(
        r#"<div class="drops-app" id="drops-app">
  <div class="page-head">
    <div>
      <h1>{}<span>掉落与装备图鉴</span></h1>
      <p>结合 OpenMU Season 6 默认掉落与本服最新定制规则（昆顿 +1～+5 / 金银箱最高 6 条卓越 70%、精华药水 255 叠加、长效持久 Buff）。</p>
    </div>
    <div class="inline-form">
      <a class="btn btn-sm btn-primary" href="/settings#xshop">{}<span>当前设置与 X 店</span></a>
      <a class="btn btn-sm" href="/events">{}<span>活动排期</span></a>
    </div>
  </div>

  <div class="grid grid-5 drops-kpis" id="drops-kpis" aria-label="图鉴数据概览">
    <div class="stat-card"><div class="label">地图 / 刷怪</div><div class="value gold">--</div></div>
    <div class="stat-card"><div class="label">收录物品</div><div class="value">--</div></div>
    <div class="stat-card"><div class="label">远古套装</div><div class="value drops-sky">--</div></div>
    <div class="stat-card"><div class="label">镶宝 / 380级</div><div class="value drops-blue">--</div></div>
    <div class="stat-card"><div class="label">宝箱掉落组</div><div class="value amber">--</div></div>
  </div>

  <div class="drops-tabs" role="tablist" aria-label="掉落与图鉴分类">
    <button type="button" role="tab" class="drops-tab active" data-tab="drop" aria-selected="true">{}<span>地图与怪物掉落</span></button>
    <button type="button" role="tab" class="drops-tab" data-tab="sets" aria-selected="false">{}<span>远古套装与属性</span></button>
    <button type="button" role="tab" class="drops-tab" data-tab="items" aria-selected="false">{}<span>装备图鉴与反查</span></button>
    <button type="button" role="tab" class="drops-tab" data-tab="options" aria-selected="false">{}<span>词条与强化属性</span></button>
    <button type="button" role="tab" class="drops-tab" data-tab="special" aria-selected="false">{}<span>全局与专属掉落</span></button>
    <button type="button" role="tab" class="drops-tab" data-tab="boxes" aria-selected="false">{}<span>宝箱与礼盒</span></button>
  </div>

  <div class="card drops-controls">
    <div class="drops-toolbar">
      <div class="drops-search-wrap">
        <span class="drops-search-ico">{}</span>
        <input id="drops-q" type="search" placeholder="搜索地图 / 怪物 / 装备 / 套装 / 属性（如：龙王、卓越、双倍、祝福宝石、冰之指环、勇者大陆）..." autocomplete="off">
      </div>
      <select id="drops-map-filter" aria-label="筛选地图">
        <option value="">全部地图</option>
      </select>
      <select id="drops-class-filter" aria-label="筛选职业" style="display:none">
        <option value="">全部职业</option>
        <option value="剑士">剑士</option>
        <option value="法师">法师</option>
        <option value="弓箭手">弓箭手</option>
        <option value="魔剑士">魔剑士</option>
        <option value="圣导师">圣导师</option>
        <option value="召唤术士">召唤术士</option>
        <option value="格斗家">格斗家</option>
      </select>
      <button type="button" class="btn btn-sm" id="drops-expand-all">展开全部</button>
      <button type="button" class="btn btn-sm" id="drops-collapse-all">收起全部</button>
      <span class="drops-count" id="drops-count">正在载入图鉴数据…</span>
    </div>

    <div class="drops-legend" id="drops-legend" aria-label="品质与类别图例筛选">
      <span class="drops-legend-title">颜色筛选：</span>
      <button type="button" class="dchip dc-exc" data-f="exc"><span class="dot"></span>卓越 0.01%</button>
      <button type="button" class="dchip dc-anc" data-f="anc"><span class="dot"></span>远古套装底子（套）</button>
      <button type="button" class="dchip dc-jwl" data-f="jwl"><span class="dot"></span>宝石 0.1%</button>
      <button type="button" class="dchip dc-jry" data-f="jry"><span class="dot"></span>首饰/指环</button>
      <button type="button" class="dchip dc-sck" data-f="sck"><span class="dot"></span>镶宝装备</button>
      <button type="button" class="dchip dc-g380" data-f="g380"><span class="dot"></span>380级守护</button>
      <button type="button" class="dchip dc-skl" data-f="skl"><span class="dot"></span>技能/羊皮卷</button>
      <button type="button" class="dchip dc-wp" data-f="wp"><span class="dot"></span>武器</button>
      <button type="button" class="dchip dc-ar" data-f="ar"><span class="dot"></span>防具</button>
      <button type="button" class="dchip dc-sh" data-f="sh"><span class="dot"></span>盾牌</button>
      <button type="button" class="dchip dc-ot" data-f="ot"><span class="dot"></span>药水/杂物</button>
    </div>

    <div class="drops-quick-pills" id="drops-quick-pills" style="display:none"></div>

    <div class="drops-rule-note">
      {}<span><strong>提示：</strong>点击任意物品标签即可弹出<strong>属性详情与 +0～+15 强化预览</strong>；带 <span class="drops-sup">套</span> 蓝标表示属于远古套装底子（默认仅赤色要塞等专属奖励产出套装属性）。野外怪物：金币 <b>50%</b>、普通 <b>30%</b>（怪Lv-12 &lt; DropLv ≤ 怪Lv）、宝石组 <b>0.1%</b>、卓越 <b>0.01%</b>（最多 2 条）；<strong>本服定制：昆顿 +1～+5 与金/银箱最高 6 条卓越（追加率 70%，平均 4.5 条）</strong>，详见 <a href="/settings">当前设置 →</a></span>
    </div>
  </div>

  <div id="drops-content" class="drops-content">
    <div class="empty">正在载入 OpenMU 掉落与装备图鉴数据…</div>
  </div>

  <dialog id="drops-item-dialog" class="drops-dialog" closedby="any" aria-labelledby="did-title">
    <div class="drops-dialog-head">
      <div>
        <h2 id="did-title">物品详情</h2>
        <div class="drops-dialog-sub" id="did-sub"></div>
      </div>
      <button type="button" class="btn btn-sm" id="did-close" aria-label="关闭详情">关闭</button>
    </div>
    <div id="did-body" class="drops-dialog-body"></div>
  </dialog>
</div>
<script src="/static/drops.js"></script>"#,
        icons::book(20),
        icons::sliders(14),
        icons::calendar(14),
        icons::map_pin(15),
        icons::layers(15),
        icons::search(15),
        icons::sparkles(15),
        icons::shield(15),
        icons::package(15),
        icons::search(15),
        icons::info(15),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::EffectiveSettings;
    use crate::views::LayoutCtx;

    #[test]
    fn drops_page_never_renders_game_domain_or_port() {
        let settings = EffectiveSettings {
            site_title: "测试门户".to_string(),
            game_domain: "secret.internal.example".to_string(),
            game_port: 55901,
            client_download_url: None,
            client_version: "S6".to_string(),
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
        };
        let ctx = LayoutCtx {
            settings: &settings,
            active: "drops",
            player_login: None,
            player_csrf: None,
            title: "掉落与图鉴",
        };
        let html = views::layout(&ctx, &drops_page_body());
        assert!(html.contains("/static/drops.js"));
        assert!(html.contains("远古套装与属性"));
        assert!(!html.contains("secret.internal.example"));
        assert!(!html.contains("55901"));
    }

    #[test]
    fn drops_data_json_valid_and_has_sets_and_options() {
        let val: serde_json::Value = serde_json::from_str(DROPS_DATA_JSON).expect("valid drops JSON");
        assert!(val["maps"].as_array().unwrap().len() >= 50);
        assert!(val["items"].as_array().unwrap().len() >= 450);
        assert_eq!(val["sets"].as_array().unwrap().len(), 38);
        assert_eq!(val["options"]["socket"].as_array().unwrap().len(), 6);
        assert!(!val["options"]["harmony"].as_array().unwrap().is_empty());
        assert!(!val["options"]["guardian"].as_array().unwrap().is_empty());
        assert!(!val["options"]["excellent"].as_array().unwrap().is_empty());
        assert_eq!(val["server_overrides"]["currency_name"], "小霸王币");
        assert_eq!(val["server_overrides"]["boxes_exc_max"], 6);
        assert_eq!(val["server_overrides"]["boxes_exc_chance"], 0.7);
        let custom_boxes = val["boxes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["custom"].as_bool() == Some(true))
            .count();
        assert_eq!(custom_boxes, 7, "expected Kundun +1..+5 + Golden + Silver boxes");
        assert!(!DROPS_DATA_JSON.contains("secret.internal.example"));
    }
}
