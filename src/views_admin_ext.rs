use std::collections::HashMap;
use std::fmt::Write as _;

use crate::catalog::{OpenMuCatalog, UntranslatedEntry};
use crate::db::{BatchSummaryRow, I18nOverrideRow, RewardTemplateRow};
use crate::i18n::{coin_type_label, format_number, format_utc_to_beijing, item_group_zh};
use crate::icons;
use crate::live_map::LiveMapSnapshot;
use crate::redeem::{summarize_rewards_zh, RewardEntry};
use crate::views::{admin_layout, esc, AdminCtx};

fn escape_script_json(raw: &str) -> String {
    raw.replace("</", "<\\/")
}

fn render_alert(ok: Option<&str>, err: Option<&str>) -> String {
    let mut s = String::new();
    if let Some(m) = ok {
        let _ = write!(
            s,
            r#"<div class="alert alert-ok" role="status">{}<span>{}</span></div>"#,
            icons::check_circle(18),
            esc(m)
        );
    }
    if let Some(m) = err {
        let _ = write!(
            s,
            r#"<div class="alert alert-err" role="alert">{}<span>{}</span></div>"#,
            icons::alert_circle(18),
            esc(m)
        );
    }
    s
}

/// 可复用的中文多物品 / 装备 / 货币礼包编辑器（供制码页、模板库、GM 直发共用）
pub fn render_bundle_builder_widget(
    widget_id: &str,
    hidden_input_id: &str,
    initial_json: &str,
    templates: &[RewardTemplateRow],
) -> String {
    let mut group_opts = String::from(r#"<option value="">全部分组 (0~15)</option>"#);
    for g in 0..=15i16 {
        let _ = write!(
            group_opts,
            r#"<option value="{g}">[{g}] {}</option>"#,
            esc(item_group_zh(g))
        );
    }

    let tpl_bar = if templates.is_empty() {
        String::new()
    } else {
        let mut opts = String::from(r#"<option value="">-- 从已有礼包模板一键载入 --</option>"#);
        for t in templates {
            let _ = write!(
                opts,
                r#"<option value="{}" data-payload="{}">{}</option>"#,
                t.id,
                esc(&t.reward_payload),
                esc(&t.name)
            );
        }
        format!(
            r#"<div class="inline-form" style="margin-bottom:10px">
  <select class="bb-tpl-select" style="flex:1;min-width:220px">{opts}</select>
  <button type="button" class="btn btn-sm bb-tpl-load">载入模板内容</button>
</div>"#
        )
    };

    let init_val = if initial_json.trim().is_empty() {
        "[]"
    } else {
        initial_json.trim()
    };

    format!(
        r#"<div class="bundle-builder" id="{}" data-hidden-target="{}">
  <input type="hidden" id="{}" name="reward_payload" value="{}">
  {tpl_bar}
  <div class="grid grid-2" style="gap:12px;margin-bottom:12px">
    <div class="bb-box">
      <div class="bb-box-title">1. 添加商城币 / 金币 (Zen)</div>
      <div class="form-row" style="align-items:end">
        <div class="field" style="margin-bottom:0">
          <label>商城币种</label>
          <select class="bb-coin-type">
            <option value="WCoinC">WCoin (C) 积分</option>
            <option value="WCoinP">WCoin (P) 绑定币</option>
            <option value="GoblinPoints">哥布林积分</option>
          </select>
        </div>
        <div class="field" style="margin-bottom:0">
          <label>数量</label>
          <input type="number" class="bb-coin-amount" min="1" max="10000000" value="500">
        </div>
        <button type="button" class="btn btn-sm bb-add-coin">+ 加入商城币</button>
      </div>
      <div class="form-row" style="align-items:end;margin-top:10px">
        <div class="field" style="margin-bottom:0;grid-column:span 2">
          <label>游戏金币 (Zen)</label>
          <input type="number" class="bb-zen-amount" min="1" max="2000000000" value="1000000">
        </div>
        <button type="button" class="btn btn-sm bb-add-zen">+ 加入金币</button>
      </div>
    </div>

    <div class="bb-box">
      <div class="bb-box-title">2. 从 OpenMU 实时目录搜索道具（简体中文）</div>
      <div class="inline-form" style="margin-bottom:8px">
        <select class="bb-item-group" style="max-width:170px">{group_opts}</select>
        <input type="text" class="bb-item-q" placeholder="搜索中文/英文（如：祝福、黑龙、翅膀）" style="flex:1">
        <button type="button" class="btn btn-sm btn-primary bb-item-search">搜索</button>
      </div>
      <div class="bb-search-results">
        <div class="hint">选择分组或输入关键字点击「搜索」，即可按 OpenMU 服务端真实配置生成装备/宝石/套装。</div>
      </div>
    </div>
  </div>

  <div class="bb-item-config" style="display:none"></div>

  <div class="bb-box">
    <div class="bb-box-title" style="display:flex;justify-content:space-between;align-items:center">
      <span>3. 当前礼包奖励明细（共 <strong class="bb-count mono">0</strong> 项）</span>
      <button type="button" class="btn btn-sm bb-clear-all">清空清单</button>
    </div>
    <div class="bb-entries-list">
      <div class="hint">尚未添加任何奖励项。可自由组合商城币、游戏金币与多种装备/宝石。</div>
    </div>
  </div>
</div>"#,
        esc(widget_id),
        esc(hidden_input_id),
        esc(hidden_input_id),
        esc(init_val)
    )
}

/// B5：批次维度核销汇总看板
pub fn render_batch_summary_section(
    batches: &[BatchSummaryRow],
    catalog: &OpenMuCatalog,
    overrides: &HashMap<(String, String), String>,
) -> String {
    if batches.is_empty() {
        return String::new();
    }
    let mut out = format!(
        r#"<section class="card">
  <div class="card-head">
    <h2>{}<span>批次核销汇总看板 (B5)</span></h2>
    <span class="hint">按批次备注聚合统计使用率与剩余库存</span>
  </div>
  <div tabindex="0" role="region" aria-labelledby="batch-sum-cap" class="table-wrapper">
    <table>
      <caption id="batch-sum-cap">最近 20 个兑换码批次的使用统计</caption>
      <thead><tr><th>批次备注</th><th>奖励内容</th><th>码数 (可用/总计)</th><th>核销进度</th><th>最新创建</th><th>操作</th></tr></thead>
      <tbody>"#,
        icons::dashboard(16)
    );

    for b in batches {
        let label_note = if b.note.trim().is_empty() {
            "(无备注批次)"
        } else {
            b.note.as_str()
        };
        let reward_text = if b.reward_kind == "coin" || b.sample_payload.trim().is_empty() {
            format!(
                "{} {}",
                format_number(b.sample_amount),
                coin_type_label(&b.coin_type)
            )
        } else if let Ok(entries) = serde_json::from_str::<Vec<RewardEntry>>(&b.sample_payload) {
            summarize_rewards_zh(&entries, catalog, overrides)
        } else {
            format!("{} (礼包)", b.coin_type)
        };
        let pct = if b.total_max_uses > 0 {
            ((b.total_used * 100) / b.total_max_uses).clamp(0, 100)
        } else {
            0
        };
        let filter_href = if b.note.trim().is_empty() {
            "/admin/codes".to_string()
        } else {
            format!("/admin/codes?note={}", urlencoding::encode(&b.note))
        };
        let _ = write!(
            out,
            r#"<tr>
  <th>{}</th>
  <td>{}</td>
  <td class="mono">{} / {}</td>
  <td><div class="mono" style="font-size:0.78rem">{} / {} ({pct}%)</div><div class="bar"><span style="width:{pct}%"></span></div></td>
  <td class="mono">{}</td>
  <td><a class="btn btn-sm" href="{filter_href}">查看本批</a></td>
</tr>"#,
            esc(label_note),
            esc(&reward_text),
            b.active_codes,
            b.total_codes,
            b.total_used,
            b.total_max_uses,
            esc(&format_utc_to_beijing(&b.latest_created_at))
        );
    }

    out.push_str("</tbody></table></div></section>");
    out
}

/// B1：常用礼包模板库页面
pub fn admin_templates_page(
    ctx: &AdminCtx<'_>,
    templates: &[RewardTemplateRow],
    catalog: &OpenMuCatalog,
    overrides: &HashMap<(String, String), String>,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);
    let builder = render_bundle_builder_widget("tpl-bundle-builder", "tpl_reward_payload", "[]", &[]);

    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head">
    <h2>{}<span>新建礼包模板 (B1)</span></h2>
    <span class="hint">保存后可在「兑换码管理」与「GM 直发道具」中一键调用</span>
  </div>
  <form method="post" action="/admin/templates/save">
    <input type="hidden" name="csrf" value="{}">
    <div class="form-row">
      <div class="field"><label for="tpl_name">模板名称</label><input type="text" id="tpl_name" name="name" maxlength="60" required placeholder="例如：开服新手大礼包 / 节日补偿包"></div>
      <div class="field" style="grid-column:span 2"><label for="tpl_desc">模板说明（可选）</label><input type="text" id="tpl_desc" name="description" maxlength="200" placeholder="说明该礼包的适用活动或注意事项"></div>
    </div>
    {builder}
    <div style="margin-top:12px">
      <button type="submit" class="btn btn-primary">{}<span>保存礼包模板</span></button>
    </div>
  </form>
</section>"#,
        icons::package(16),
        esc(ctx.csrf),
        icons::plus(14)
    );

    body.push_str(&format!(
        r#"<section class="card"><div class="card-head"><h2>{}<span>已保存礼包模板（{} 个）</span></h2></div>"#,
        icons::layers(16),
        templates.len()
    ));
    if templates.is_empty() {
        body.push_str(r#"<div class="empty">还没有保存任何礼包模板。在上方添加奖励项后点击「保存礼包模板」。</div>"#);
    } else {
        body.push_str(r#"<div class="table-wrapper"><table><thead><tr><th>模板名称</th><th>奖励内容预览（中文）</th><th>更新时间</th><th>操作</th></tr></thead><tbody>"#);
        for t in templates {
            let summary = serde_json::from_str::<Vec<RewardEntry>>(&t.reward_payload)
                .map(|e| summarize_rewards_zh(&e, catalog, overrides))
                .unwrap_or_else(|_| "解析失败".to_string());
            let _ = write!(
                body,
                r#"<tr>
  <th><div>{}</div><div class="hint">{}</div></th>
  <td>{}</td>
  <td class="mono">{}</td>
  <td><div class="actions-cell">
    <a class="btn btn-sm btn-primary" href="/admin/codes?tpl_id={}">生成兑换码</a>
    <a class="btn btn-sm" href="/admin/grants?tpl_id={}">GM 直发</a>
    <form method="post" action="/admin/templates/{}/delete" style="margin:0" data-confirm-title="删除礼包模板" data-confirm="确认删除模板「{}」？（不影响已生成的兑换码）" data-confirm-label="删除">
      <input type="hidden" name="csrf" value="{}">
      <button type="submit" class="btn btn-sm btn-danger">删除</button>
    </form>
  </div></td>
</tr>"#,
                esc(&t.name),
                esc(&t.description),
                esc(&summary),
                esc(&format_utc_to_beijing(&t.updated_at)),
                t.id,
                t.id,
                t.id,
                esc(&t.name),
                esc(ctx.csrf)
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str("</section>");
    admin_layout(ctx, &body)
}

/// B3：OpenMU 道具目录动态同步 & 简体中文汉化校对管理页
pub fn admin_catalog_page(
    ctx: &AdminCtx<'_>,
    catalog: &OpenMuCatalog,
    overrides: &[I18nOverrideRow],
    untranslated: &[UntranslatedEntry],
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);
    let synced_at = catalog
        .synced_at
        .as_deref()
        .map(format_utc_to_beijing)
        .unwrap_or_else(|| "尚未同步".to_string());
    let reset_status = match catalog.reset_config.as_ref() {
        Some(r) if r.enabled => format!("已开启（{}级起转）", r.required_level),
        Some(_) => "已配置但未启用".to_string(),
        None => "未检测到转生插件".to_string(),
    };

    let _ = write!(
        body,
        r#"<div class="grid grid-4" style="margin-bottom:18px">
  <div class="stat-card"><div class="label">OpenMU 道具定义</div><div class="value gold">{}</div><div class="sub">随服务端更新动态读取</div></div>
  <div class="stat-card"><div class="label">职业成长公式 / 地图</div><div class="value">{} / {}</div><div class="sub">供模拟器与雷达使用</div></div>
  <div class="stat-card"><div class="label">转生插件状态</div><div class="value" style="font-size:1.05rem">{}</div><div class="sub">自动同步 ResetFeaturePlugIn</div></div>
  <div class="stat-card"><div class="label">自定义中文覆盖</div><div class="value green">{}</div><div class="sub">最近同步：{}</div></div>
</div>"#,
        catalog.items.len(),
        catalog.classes_by_id.len(),
        catalog.maps.len(),
        esc(&reset_status),
        overrides.len(),
        esc(&synced_at)
    );

    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head">
    <h2>{}<span>服务端目录实时同步 (B3)</span></h2>
    <form method="post" action="/admin/catalog/refresh" style="margin:0">
      <input type="hidden" name="csrf" value="{}">
      <button type="submit" class="btn btn-primary btn-sm"{}>{}<span>立即从 OpenMU PostgreSQL 刷新目录</span></button>
    </form>
  </div>
  <p class="muted">当您的 OpenMU 服务端新增了自定义装备、宝石、地图、职业公式或开启了转生插件时，点击右上角按钮即可零停机同步最新数据，无需重新编译门户程序。</p>
</section>"#,
        icons::refresh(16),
        esc(ctx.csrf),
        if ctx.has_pg { "" } else { " disabled" },
        icons::refresh(14)
    );

    // 新增/编辑中文覆盖词条
    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head"><h2>{}<span>添加 / 覆盖简体中文词条</span></h2></div>
  <form method="post" action="/admin/catalog/override">
    <input type="hidden" name="csrf" value="{}">
    <div class="form-row" style="align-items:end">
      <div class="field" style="margin-bottom:0">
        <label for="ov_cat">分类</label>
        <select id="ov_cat" name="category">
          <option value="item">道具名称（键格式：组:编号 如 14:13）</option>
          <option value="event">活动名称（键格式：英文活动名）</option>
          <option value="map">地图名称（键格式：英文地图名）</option>
          <option value="ancient_set">远古套装（键格式：英文套装名）</option>
        </select>
      </div>
      <div class="field" style="margin-bottom:0">
        <label for="ov_key">原始键 (Key)</label>
        <input type="text" id="ov_key" name="key" maxlength="120" required placeholder="如 14:13 或 BloodCastle">
      </div>
      <div class="field" style="margin-bottom:0">
        <label for="ov_zh">简体中文译名</label>
        <input type="text" id="ov_zh" name="zh_name" maxlength="120" required placeholder="例如：祝福宝石">
      </div>
      <button type="submit" class="btn btn-primary">保存覆盖</button>
    </div>
  </form>
</section>"#,
        icons::book(16),
        esc(ctx.csrf)
    );

    // 未翻译道具快速补译清单
    if !untranslated.is_empty() {
        body.push_str(&format!(
            r#"<section class="card"><div class="card-head"><h2>{}<span>待补译 / 使用英文原名道具（前 {} 条）</span></h2><span class="hint">填入中文名点击保存即可在全站前台/后台即时生效</span></div>
<div class="table-wrapper"><table><thead><tr><th>分组:编号</th><th>OpenMU 英文原名</th><th>快速补译（简体中文）</th></tr></thead><tbody>"#,
            icons::sparkles(16),
            untranslated.len()
        ));
        for it in untranslated {
            let _ = write!(
                body,
                r#"<tr>
  <th class="mono">{} ({})</th>
  <td>{}</td>
  <td>
    <form method="post" action="/admin/catalog/override" class="inline-form" style="margin:0">
      <input type="hidden" name="csrf" value="{}">
      <input type="hidden" name="category" value="{}">
      <input type="hidden" name="key" value="{}">
      <input type="text" name="zh_name" placeholder="输入简体中文名称" required style="min-width:180px">
      <button type="submit" class="btn btn-sm btn-primary">保存</button>
    </form>
  </td>
</tr>"#,
                esc(&it.source_key),
                esc(&it.extra),
                esc(&it.raw_name),
                esc(ctx.csrf),
                esc(&it.category),
                esc(&it.source_key)
            );
        }
        body.push_str("</tbody></table></div></section>");
    }

    // 已有自定义覆盖列表
    body.push_str(&format!(
        r#"<section class="card"><div class="card-head"><h2>{}<span>已配置的自定义中文覆盖（{} 条）</span></h2></div>"#,
        icons::scroll(16),
        overrides.len()
    ));
    if overrides.is_empty() {
        body.push_str(r#"<div class="empty">当前全部使用内置简体中文词典，尚未添加自定义覆盖词条。</div>"#);
    } else {
        body.push_str(r#"<div class="table-wrapper"><table><thead><tr><th>分类</th><th>原始键</th><th>简体中文译名</th><th>更新时间</th><th>操作</th></tr></thead><tbody>"#);
        for ov in overrides {
            let _ = write!(
                body,
                r#"<tr>
  <td><span class="badge badge-blue">{}</span></td>
  <th class="mono">{}</th>
  <td><strong>{}</strong></td>
  <td class="mono">{}</td>
  <td>
    <form method="post" action="/admin/catalog/override/{}/delete" style="margin:0">
      <input type="hidden" name="csrf" value="{}">
      <button type="submit" class="btn btn-sm btn-danger">删除</button>
    </form>
  </td>
</tr>"#,
                esc(&ov.category),
                esc(&ov.source_key),
                esc(&ov.zh_label),
                esc(&format_utc_to_beijing(&ov.updated_at)),
                ov.id,
                esc(ctx.csrf)
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str("</section>");
    admin_layout(ctx, &body)
}

/// 各地图实时在线玩家监控页（支持延迟自动刷新、标签页隐藏自动暂停、3秒防抖手动刷新与 256x256 雷达图）
pub fn admin_live_map_page(
    ctx: &AdminCtx<'_>,
    snap: &LiveMapSnapshot,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);
    let default_secs = ctx.settings.live_map_refresh_secs;
    let init_json = escape_script_json(&serde_json::to_string(snap).unwrap_or_else(|_| "{}".to_string()));

    let src_badge_cls = match snap.source.as_str() {
        "mcp" => "badge-green",
        "status_pg" => "badge-blue",
        _ => "badge-amber",
    };

    let _ = write!(
        body,
        r#"<div id="live-map-root" data-csrf="{}" data-default-interval="{default_secs}">
  <script type="application/json" id="live-map-init-data">{init_json}</script>
  <section class="card">
    <div class="card-head">
      <div>
        <h2>{}<span>各地图实时在线玩家监控</span></h2>
        <div class="inline-form" style="margin-top:6px">
          <span class="badge {src_badge_cls}" id="live-map-source-badge">{}</span>
          <span class="hint">总在线：<strong id="live-map-total" class="mono">{}</strong> 人 · 活跃地图：<strong id="live-map-count" class="mono">{}</strong> 张 · 最近更新：<span id="live-map-updated" class="mono">{}</span></span>
        </div>
      </div>
      <div class="inline-form">
        <label for="live-map-refresh-interval" class="hint" style="margin:0">刷新频率：</label>
        <select id="live-map-refresh-interval" style="width:auto">
          <option value="0"{}>仅手动刷新（零后台压力）</option>
          <option value="15"{}>每 15 秒自动刷新</option>
          <option value="30"{}>每 30 秒自动刷新（推荐）</option>
          <option value="60"{}>每 60 秒自动刷新</option>
          <option value="120"{}>每 120 秒自动刷新</option>
        </select>
        <button type="button" id="live-map-manual-refresh" class="btn btn-primary btn-sm">{}<span>立即刷新</span></button>
      </div>
    </div>
    <div id="live-map-note-wrap">{}</div>
    <div class="hint" id="live-map-throttle-hint">提示：服务端内置 5 秒结果缓存与 3 秒手动刷新保护，且浏览器切至后台标签页时自动暂停轮询，确保高并发下对 OpenMU 零压力。</div>
  </section>

  <div class="grid grid-2" style="align-items:start">
    <section class="card">
      <div class="card-head">
        <h2>{}<span>各地图在线分布（按人数降序）</span></h2>
        <button type="button" class="btn btn-sm" id="live-map-show-all">显示全部地图</button>
      </div>
      <div id="live-map-cards" class="grid grid-2" style="gap:10px">"#,
        esc(ctx.csrf),
        icons::map_pin(18),
        esc(&snap.source_label_zh),
        snap.total_online,
        snap.maps.len(),
        esc(&snap.fetched_at_bj),
        if default_secs == 0 { " selected" } else { "" },
        if default_secs == 15 { " selected" } else { "" },
        if default_secs == 30 || !matches!(default_secs, 0 | 15 | 60 | 120) { " selected" } else { "" },
        if default_secs == 60 { " selected" } else { "" },
        if default_secs == 120 { " selected" } else { "" },
        icons::refresh(14),
        if let Some(ref note) = snap.note {
            format!(r#"<div class="alert alert-info" style="margin-bottom:8px">{}<span>{}</span></div>"#, icons::info(16), esc(note))
        } else {
            String::new()
        },
        icons::layers(16)
    );

    if snap.maps.is_empty() {
        body.push_str(r#"<div class="empty" style="grid-column:span 2">当前暂无在线玩家或尚未获取到地图分布。</div>"#);
    } else {
        for g in &snap.maps {
            let _ = write!(
                body,
                r#"<button type="button" class="map-dist-card" data-map-num="{}">
  <div class="map-dist-head"><strong>{}</strong><span class="badge badge-green">{} 人</span></div>
  <div class="hint">Map #{} · {}</div>
</button>"#,
                g.map_number,
                esc(&g.map_name_zh),
                g.player_count,
                g.map_number,
                esc(&g.map_name_raw)
            );
        }
    }

    let _ = write!(
        body,
        r##"      </div>
    </section>

    <section class="card">
      <div class="card-head">
        <h2>{}<span>256×256 地图坐标雷达</span></h2>
        <span class="badge badge-gray" id="live-map-radar-label">全部地图</span>
      </div>
      <div class="radar-wrap">
        <svg id="live-map-radar" class="radar-svg" viewBox="0 0 256 256" role="img" aria-label="在线玩家实时坐标雷达图">
          <rect x="0" y="0" width="256" height="256" fill="#0b1120"/>
          <g stroke="#1e293b" stroke-width="0.6">
            <line x1="64" y1="0" x2="64" y2="256"/><line x1="128" y1="0" x2="128" y2="256"/><line x1="192" y1="0" x2="192" y2="256"/>
            <line x1="0" y1="64" x2="256" y2="64"/><line x1="0" y1="128" x2="256" y2="128"/><line x1="0" y1="192" x2="256" y2="192"/>
          </g>
          <g id="live-map-radar-dots">"##,
        icons::activity(16)
    );

    for p in &snap.players {
        let cx = p.x as f64;
        let cy = (255u8.saturating_sub(p.y)) as f64;
        let fill = if p.coord_live { "#22c55e" } else { "#f59e0b" };
        let _ = write!(
            body,
            r##"<circle cx="{cx}" cy="{cy}" r="3.4" fill="{fill}" stroke="#0f172a" stroke-width="0.8"><title>{} ({}) - {} ({}, {}) Lv.{}</title></circle>"##,
            esc(&p.character_name),
            esc(&p.class_zh),
            esc(&p.map_name_zh),
            p.x,
            p.y,
            p.level
        );
    }

    body.push_str(
        r#"          </g>
        </svg>
      </div>
      <div class="hint" style="margin-top:8px">绿点=MCP 实时移动坐标，琥珀点=最近存盘坐标；悬停圆点查看角色与精确 (X, Y)。</div>
    </section>
  </div>

  <section class="card">
    <div class="card-head">
      <h2>"#,
    );
    body.push_str(&icons::users(16));
    body.push_str(
        r#"<span>在线玩家实时明细</span></h2>
      <input type="text" id="live-map-search" placeholder="筛选角色名 / 账号 / 地图 / 战盟" style="max-width:260px">
    </div>
    <div id="live-map-table-wrap">"#,
    );

    if snap.players.is_empty() {
        body.push_str(r#"<div class="empty">当前没有在线玩家。</div>"#);
    } else {
        body.push_str(r#"<div class="table-wrapper"><table><thead><tr><th>角色名</th><th>所属账号</th><th>职业</th><th>等级 / 大师 / 转生</th><th>所在地图与坐标</th><th>战盟</th><th>状态 / 线路</th><th>快捷操作</th></tr></thead><tbody id="live-map-tbody">"#);
        for p in &snap.players {
            let acc_link = if p.login_name.is_empty() {
                "-".to_string()
            } else {
                format!(
                    r#"<a href="/admin/accounts/{}">{}</a>"#,
                    urlencoding::encode(&p.login_name),
                    esc(&p.login_name)
                )
            };
            let kick_btn = if !p.login_name.is_empty() && ctx.has_operator_key {
                format!(
                    r#"<form method="post" action="/admin/accounts/{}/disconnect" style="margin:0" data-confirm-title="强制踢下线" data-confirm="确认强制断开账号「{}」（角色 {}）的游戏连接？" data-confirm-label="确认踢下线"><input type="hidden" name="csrf" value="{}"><input type="hidden" name="back" value="/admin/live-map"><button type="submit" class="btn btn-sm btn-danger">踢下线</button></form>"#,
                    urlencoding::encode(&p.login_name),
                    esc(&p.login_name),
                    esc(&p.character_name),
                    esc(ctx.csrf)
                )
            } else {
                String::new()
            };
            let _ = write!(
                body,
                r#"<tr>
  <th><a href="/characters/{}" target="_blank" rel="noopener">{}</a></th>
  <td>{acc_link}</td>
  <td>{}</td>
  <td class="mono">Lv.{} / M.{} / {}转</td>
  <td><strong>{}</strong> <span class="mono">({}, {})</span></td>
  <td>{}</td>
  <td>{} · {}</td>
  <td><div class="actions-cell">{kick_btn}</div></td>
</tr>"#,
                urlencoding::encode(&p.character_name),
                esc(&p.character_name),
                esc(&p.class_zh),
                p.level,
                p.master_level,
                p.resets,
                esc(&p.map_name_zh),
                p.x,
                p.y,
                esc(if p.guild_name.is_empty() { "-" } else { &p.guild_name }),
                esc(&p.hero_state_zh),
                esc(&p.server_label)
            );
        }
        body.push_str("</tbody></table></div>");
    }

    body.push_str("</div></section></div>");
    admin_layout(ctx, &body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::EffectiveSettings;
    use crate::live_map::{LiveMapGroup, LiveMapPlayer};

    fn sample_admin_settings() -> EffectiveSettings {
        EffectiveSettings {
            site_title: "奇迹世界 MU".to_string(),
            game_domain: "mu.example.com".to_string(),
            game_port: 44405,
            client_download_url: None,
            client_version: "S6E3".to_string(),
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
    fn admin_live_map_renders_refresh_controls_radar_and_chinese_map_names() {
        let s = sample_admin_settings();
        let ctx = AdminCtx {
            settings: &s,
            active: "live_map",
            title: "各地图实时在线监控",
            csrf: "admin-csrf-123",
            uncertain_count: 0,
            has_cashshop_key: true,
            has_operator_key: true,
            has_pg: true,
        };
        let p = LiveMapPlayer {
            character_name: "DragonSlayer".to_string(),
            login_name: "hero".to_string(),
            class_zh: "神骑士".to_string(),
            level: 400,
            master_level: 10,
            resets: 2,
            map_number: 0,
            map_name_zh: "勇者大陆".to_string(),
            map_name_raw: "Lorencia".to_string(),
            x: 125,
            y: 125,
            hero_state_zh: "正常".to_string(),
            guild_name: "龙盟".to_string(),
            server_label: "1 线".to_string(),
            coord_live: true,
        };
        let snap = LiveMapSnapshot {
            fetched_at_bj: "2026-06-07 20:00:00".to_string(),
            fetched_at_unix: 1_780_000_000,
            source: "mcp".to_string(),
            source_label_zh: "内存实时坐标 (MCP)".to_string(),
            total_online: 1,
            maps: vec![LiveMapGroup {
                map_number: 0,
                map_name_zh: "勇者大陆".to_string(),
                map_name_raw: "Lorencia".to_string(),
                player_count: 1,
                players: vec![p.clone()],
            }],
            players: vec![p],
            throttled: false,
            cooldown_remaining_secs: 0,
            note: None,
        };
        let html = admin_live_map_page(&ctx, &snap, None, None);
        assert!(html.contains("勇者大陆"), "missing Chinese map name");
        assert!(html.contains("live-map-refresh-interval"), "missing refresh interval selector");
        assert!(html.contains("live-map-manual-refresh"), "missing manual refresh button");
        assert!(html.contains("live-map-radar"), "missing 256x256 radar SVG");
        assert!(html.contains("DragonSlayer"), "missing online player name");
    }

    #[test]
    fn admin_bundle_builder_and_templates_render_with_csrf_and_chinese_groups() {
        let s = sample_admin_settings();
        let ctx = AdminCtx {
            settings: &s,
            active: "templates",
            title: "礼包模板库",
            csrf: "admin-csrf-456",
            uncertain_count: 0,
            has_cashshop_key: true,
            has_operator_key: true,
            has_pg: true,
        };
        let cat = OpenMuCatalog::default();
        let ov = HashMap::new();
        let html = admin_templates_page(&ctx, &[], &cat, &ov, None, None);
        assert!(html.contains("admin-csrf-456"), "missing CSRF token");
        assert!(html.contains("剑类武器"), "missing Chinese item group 0");
        assert!(html.contains("宝石/药水/宝箱"), "missing Chinese item group 14");
        assert!(html.contains("bundle-builder"), "missing bundle builder widget");
    }
}
