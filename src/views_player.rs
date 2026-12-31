use std::collections::HashMap;
use std::fmt::Write as _;

use crate::catalog::NextResetPreview;
use crate::db::StatPresetRow;
use crate::i18n::{
    class_name_zh, coin_type_label, format_number, hero_state_label, map_name_zh_with,
};
use crate::icons;
use crate::pg::PgPlayerCharWorkbench;
use crate::snapshots::{DailyEarningsBucket, PeriodEarnings};
use crate::stats::{
    compute_conservation_reset, estimate_point_breakdown, evaluate_equipped_requirements,
    ClassStatMeta, StatDelta,
};
use crate::views::{esc, layout, LayoutCtx};

fn escape_script_json(raw: &str) -> String {
    raw.replace("</", "<\\/")
}

fn fee_label_zh(fee_type: &str, fee_amount: i32) -> String {
    if fee_amount <= 0 || fee_type.eq_ignore_ascii_case("free") {
        "免费".to_string()
    } else if fee_type.eq_ignore_ascii_case("Zen") {
        format!("{} Zen", format_number(fee_amount as i64))
    } else {
        format!("{} {}", format_number(fee_amount as i64), coin_type_label(fee_type))
    }
}

pub fn render_earnings_svg(buckets: &[DailyEarningsBucket]) -> String {
    if buckets.is_empty() {
        return r#"<div class="empty">暂无周期趋势数据。</div>"#.to_string();
    }
    let max_exp = buckets
        .iter()
        .map(|b| b.exp_gain)
        .max()
        .unwrap_or(0)
        .max(1);
    let w = 640.0_f64;
    let h = 210.0_f64;
    let pad_l = 16.0_f64;
    let pad_r = 16.0_f64;
    let pad_top = 26.0_f64;
    let pad_bot = 32.0_f64;
    let plot_w = w - pad_l - pad_r;
    let plot_h = h - pad_top - pad_bot;
    let n = buckets.len();
    let step = plot_w / (n as f64);
    let bar_w = (step * 0.56).clamp(8.0, 34.0);
    let label_stride = if n > 14 { 3 } else if n > 8 { 2 } else { 1 };

    let mut svg = format!(
        r##"<svg class="chart-svg" viewBox="0 0 {w} {h}" role="img" aria-label="周期经验与等级收益趋势图">"##
    );
    for i in 0..=2 {
        let y = pad_top + plot_h * (i as f64) / 2.0;
        let _ = write!(
            svg,
            r##"<line x1="{pad_l:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="#2e3b55" stroke-dasharray="4 4"/>"##,
            w - pad_r
        );
    }

    for (idx, b) in buckets.iter().enumerate() {
        let cx = pad_l + step * (idx as f64) + step / 2.0;
        let x = cx - bar_w / 2.0;
        let bh = (b.exp_gain as f64 / max_exp as f64) * plot_h;
        let draw_h = if b.exp_gain > 0 { bh.max(4.0) } else { 2.0 };
        let y = pad_top + plot_h - draw_h;
        let fill = if b.exp_gain > 0 { "#d4a84f" } else { "#334155" };
        let title = format!(
            "{}：经验 +{} · 等级 +{} · 金币变动 {}",
            b.label,
            format_number(b.exp_gain),
            b.level_gain,
            format_number(b.zen_delta)
        );
        let _ = write!(
            svg,
            r##"<g><title>{}</title><rect x="{x:.1}" y="{y:.1}" width="{bar_w:.1}" height="{draw_h:.1}" rx="4" fill="{fill}"/>"##,
            esc(&title)
        );
        if b.level_gain > 0 && (n <= 10 || idx % label_stride == 0) {
            let _ = write!(
                svg,
                r##"<text x="{cx:.1}" y="{:.1}" text-anchor="middle" fill="#e2e8f0" font-size="10" font-weight="600">+{}级</text>"##,
                (y - 5.0).max(12.0),
                b.level_gain
            );
        }
        if idx % label_stride == 0 || idx == n - 1 {
            let _ = write!(
                svg,
                r##"<text x="{cx:.1}" y="{:.1}" text-anchor="middle" fill="#94a3b8" font-size="10">{}</text>"##,
                h - 10.0,
                esc(&b.label)
            );
        }
        svg.push_str("</g>");
    }
    svg.push_str("</svg>");
    svg
}

#[allow(clippy::too_many_arguments)]
pub fn character_workbench_page(
    ctx: &LayoutCtx<'_>,
    csrf: &str,
    ch: &PgPlayerCharWorkbench,
    class_meta: &ClassStatMeta,
    earnings: &PeriodEarnings,
    presets: &[StatPresetRow],
    today_reset_used: i64,
    estimated_reset_points: i32,
    next_reset: Option<&NextResetPreview>,
    overrides: &HashMap<(String, String), String>,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let enc_name = urlencoding::encode(&ch.name);
    let class_zh = class_name_zh(&ch.class_name);
    let map_zh = map_name_zh_with(ch.map_name.as_deref(), overrides);
    let hero_zh = hero_state_label(ch.hero_state);
    let guild = ch.guild_name.as_deref().unwrap_or("无战盟");

    let reset_plan = compute_conservation_reset(class_meta, &ch.stats);
    let reset_target_delta = StatDelta {
        strength: reset_plan.new_strength,
        agility: reset_plan.new_agility,
        vitality: reset_plan.new_vitality,
        energy: reset_plan.new_energy,
        leadership: reset_plan.new_leadership,
    };
    let reset_conflicts =
        evaluate_equipped_requirements(&ch.equipped_reqs, &reset_target_delta, ch.stats.level);
    let breakdown = estimate_point_breakdown(
        class_meta,
        &ch.stats,
        ch.quest_bonus_points,
        estimated_reset_points,
    );

    let reset_fee_text = fee_label_zh(
        &ctx.settings.stat_reset_fee_type,
        ctx.settings.stat_reset_fee_amount,
    );
    let pk_fee_text = fee_label_zh(
        &ctx.settings.clear_pk_fee_type,
        ctx.settings.clear_pk_fee_amount,
    );
    let quota_limit = ctx.settings.daily_stat_reset_limit;
    let quota_text = if quota_limit <= 0 {
        format!("今日已用 {today_reset_used} 次（不限次数）")
    } else {
        let rem = (quota_limit as i64 - today_reset_used).max(0);
        format!("今日剩余 {rem} / {quota_limit} 次（北京时间每日重置）")
    };
    let quota_exhausted = quota_limit > 0 && today_reset_used >= quota_limit as i64;

    let mut body = String::new();
    let _ = write!(
        body,
        r#"<div class="page-head">
  <div>
    <h1>{}<span>{}</span> <span class="badge badge-gold">{}</span></h1>
    <p>等级 <strong>{}</strong> · 大师 <strong>{}</strong> · 转生 <strong>{}</strong> · 战盟：{} · 当前位置：{} ({}, {}) · 状态：{}</p>
  </div>
  <div class="inline-form">
    <a class="btn btn-sm" href="/characters/{enc_name}">{}<span>公开装备档案</span></a>
    <a class="btn btn-sm" href="/account">返回个人中心</a>
  </div>
</div>"#,
        icons::sword(22),
        esc(&ch.name),
        esc(&class_zh),
        ch.stats.level,
        ch.stats.master_level,
        ch.stats.resets,
        esc(guild),
        esc(&map_zh),
        ch.position_x,
        ch.position_y,
        esc(hero_zh),
        icons::shield(14)
    );

    if let Some(m) = ok {
        let _ = write!(
            body,
            r#"<div class="alert alert-ok" role="status">{}<span>{}</span></div>"#,
            icons::check_circle(18),
            esc(m)
        );
    }
    if let Some(m) = err {
        let _ = write!(
            body,
            r#"<div class="alert alert-err" role="alert">{}<span>{}</span></div>"#,
            icons::alert_circle(18),
            esc(m)
        );
    }

    // === 1. 周期收益总览 ===
    let tab_1d = if earnings.days == 1 { " active" } else { "" };
    let tab_7d = if earnings.days == 7 { " active" } else { "" };
    let tab_30d = if earnings.days == 30 { " active" } else { "" };
    let zen_sign = if earnings.total_zen_delta >= 0 { "+" } else { "" };
    let zen_cls = if earnings.total_zen_delta >= 0 { "green" } else { "amber" };
    let chart_svg = render_earnings_svg(&earnings.daily_buckets);

    let _ = write!(
        body,
        r#"<section class="card gold">
  <div class="card-head">
    <h2>{}<span>周期游戏收益分析</span></h2>
    <div class="tabs" style="margin:0">
      <a class="tab{tab_1d}" href="/account/characters/{enc_name}?period=1d">今日</a>
      <a class="tab{tab_7d}" href="/account/characters/{enc_name}?period=7d">近 7 天</a>
      <a class="tab{tab_30d}" href="/account/characters/{enc_name}?period=30d">近 30 天</a>
    </div>
  </div>
  <div class="grid grid-4" style="margin-bottom:14px">
    <div class="stat-card">
      <div class="label">成长收益（等级 / 转生）</div>
      <div class="value gold">+{} 级</div>
      <div class="sub">大师 +{} · 转生 +{} · 累计经验 +{}</div>
    </div>
    <div class="stat-card">
      <div class="label">财富净收益（金币 Zen）</div>
      <div class="value {zen_cls}">{zen_sign}{}</div>
      <div class="sub">背包 {} · 仓库 {}</div>
    </div>
    <div class="stat-card">
      <div class="label">周期兑换码与福利</div>
      <div class="value">{} 笔</div>
      <div class="sub">小霸王币 +{} · Zen +{} · 道具 {} 件{}</div>
    </div>
    <div class="stat-card">
      <div class="label">当前游戏内积分（小霸王币）</div>
      <div class="value gold" style="font-size:1.2rem">{}</div>
      <div class="sub">背包 {} Zen · 仓库 {} Zen · 自由点 {}</div>
    </div>
  </div>"#,
        icons::activity(18),
        earnings.level_delta.max(0),
        earnings.master_level_delta.max(0),
        earnings.resets_delta.max(0),
        format_number(earnings.exp_gain),
        format_number(earnings.total_zen_delta),
        format_number(earnings.inventory_zen_delta),
        format_number(earnings.vault_zen_delta),
        earnings.redeem_count,
        format_number(earnings.redeem_gp),
        format_number(earnings.redeem_zen),
        earnings.redeem_items_count,
        if earnings.redeem_wc_c > 0 || earnings.redeem_wc_p > 0 {
            format!("（历史游戏点数 +{} / 促销点数 +{}）", format_number(earnings.redeem_wc_c), format_number(earnings.redeem_wc_p))
        } else {
            String::new()
        },
        format_number(ch.goblin_points as i64),
        format_number(ch.inventory_money as i64),
        format_number(ch.vault_money as i64),
        format_number(ch.stats.level_up_points as i64)
    );

    if !earnings.has_enough_snapshots {
        let _ = write!(
            body,
            r#"<div class="alert alert-info">{}<span>已为您记录首条角色成长快照（共 {} 条）。系统每小时及访问个人中心时自动采样，累计 2 条以上快照后即可呈现完整的周期经验/金币变动曲线。</span></div>"#,
            icons::info(16),
            earnings.snapshot_count
        );
    } else if let (Some(ref f), Some(ref l)) = (&earnings.first_captured_bj, &earnings.last_captured_bj) {
        let _ = write!(
            body,
            r#"<div class="hint" style="margin-bottom:8px">统计窗口：{} ～ {}（共 {} 次采样快照，按北京时间分组）</div>"#,
            esc(f),
            esc(l),
            earnings.snapshot_count
        );
    }
    let _ = write!(body, r#"<div class="chart-box">{chart_svg}</div>"#);

    if !earnings.minigames.is_empty() {
        body.push_str(r#"<div style="margin-top:14px"><h3 style="margin:0 0 8px">副本与活动战绩（周期内）</h3><div class="grid grid-3">"#);
        for mg in &earnings.minigames {
            let _ = write!(
                body,
                r#"<div class="stat-card"><div class="label">{}</div><div class="value" style="font-size:1.2rem">{} 场</div><div class="sub">累计得分 {} · 最高单场 {}</div></div>"#,
                esc(&mg.kind_zh),
                mg.game_count,
                format_number(mg.total_score),
                format_number(mg.best_score as i64)
            );
        }
        body.push_str("</div></div>");
    }
    body.push_str("</section>");

    // === 2. 属性点守恒洗点 & 自助批量加点 ===
    let reset_confirm_msg = if reset_conflicts.is_empty() {
        format!(
            "确认对角色「{}」执行洗点？将精准回收 +{} 点（总可用自由点将变为 {}），1/2/3转及果实/转生点数完整保留。费用：{}。操作前请确保角色已离线。",
            ch.name,
            format_number(reset_plan.reclaimed_points as i64),
            format_number(reset_plan.new_level_up_points as i64),
            reset_fee_text
        )
    } else {
        let names: Vec<String> = reset_conflicts
            .iter()
            .take(5)
            .map(|c| c.item_name_zh.clone())
            .collect();
        format!(
            "提示：洗点后当前穿戴的 {} 件装备（如：{}）将暂时低于穿戴属性要求（需重新加点后恢复生效）。将精准回收 +{} 点，费用：{}。确认继续洗点吗？",
            reset_conflicts.len(),
            names.join("、"),
            format_number(reset_plan.reclaimed_points as i64),
            reset_fee_text
        )
    };

    body.push_str(r#"<div class="grid grid-2">"#);
    // 左：守恒洗点卡
    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head">
    <h2>{}<span>属性点重置（零误差守恒洗点）</span></h2>
    <span class="badge badge-gold">{}</span>
  </div>
  <p class="muted">采用<strong>守恒回收算法</strong>：逐项计算 <code>当前属性 - 职业初始值</code> 并全部返还至自由点数，自动完整保留 1转/2转/220英雄任务/3转赠送点数、果实点数及未来任意转生赠送点数，绝不少点或多点。</p>
  <div class="stat-breakdown">
    <div><span>当前总计可分配池</span><strong class="mono">{} 点</strong></div>
    <div><span>本次可回收点数</span><strong class="mono" style="color:var(--gold)">+{} 点</strong></div>
    <div><span>洗点后自由点数</span><strong class="mono" style="color:var(--green)">{} 点</strong></div>
    <div><span>组成参考</span><span class="muted">升级约 {} · 转职任务 {} · 果实 {} · 转生估 {} · 其它 {}</span></div>
  </div>
  <div class="inline-form" style="margin:10px 0;justify-content:space-between">
    <span class="badge badge-blue">{}</span>
    <span class="hint">与「一键切换预设」共享每日次数</span>
  </div>"#,
        icons::refresh(18),
        esc(&reset_fee_text),
        format_number(breakdown.current_total_spendable),
        format_number(reset_plan.reclaimed_points as i64),
        format_number(reset_plan.new_level_up_points as i64),
        breakdown.est_level_points,
        breakdown.est_quest_points,
        breakdown.est_fruit_net_points,
        breakdown.est_reset_points,
        breakdown.est_other_diff,
        esc(&quota_text)
    );

    if !reset_conflicts.is_empty() {
        body.push_str(r#"<div class="alert alert-err" style="margin-bottom:10px"><div><strong>穿戴装备需求提醒（A1）：</strong>洗点后以下装备需重新加点才满足穿戴需求：<ul class="gear-warn-list">"#);
        for c in &reset_conflicts {
            let _ = write!(
                body,
                r#"<li><strong>{}</strong>：{}</li>"#,
                esc(&c.item_name_zh),
                esc(&c.unmet.join("、"))
            );
        }
        body.push_str("</ul></div></div>");
    }

    if !ctx.settings.allow_stat_reset {
        body.push_str(r#"<div class="alert alert-info"><span>管理员当前已关闭自助洗点功能。</span></div>"#);
    } else if quota_exhausted {
        body.push_str(r#"<div class="alert alert-err"><span>今日洗点/切换预设次数已达上限，请明天（北京时间 00:00 后）再试。</span></div>"#);
    } else if reset_plan.reclaimed_points <= 0 {
        body.push_str(r#"<button type="button" class="btn btn-block" disabled>当前所有属性均已为初始值，无需洗点</button>"#);
    } else {
        let _ = write!(
            body,
            r#"<form method="post" action="/account/characters/{enc_name}/reset-stats" data-confirm-title="确认执行守恒洗点" data-confirm="{}" data-confirm-label="确认洗点">
    <input type="hidden" name="csrf" value="{}">
    <button type="submit" class="btn btn-primary btn-block">{}<span>一键洗点（回收 +{} 点）</span></button>
  </form>"#,
            esc(&reset_confirm_msg),
            esc(csrf),
            icons::refresh(15),
            format_number(reset_plan.reclaimed_points as i64)
        );
    }
    body.push_str("</section>");

    // 右：自助批量加点卡
    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head">
    <h2>{}<span>自助批量加点</span></h2>
    <span class="badge badge-green">当前剩余 <strong id="batch-free-pts" class="mono">{}</strong> 点</span>
  </div>
  <p class="muted">告别游戏内手点几百下！支持一次性将自由点数精准分配到各项属性（角色须离线，不消耗洗点次数）。</p>"#,
        icons::sliders(18),
        ch.stats.level_up_points
    );

    if !ctx.settings.allow_batch_add_stats {
        body.push_str(r#"<div class="alert alert-info"><span>管理员当前已关闭自助批量加点功能。</span></div>"#);
    } else {
        let cmd_row = if class_meta.leadership_increasable {
            format!(
                r#"<div class="stat-add-row">
      <label for="add_cmd">统率 <span class="mono muted">(当前 {})</span></label>
      <div class="stat-add-ctrl">
        <input type="number" id="add_cmd" name="add_leadership" min="0" max="{}" value="0" class="batch-add-input">
        <button type="button" class="btn btn-sm" onclick="bumpBatchStat('add_cmd',50)">+50</button>
        <button type="button" class="btn btn-sm" onclick="bumpBatchStat('add_cmd',200)">+200</button>
        <button type="button" class="btn btn-sm" onclick="fillBatchStat('add_cmd')">全加</button>
      </div>
    </div>"#,
                ch.stats.leadership, ch.stats.level_up_points
            )
        } else {
            String::new()
        };

        let _ = write!(
            body,
            r#"<form method="post" action="/account/characters/{enc_name}/add-stats" id="batch-add-form" data-available="{}">
    <input type="hidden" name="csrf" value="{}">
    <div class="stat-add-grid">
      <div class="stat-add-row">
        <label for="add_str">力量 <span class="mono muted">(当前 {})</span></label>
        <div class="stat-add-ctrl">
          <input type="number" id="add_str" name="add_strength" min="0" max="{}" value="0" class="batch-add-input">
          <button type="button" class="btn btn-sm" onclick="bumpBatchStat('add_str',50)">+50</button>
          <button type="button" class="btn btn-sm" onclick="bumpBatchStat('add_str',200)">+200</button>
          <button type="button" class="btn btn-sm" onclick="fillBatchStat('add_str')">全加</button>
        </div>
      </div>
      <div class="stat-add-row">
        <label for="add_agi">敏捷 <span class="mono muted">(当前 {})</span></label>
        <div class="stat-add-ctrl">
          <input type="number" id="add_agi" name="add_agility" min="0" max="{}" value="0" class="batch-add-input">
          <button type="button" class="btn btn-sm" onclick="bumpBatchStat('add_agi',50)">+50</button>
          <button type="button" class="btn btn-sm" onclick="bumpBatchStat('add_agi',200)">+200</button>
          <button type="button" class="btn btn-sm" onclick="fillBatchStat('add_agi')">全加</button>
        </div>
      </div>
      <div class="stat-add-row">
        <label for="add_vit">体力 <span class="mono muted">(当前 {})</span></label>
        <div class="stat-add-ctrl">
          <input type="number" id="add_vit" name="add_vitality" min="0" max="{}" value="0" class="batch-add-input">
          <button type="button" class="btn btn-sm" onclick="bumpBatchStat('add_vit',50)">+50</button>
          <button type="button" class="btn btn-sm" onclick="bumpBatchStat('add_vit',200)">+200</button>
          <button type="button" class="btn btn-sm" onclick="fillBatchStat('add_vit')">全加</button>
        </div>
      </div>
      <div class="stat-add-row">
        <label for="add_ene">智力 <span class="mono muted">(当前 {})</span></label>
        <div class="stat-add-ctrl">
          <input type="number" id="add_ene" name="add_energy" min="0" max="{}" value="0" class="batch-add-input">
          <button type="button" class="btn btn-sm" onclick="bumpBatchStat('add_ene',50)">+50</button>
          <button type="button" class="btn btn-sm" onclick="bumpBatchStat('add_ene',200)">+200</button>
          <button type="button" class="btn btn-sm" onclick="fillBatchStat('add_ene')">全加</button>
        </div>
      </div>
      {cmd_row}
    </div>
    <div class="inline-form" style="justify-content:space-between;margin:12px 0">
      <span class="muted">本次计划分配：<strong id="batch-planned-sum" class="mono">0</strong> 点</span>
      <span class="muted">分配后剩余：<strong id="batch-remain-pts" class="mono">{}</strong> 点</span>
    </div>
    <button type="submit" id="batch-add-submit" class="btn btn-primary btn-block"{}>确认批量加点</button>
  </form>"#,
            ch.stats.level_up_points,
            esc(csrf),
            ch.stats.strength,
            ch.stats.level_up_points,
            ch.stats.agility,
            ch.stats.level_up_points,
            ch.stats.vitality,
            ch.stats.level_up_points,
            ch.stats.energy,
            ch.stats.level_up_points,
            ch.stats.level_up_points,
            if ch.stats.level_up_points <= 0 { " disabled" } else { "" }
        );
    }
    body.push_str("</section></div>");

    // === 3. 实时加点模拟器 + 多预设方案管理 ===
    let sim_payload = serde_json::json!({
        "class_meta": class_meta,
        "current": ch.stats,
        "equipped_reqs": ch.equipped_reqs,
        "total_pool": reset_plan.new_level_up_points,
        "char_name": ch.name,
    });
    let sim_json = escape_script_json(&sim_payload.to_string());

    let sim_cmd_input = if class_meta.leadership_increasable {
        format!(
            r#"<div class="field"><label for="sim_cmd">统率 <span class="hint">(基础 {})</span></label><input type="number" id="sim_cmd" min="{}" max="65535" value="{}"></div>"#,
            class_meta.base_leadership, class_meta.base_leadership, ch.stats.leadership
        )
    } else {
        String::new()
    };

    let _ = write!(
        body,
        r#"<section class="card" id="stat-simulator-card">
  <div class="card-head">
    <h2>{}<span>加点模拟器 &amp; 装备需求实时检验</span></h2>
    <div class="inline-form">
      <button type="button" class="btn btn-sm" id="sim-load-current">载入当前加点</button>
      <button type="button" class="btn btn-sm" id="sim-reset-base">模拟全洗归零</button>
    </div>
  </div>
  <p class="muted">基于当前 OpenMU 服务端职业成长公式实时计算生命、魔法、攻防与攻速预览，并实时校验当前穿戴装备的属性需求（不修改角色数据，点击下方保存或应用才会生效）。</p>
  <script type="application/json" id="stat-sim-data">{sim_json}</script>
  <div class="grid grid-2">
    <div>
      <div class="form-row">
        <div class="field"><label for="sim_str">力量 <span class="hint">(基础 {})</span></label><input type="number" id="sim_str" min="{}" max="65535" value="{}"></div>
        <div class="field"><label for="sim_agi">敏捷 <span class="hint">(基础 {})</span></label><input type="number" id="sim_agi" min="{}" max="65535" value="{}"></div>
        <div class="field"><label for="sim_vit">体力 <span class="hint">(基础 {})</span></label><input type="number" id="sim_vit" min="{}" max="65535" value="{}"></div>
        <div class="field"><label for="sim_ene">智力 <span class="hint">(基础 {})</span></label><input type="number" id="sim_ene" min="{}" max="65535" value="{}"></div>
        {sim_cmd_input}
      </div>
      <div class="sim-pool-bar">
        <span>可用总池：<strong id="sim-pool-total" class="mono">{}</strong></span>
        <span>模拟剩余：<strong id="sim-pool-remain" class="mono">{}</strong></span>
      </div>
      <form method="post" action="/account/characters/{enc_name}/presets/save" id="sim-save-preset-form" style="margin-top:12px">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="strength" id="preset_h_str" value="{}">
        <input type="hidden" name="agility" id="preset_h_agi" value="{}">
        <input type="hidden" name="vitality" id="preset_h_vit" value="{}">
        <input type="hidden" name="energy" id="preset_h_ene" value="{}">
        <input type="hidden" name="leadership" id="preset_h_cmd" value="{}">
        <div class="inline-form">
          <input type="text" name="name" maxlength="32" required placeholder="输入预设方案名（如：PK敏战 / 挂机力战）" style="flex:1;min-width:180px">
          <button type="submit" class="btn btn-primary btn-sm">{}<span>保存为预设</span></button>
        </div>
      </form>
    </div>
    <div>
      <div class="grid grid-3" id="sim-derived-grid" style="gap:10px">
        <div class="stat-card"><div class="label">预估最大生命 (HP)</div><div class="value green" id="sim-hp">-</div></div>
        <div class="stat-card"><div class="label">预估最大魔法 (MP)</div><div class="value" id="sim-mp">-</div></div>
        <div class="stat-card"><div class="label">预估护盾 (SD)</div><div class="value gold" id="sim-sd">-</div></div>
        <div class="stat-card"><div class="label">预估体力 (AG)</div><div class="value" id="sim-ag">-</div></div>
        <div class="stat-card"><div class="label">物攻 / 魔攻参考</div><div class="value" style="font-size:1.05rem" id="sim-atk">-</div></div>
        <div class="stat-card"><div class="label">基础防御 / 攻速</div><div class="value" style="font-size:1.05rem" id="sim-def">-</div></div>
      </div>
      <div id="sim-gear-warnings" style="margin-top:10px"></div>
    </div>
  </div>
</section>"#,
        icons::sparkles(18),
        class_meta.base_strength,
        class_meta.base_strength,
        ch.stats.strength,
        class_meta.base_agility,
        class_meta.base_agility,
        ch.stats.agility,
        class_meta.base_vitality,
        class_meta.base_vitality,
        ch.stats.vitality,
        class_meta.base_energy,
        class_meta.base_energy,
        ch.stats.energy,
        reset_plan.new_level_up_points,
        ch.stats.level_up_points,
        esc(csrf),
        ch.stats.strength,
        ch.stats.agility,
        ch.stats.vitality,
        ch.stats.energy,
        ch.stats.leadership,
        icons::plus(14)
    );

    // 预设方案列表
    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head">
    <h2>{}<span>已保存加点预设（最多 10 套）</span></h2>
    <span class="badge badge-gray">一键切换费用：{} · {}</span>
  </div>"#,
        icons::layers(18),
        esc(&reset_fee_text),
        esc(&quota_text)
    );
    if presets.is_empty() {
        body.push_str(r#"<div class="empty">还没有保存加点预设。在上方加点模拟器调好点数后点击「保存为预设」，即可随时一键切换（如 PK / 挂机 / 打 BOSS）。</div>"#);
    } else {
        body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="presets-cap" class="table-wrapper"><table><caption id="presets-cap">角色已保存的多套加点预设方案</caption><thead><tr><th>方案名称</th><th>力量</th><th>敏捷</th><th>体力</th><th>智力</th><th>统率</th><th>所需点数</th><th>操作</th></tr></thead><tbody>"#);
        let pool = reset_plan.new_level_up_points;
        for p in presets {
            let need = (p.strength - class_meta.base_strength).max(0)
                + (p.agility - class_meta.base_agility).max(0)
                + (p.vitality - class_meta.base_vitality).max(0)
                + (p.energy - class_meta.base_energy).max(0)
                + if class_meta.leadership_increasable {
                    (p.leadership - class_meta.base_leadership).max(0)
                } else {
                    0
                };
            let enough = need <= pool;
            let apply_btn = if !ctx.settings.allow_stat_reset || quota_exhausted || !enough {
                let reason = if !enough {
                    "点数不足"
                } else if quota_exhausted {
                    "今日次数已满"
                } else {
                    "暂不可用"
                };
                format!(r#"<button type="button" class="btn btn-sm" disabled>{reason}</button>"#)
            } else {
                format!(
                    r#"<form method="post" action="/account/characters/{enc_name}/presets/{}/apply" style="margin:0" data-confirm-title="一键切换加点预设" data-confirm="确认将「{}」切换为预设方案「{}」（剩余自由点 {}）？费用：{}。请确保角色已离线。" data-confirm-label="确认切换"><input type="hidden" name="csrf" value="{}"><button type="submit" class="btn btn-sm btn-primary">一键切换</button></form>"#,
                    p.id,
                    esc(&ch.name),
                    esc(&p.name),
                    pool - need,
                    esc(&reset_fee_text),
                    esc(csrf)
                )
            };
            let _ = write!(
                body,
                r#"<tr>
  <th>{}</th>
  <td data-label="力量" class="mono">{}</td>
  <td data-label="敏捷" class="mono">{}</td>
  <td data-label="体力" class="mono">{}</td>
  <td data-label="智力" class="mono">{}</td>
  <td data-label="统率" class="mono">{}</td>
  <td data-label="所需" class="mono">{} / {}</td>
  <td data-label="操作"><div class="actions-cell">
    <button type="button" class="btn btn-sm" onclick="loadPresetToSim({},{},{},{},{})">载入模拟</button>
    {apply_btn}
    <form method="post" action="/account/characters/{enc_name}/presets/{}/delete" style="margin:0" data-confirm-title="删除预设" data-confirm="确认删除加点预设「{}」？" data-confirm-label="删除"><input type="hidden" name="csrf" value="{}"><button type="submit" class="btn btn-sm btn-danger">删除</button></form>
  </div></td>
</tr>"#,
                esc(&p.name),
                p.strength,
                p.agility,
                p.vitality,
                p.energy,
                p.leadership,
                need,
                pool,
                p.strength,
                p.agility,
                p.vitality,
                p.energy,
                p.leadership,
                p.id,
                esc(&p.name),
                esc(csrf)
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str("</section>");

    // === 4. 便捷自助工具（角色改名 / A2 脱离卡死 / A3 自助洗红 / A5 转生预览） ===
    let _ = write!(
        body,
        r#"<section class="card gold">
  <div class="card-head">
    <h2>{}<span>角色改名（支持简体中文）</span></h2>
    <span class="badge badge-gold">当前小霸王币：{}</span>
  </div>
  <p class="muted">同步游戏客户端规则：<strong>纯英文/数字 3～10 字符</strong>，或 <strong>含中文 2～10 字符且 UTF-8 ≤10 字节（最多 3 个汉字）</strong>，不可含空格或特殊符号。<strong>改名前必须先彻底退出游戏角色</strong>（检测到在线将拒绝修改以防回档）。</p>
  <form method="post" action="/account/characters/{enc_name}/rename" id="char-rename-form" data-confirm-title="确认修改角色名" data-confirm="确认将角色「{}」修改为新名称？操作前请确认账号已完全退出游戏，改名后重新登录游戏生效。" data-confirm-label="确认改名">
    <input type="hidden" name="csrf" value="{}">
    <div class="form-row" style="align-items:end">
      <div class="field" style="margin-bottom:0">
        <label for="new_char_name">当前名称：<strong>{}</strong></label>
        <input type="text" id="new_char_name" name="new_name" maxlength="10" required placeholder="如：小霸王 / 勇者 / Hero01" autocomplete="off">
      </div>
      <div class="field" style="margin-bottom:8px">
        <span class="hint" id="rename-byte-hint">UTF-8 字节长度：<strong class="mono">0 / 10</strong>（1 个汉字占 3 字节，最多 3 字）</span>
      </div>
      <div class="field" style="margin-bottom:0">
        <button type="submit" class="btn btn-primary btn-block">确认修改角色名</button>
      </div>
    </div>
  </form>
</section>"#,
        icons::user(18),
        format_number(ch.goblin_points as i64),
        esc(&ch.name),
        esc(csrf),
        esc(&ch.name)
    );

    body.push_str(r#"<div class="grid grid-3">"#);

    // A2 脱离卡死
    let _ = write!(
        body,
        r#"<section class="card">
  <h2>{}<span>脱离卡死 (A2)</span></h2>
  <p class="muted">若角色卡在异常坐标或无法进图，可将角色安全传送回 <strong>勇者大陆 (125, 125)</strong>（角色须离线，免费）。</p>"#,
        icons::map_pin(18)
    );
    if ctx.settings.allow_self_unstuck {
        let _ = write!(
            body,
            r#"<form method="post" action="/account/characters/{enc_name}/unstuck" data-confirm-title="确认脱离卡死" data-confirm="确认将角色「{}」传送回勇者大陆 (125, 125)？请确认账号已离线。" data-confirm-label="确认传送">
    <input type="hidden" name="csrf" value="{}">
    <button type="submit" class="btn btn-block">传送回勇者大陆</button>
  </form>"#,
            esc(&ch.name),
            esc(csrf)
        );
    } else {
        body.push_str(r#"<div class="hint">管理员暂未开放自助脱离卡死。</div>"#);
    }
    body.push_str("</section>");

    // A3 自助洗红
    let _ = write!(
        body,
        r#"<section class="card">
  <h2>{}<span>自助洗红 (A3)</span></h2>
  <p class="muted">当前状态：<strong>{}</strong> · PK 击杀数：<strong class="mono">{}</strong> · 费用：<strong>{}</strong>。</p>"#,
        icons::shield(18),
        esc(hero_zh),
        ch.pk_count,
        esc(&pk_fee_text)
    );
    if !ctx.settings.allow_self_clear_pk {
        body.push_str(r#"<div class="hint">管理员暂未开放自助洗红。</div>"#);
    } else if ch.hero_state <= 3 && ch.pk_count <= 0 {
        body.push_str(r#"<button type="button" class="btn btn-block" disabled>当前非红名状态，无需洗红</button>"#);
    } else {
        let _ = write!(
            body,
            r#"<form method="post" action="/account/characters/{enc_name}/clear-pk" data-confirm-title="确认自助洗红" data-confirm="确认清除角色「{}」的红名状态与 PK 计数？费用：{}。请确认账号已离线。" data-confirm-label="确认洗红">
    <input type="hidden" name="csrf" value="{}">
    <button type="submit" class="btn btn-primary btn-block">一键清除红名</button>
  </form>"#,
            esc(&ch.name),
            esc(&pk_fee_text),
            esc(csrf)
        );
    }
    body.push_str("</section>");

    // A5 转生进度预览
    let _ = write!(
        body,
        r#"<section class="card">
  <h2>{}<span>转生进度预览 (A5)</span></h2>"#,
        icons::trophy(18)
    );
    if let Some(nr) = next_reset {
        if nr.limit_reached {
            body.push_str(r#"<div class="alert alert-ok"><span>已达到本服最高转生上限！</span></div>"#);
        } else {
            let pct = if nr.required_level > 0 {
                ((ch.stats.level * 100) / nr.required_level).clamp(0, 100)
            } else {
                100
            };
            let _ = write!(
                body,
                r#"<div class="sub">下一转：第 <strong>{}</strong> 转 · 等级需求 <strong class="mono">{} / {}</strong></div>
  <div class="bar" style="margin:8px 0"><span style="width:{pct}%"></span></div>
  <div class="sub">所需金币：<strong class="mono">{} Zen</strong></div>
  <div class="sub">本转奖励：<strong class="mono">+{} 点</strong>（累计转生点：{}）</div>"#,
                nr.next_reset_count,
                ch.stats.level,
                nr.required_level,
                format_number(nr.required_zen),
                format_number(nr.points_for_reset as i64),
                format_number(nr.total_points_after_reset as i64)
            );
        }
    } else {
        body.push_str(r#"<p class="muted">本服当前未启用 OpenMU 转生插件（ResetFeaturePlugIn），开放转生后此处将自动同步转生条件与赠点进度。</p>"#);
    }
    body.push_str("</section></div>");

    layout(ctx, &body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::EffectiveSettings;
    use crate::stats::{CurrentStats, EquippedItemReq};
    use uuid::Uuid;

    fn sample_settings() -> EffectiveSettings {
        EffectiveSettings {
            site_title: "奇迹世界 MU".to_string(),
            game_domain: "secret-mu-host.internal".to_string(),
            game_port: 55901,
            client_download_url: None,
            client_version: "Season 6 Episode 3".to_string(),
            banner_notice: None,
            allow_registration: true,
            allow_redeem: true,
            register_closed_message: String::new(),
            allow_stat_reset: true,
            daily_stat_reset_limit: 3,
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
    fn character_workbench_renders_earnings_svg_simulator_and_presets_safely() {
        let settings = sample_settings();
        let ctx = LayoutCtx {
            settings: &settings,
            active: "account",
            player_login: Some("hero"),
            player_csrf: Some("csrf-tok"),
            title: "角色管理",
        };
        let ch = PgPlayerCharWorkbench {
            id: Uuid::new_v4(),
            account_id: Uuid::new_v4(),
            login_name: "hero".to_string(),
            name: "Knight<1>".to_string(),
            class_name: "Blade Master".to_string(),
            hero_state: 3,
            pk_count: 0,
            experience: 120_000_000,
            master_experience: 0,
            inventory_money: 5_000_000,
            vault_id: None,
            vault_money: 20_000_000,
            map_name: Some("Lorencia".to_string()),
            position_x: 125,
            position_y: 125,
            guild_name: Some("龙腾".to_string()),
            stats: CurrentStats {
                level: 400,
                master_level: 10,
                resets: 1,
                strength: 1028,
                agility: 520,
                vitality: 325,
                energy: 110,
                leadership: 0,
                level_up_points: 100,
                used_fruit_points: 50,
                used_neg_fruit_points: 0,
            },
            quest_bonus_points: 180,
            equipped_reqs: vec![EquippedItemReq {
                slot: 0,
                item_name_zh: "黑龙王之剑".to_string(),
                req_level: 380,
                req_strength: 600,
                req_agility: 200,
                req_vitality: 0,
                req_energy: 0,
                req_leadership: 0,
            }],
            goblin_points: 1234,
            w_coin_c: 0,
            w_coin_p: 0,
        };
        let meta = ClassStatMeta {
            class_number: 7,
            class_name: "Blade Master".to_string(),
            is_master_class: true,
            base_strength: 28,
            base_agility: 20,
            base_vitality: 25,
            base_energy: 10,
            base_leadership: 0,
            leadership_increasable: false,
            max_stat_value: 65_535,
            points_per_level: 6,
            relationships: vec![],
            base_consts: vec![],
        };
        let earnings = PeriodEarnings {
            days: 7,
            has_enough_snapshots: true,
            snapshot_count: 3,
            first_captured_bj: Some("2026-06-01 08:00:00".to_string()),
            last_captured_bj: Some("2026-06-07 08:00:00".to_string()),
            level_delta: 80,
            master_level_delta: 5,
            resets_delta: 1,
            exp_gain: 50_000_000,
            master_exp_gain: 0,
            inventory_zen_delta: 2_000_000,
            vault_zen_delta: 5_000_000,
            total_zen_delta: 7_000_000,
            wcoin_c_delta: 0,
            wcoin_p_delta: 0,
            goblin_points_delta: 0,
            redeem_count: 2,
            redeem_wc_c: 500,
            redeem_wc_p: 0,
            redeem_gp: 100,
            redeem_zen: 0,
            redeem_items_count: 0,
            minigames: vec![],
            daily_buckets: vec![DailyEarningsBucket {
                label: "06/07".to_string(),
                exp_gain: 50_000_000,
                zen_delta: 7_000_000,
                level_gain: 80,
            }],
        };
        let presets = vec![StatPresetRow {
            id: 1,
            login_name: "hero".to_string(),
            character_id: ch.id.to_string(),
            name: "PK方案<script>".to_string(),
            note: String::new(),
            strength: 800,
            agility: 400,
            vitality: 300,
            energy: 100,
            leadership: 0,
            created_at: "2026-06-01T00:00:00Z".to_string(),
            updated_at: "2026-06-01T00:00:00Z".to_string(),
        }];

        let html = character_workbench_page(
            &ctx,
            "csrf-tok",
            &ch,
            &meta,
            &earnings,
            &presets,
            1,
            500,
            None,
            &HashMap::new(),
            None,
            None,
        );
        assert!(html.contains("<svg class=\"chart-svg\""), "must render SVG earnings chart");
        assert!(html.contains("stat-sim-data"), "must embed simulator JSON");
        assert!(html.contains("黑龙王之剑"), "must render A1 equipped gear warning");
        assert!(html.contains("PK方案&lt;script&gt;"), "must escape preset name");
        assert!(html.contains("1,234"), "must show current in-game GoblinPoints balance");
        assert!(html.contains("角色改名"), "must render rename form");
        assert!(!html.contains("PK方案<script>"), "must not leak raw script tag");
        assert!(!html.contains("secret-mu-host.internal"), "must never leak game_domain");
        assert!(!html.contains("55901"), "must never leak game_port");
    }
}
