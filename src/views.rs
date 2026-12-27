use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use std::collections::HashMap;
use std::fmt::Write as _;

use crate::catalog::OpenMuCatalog;
use crate::db::{
    AdminStats, AnnouncementRow, AuditLogRow, BatchSummaryRow, CodeFilter, DailyPoint,
    EffectiveSettings, RedeemCodeRow, RedeemLogRow, RewardTemplateRow,
};
use crate::i18n::*;
use crate::icons;
use crate::openmu::*;
use crate::pg::{
    PgAccountAssets, PgAccountDetail, PgAccountRow, PgCharacterDetail, PgCharacterRow,
    PgCharacterStats, PgMapOption, PgPlayerCharSummary, PgStats,
};
use crate::redeem::{parse_code_rewards, summarize_rewards_zh};
use crate::views_admin_ext;

pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn captcha_data_uri(svg: &str) -> String {
    format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg.as_bytes()))
}

pub struct LayoutCtx<'a> {
    pub settings: &'a EffectiveSettings,
    pub active: &'a str,
    pub player_login: Option<&'a str>,
    pub player_csrf: Option<&'a str>,
    pub title: &'a str,
}

fn confirm_dialog_html() -> &'static str {
    r#"<dialog id="confirm-dialog" closedby="any" aria-labelledby="confirm-title">
  <h1 id="confirm-title">请确认操作</h1>
  <p id="confirm-body">确认继续执行此操作吗？</p>
  <div id="confirm-match-wrap" class="field" style="display:none;margin-top:12px">
    <label for="confirm-match-input" id="confirm-match-label">请输入目标名称以确认</label>
    <input type="text" id="confirm-match-input" autocomplete="off" placeholder="输入精确名称">
  </div>
  <form method="dialog" class="dialog-actions">
    <button type="submit" value="cancel" class="btn" autofocus>取消</button>
    <button type="submit" value="confirm" id="confirm-ok-btn" class="btn btn-danger">确认执行</button>
  </form>
</dialog>"#
}

fn aria_current(active: &str, key: &str) -> &'static str {
    if active == key { r#" aria-current="page""# } else { "" }
}

pub fn layout(ctx: &LayoutCtx<'_>, body: &str) -> String {
    let site = esc(&ctx.settings.site_title);
    let page_title = esc(ctx.title);
    let auth_items = if let Some(login) = ctx.player_login {
        let csrf = esc(ctx.player_csrf.unwrap_or(""));
        format!(
            r#"<li><a href="/account"{}>{}<span>{}</span></a></li>
<li><form method="post" action="/logout" style="margin:0"><input type="hidden" name="csrf" value="{csrf}"><button type="submit" class="nav-btn">{}<span>退出</span></button></form></li>"#,
            aria_current(ctx.active, "account"),
            icons::user(15),
            esc(login),
            icons::logout(15)
        )
    } else {
        let reg = if ctx.settings.allow_registration {
            format!(
                r#"<li><a href="/register" class="nav-cta"{}>{}<span>注册账号</span></a></li>"#,
                aria_current(ctx.active, "register"),
                icons::plus(15)
            )
        } else {
            String::new()
        };
        format!(
            r#"<li><a href="/login"{}>{}<span>登录</span></a></li>{reg}"#,
            aria_current(ctx.active, "login"),
            icons::user(15)
        )
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width,initial-scale=1">
  <title>{page_title} - {site}</title>
  <link rel="stylesheet" href="/static/style.css">
</head>
<body class="portal-body">
  <header class="site-header">
    <div class="container header-inner">
      <a class="brand" href="/"><span class="brand-crest">MU</span><span>{site}</span></a>
      <nav aria-label="主导航">
        <button class="menu-button" type="button" popovertarget="site-menu" popovertargetaction="toggle" aria-controls="site-menu">
          {}<span>菜单</span>
        </button>
        <ul id="site-menu" class="site-menu" popover="auto">
          <li><a href="/"{}>{}<span>首页</span></a></li>
          <li><a href="/ranking"{}>{}<span>排行榜</span></a></li>
          <li><a href="/events"{}>{}<span>活动预告</span></a></li>
          <li><a href="/drops"{}>{}<span>掉落与图鉴</span></a></li>
          <li><a href="/settings"{}>{}<span>当前设置</span></a></li>
          <li><a href="/redeem"{}>{}<span>兑换码</span></a></li>
          {auth_items}
        </ul>
      </nav>
    </div>
  </header>
  <main class="container portal-main">
    {body}
  </main>
  <footer class="site-footer">
    <div class="container">
      {site} · {} · 实时同步 OpenMU · <a href="/admin">管理后台</a>
    </div>
  </footer>
  {}
  <div id="toast-region" class="toast-region" aria-live="polite"></div>
  <script src="/static/app.js"></script>
</body>
</html>"#,
        icons::menu(16),
        aria_current(ctx.active, "home"),
        icons::home(15),
        aria_current(ctx.active, "ranking"),
        icons::trophy(15),
        aria_current(ctx.active, "events"),
        icons::calendar(15),
        aria_current(ctx.active, "drops"),
        icons::book(15),
        aria_current(ctx.active, "settings"),
        icons::sliders(15),
        aria_current(ctx.active, "redeem"),
        icons::ticket(15),
        esc(&ctx.settings.client_version),
        confirm_dialog_html()
    )
}

pub struct AdminCtx<'a> {
    pub settings: &'a EffectiveSettings,
    pub active: &'a str,
    pub title: &'a str,
    pub csrf: &'a str,
    pub uncertain_count: i64,
    pub has_cashshop_key: bool,
    pub has_operator_key: bool,
    pub has_pg: bool,
}

pub fn admin_layout(ctx: &AdminCtx<'_>, body: &str) -> String {
    let site = esc(&ctx.settings.site_title);
    let page_title = esc(ctx.title);
    let badge_pending = if ctx.uncertain_count > 0 {
        format!(r#"<span class="badge badge-amber" style="margin-inline-start:auto">{}</span>"#, ctx.uncertain_count)
    } else {
        String::new()
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width,initial-scale=1">
  <title>{page_title} - {site} 后台</title>
  <link rel="stylesheet" href="/static/style.css">
</head>
<body class="admin-shell">
  <div class="admin-layout">
    <aside id="admin-sidebar" class="admin-sidebar" aria-label="后台导航">
      <a class="brand" href="/admin"><span class="brand-crest">MU</span><span>运营控制台</span></a>
      <nav class="admin-nav">
        <div class="admin-nav-section">概览</div>
        <a href="/admin"{}>{}<span>数据总览</span></a>
        <div class="admin-nav-section">资产与兑换</div>
        <a href="/admin/codes"{}>{}<span>兑换码管理</span></a>
        <a href="/admin/templates"{}>{}<span>礼包模板库</span></a>
        <a href="/admin/grants"{}>{}<span>资产发放与查询</span></a>
        <a href="/admin/logs"{}>{}<span>核销与发放日志</span>{badge_pending}</a>
        <div class="admin-nav-section">玩家与运营</div>
        <a href="/admin/live-map"{}>{}<span>各地图在线监控</span></a>
        <a href="/admin/accounts"{}>{}<span>账号与角色管理</span></a>
        <a href="/admin/players"{}>{}<span>玩家与实时运维</span></a>
        <a href="/admin/catalog"{}>{}<span>道具目录与汉化</span></a>
        <a href="/admin/announcements"{}>{}<span>公告与站点设置</span></a>
        <a href="/admin/audit"{}>{}<span>操作审计日志</span></a>
      </nav>
      <div class="admin-sidebar-foot">
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          <span class="badge badge-green">WebManager</span>
          {}
          {}
          {}
        </div>
        <a class="btn btn-sm" href="/" target="_blank" rel="noopener">{}<span>打开玩家前台</span></a>
        <form method="post" action="/admin/logout" style="margin:0">
          <input type="hidden" name="csrf" value="{}">
          <button type="submit" class="btn btn-sm btn-danger btn-block">{}<span>退出后台</span></button>
        </form>
      </div>
    </aside>
    <div class="admin-content">
      <header class="admin-topbar">
        <div class="inline-form">
          <button type="button" class="btn btn-sm admin-mobile-toggle" onclick="toggleAdminSidebar()" aria-label="切换导航菜单">{}</button>
          <strong style="font-size:0.96rem">{page_title}</strong>
        </div>
        <div class="inline-form">
          <span class="mono" style="color:var(--muted);font-size:0.8rem">{}:{}</span>
          <a class="btn btn-sm" href="/admin/codes">{}<span>生成兑换码</span></a>
        </div>
      </header>
      <main class="admin-main">
        {body}
      </main>
    </div>
  </div>
  {}
  <div id="toast-region" class="toast-region" aria-live="polite"></div>
  <script src="/static/app.js"></script>
</body>
</html>"#,
        aria_current(ctx.active, "overview"),
        icons::dashboard(16),
        aria_current(ctx.active, "codes"),
        icons::ticket(16),
        aria_current(ctx.active, "templates"),
        icons::package(16),
        aria_current(ctx.active, "grants"),
        icons::coins(16),
        aria_current(ctx.active, "logs"),
        icons::scroll(16),
        aria_current(ctx.active, "live_map"),
        icons::map_pin(16),
        aria_current(ctx.active, "accounts"),
        icons::shield(16),
        aria_current(ctx.active, "players"),
        icons::users(16),
        aria_current(ctx.active, "catalog"),
        icons::book(16),
        aria_current(ctx.active, "announcements"),
        icons::megaphone(16),
        aria_current(ctx.active, "audit"),
        icons::history(16),
        if ctx.has_cashshop_key {
            r#"<span class="badge badge-blue">CashShop</span>"#
        } else {
            r#"<span class="badge badge-gray">无余额密钥</span>"#
        },
        if ctx.has_operator_key {
            r#"<span class="badge badge-purple">Operator</span>"#
        } else {
            r#"<span class="badge badge-gray">无运维密钥</span>"#
        },
        if ctx.has_pg {
            r#"<span class="badge badge-green">PostgreSQL</span>"#
        } else {
            r#"<span class="badge badge-gray">无库直连</span>"#
        },
        icons::external(14),
        esc(ctx.csrf),
        icons::logout(14),
        icons::menu(16),
        esc(&ctx.settings.game_domain),
        ctx.settings.game_port,
        icons::plus(14),
        confirm_dialog_html()
    )
}

fn render_alert(ok: Option<&str>, err: Option<&str>) -> String {
    let mut s = String::new();
    if let Some(m) = ok {
        let _ = write!(s, r#"<div class="alert alert-ok" role="status">{}<span>{}</span></div>"#, icons::check_circle(18), esc(m));
    }
    if let Some(m) = err {
        let _ = write!(s, r#"<div class="alert alert-err" role="alert">{}<span>{}</span></div>"#, icons::alert_circle(18), esc(m));
    }
    s
}

fn ann_category_badge(cat: &str) -> &'static str {
    match cat {
        "event" => r#"<span class="badge badge-amber">活动</span>"#,
        "maintenance" => r#"<span class="badge badge-red">维护</span>"#,
        "update" => r#"<span class="badge badge-blue">更新</span>"#,
        _ => r#"<span class="badge badge-gold">公告</span>"#,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn home_page(
    ctx: &LayoutCtx<'_>,
    status: Result<&ServerStatus, &str>,
    events: Result<&[ServerEvents], &str>,
    announcements: &[AnnouncementRow],
    top_chars: &[RankingEntry],
    pg_stats: Option<&PgStats>,
    overrides: &HashMap<(String, String), String>,
) -> String {
    let mut body = String::new();

    if let Some(ref banner) = ctx.settings.banner_notice {
        let _ = write!(
            body,
            r#"<div class="alert alert-info">{}<span>{}</span></div>"#,
            icons::megaphone(18),
            esc(banner)
        );
    }

    let (online_num, lines_summary, total_cap) = match status {
        Ok(s) => {
            let online_lines = s.servers.iter().filter(|g| g.is_online).count();
            let total_lines = s.servers.len();
            let cap: i64 = s.servers.iter().map(|g| g.maximum_players).sum();
            let summary = if total_lines > 0 {
                format!("{online_lines} / {total_lines} 条线路运行中")
            } else {
                "服务器状态正常".to_string()
            };
            (format_number(s.players), summary, cap)
        }
        Err(_) => ("--".to_string(), "正在同步服务器脉搏".to_string(), 0),
    };

    // 提取全服最近一场即将开启的活动，用于首页动态脉搏卡片
    let mut flat_events: Vec<(&str, &ScheduledEvent)> = Vec::new();
    if let Ok(servers) = events {
        for sv in servers {
            for ev in &sv.events {
                flat_events.push((&sv.server_name, ev));
            }
        }
        flat_events.sort_by(|a, b| a.1.next_start_utc.cmp(&b.1.next_start_utc));
    }
    let next_ev_html = if let Some((_, ev)) = flat_events.first() {
        format!(
            r#"<div class="pulse-row"><span>下场活动</span><strong>{}</strong></div>
      <div class="pulse-row"><span>开启倒计时</span><strong class="mono" data-countdown-utc="{}">{}</strong></div>"#,
            esc(&event_name_zh_with(&ev.name, overrides)),
            esc(&ev.next_start_utc),
            esc(&format_countdown(&ev.next_start_utc))
        )
    } else {
        r#"<div class="pulse-row"><span>活动排期</span><strong><a href="/events">查看活动预告</a></strong></div>"#.to_string()
    };

    let mut actions = String::new();
    if ctx.player_login.is_some() {
        let _ = write!(actions, r#"<a class="btn btn-primary" href="/account">{}<span>进入个人中心</span></a>"#, icons::user(16));
    } else if ctx.settings.allow_registration {
        let _ = write!(actions, r#"<a class="btn btn-primary" href="/register">{}<span>立即注册账号</span></a>"#, icons::plus(16));
        let _ = write!(actions, r#"<a class="btn" href="/login">{}<span>登录管理账号</span></a>"#, icons::user(16));
    } else {
        let _ = write!(actions, r#"<a class="btn btn-primary" href="/login">{}<span>登录管理账号</span></a>"#, icons::user(16));
    }
    if ctx.settings.allow_redeem {
        let _ = write!(actions, r#"<a class="btn" href="/redeem">{}<span>礼包兑换中心</span></a>"#, icons::ticket(16));
    }
    if let Some(ref dl) = ctx.settings.client_download_url {
        if dl.starts_with("http://") || dl.starts_with("https://") {
            let _ = write!(
                actions,
                r#"<a class="btn" href="{}" target="_blank" rel="noopener">{}<span>下载客户端</span></a>"#,
                esc(dl),
                icons::download(16)
            );
        }
    }

    let _ = write!(
        body,
        r#"<section class="hero">
  <div>
    <div class="hero-kicker">{}<span>{}</span></div>
    <h1>{}</h1>
    <p>自助注册账号、管理角色属性与多套加点预设、查看周期成长收益、预览并批量兑换道具/商城礼包，一站式掌握勇者大陆实时战况。</p>
    <div class="hero-actions">{actions}</div>
  </div>
  <div class="hero-stat">
    <div class="pulse-live"><span class="pulse-dot"></span><span>实时服务器脉搏</span></div>
    <div class="num">{online_num}</div>
    <div class="label">当前在线冒险者</div>
    <div class="conn">
      <div class="pulse-row"><span>线路状态</span><strong>{}</strong></div>
      {next_ev_html}
    </div>
  </div>
</section>"#,
        icons::shield(14),
        esc(&ctx.settings.client_version),
        esc(&ctx.settings.site_title),
        esc(&lines_summary)
    );

    // 动态亮点条（全服概况 + 战力 Top 3）
    if ctx.settings.show_home_highlights {
        if let Some(ps) = pg_stats {
            let _ = write!(
                body,
                r#"<div class="grid grid-4" style="margin-bottom:18px">
  <div class="stat-card"><div class="label">注册冒险账号</div><div class="value gold">{}</div><div class="sub">大陆常驻勇士</div></div>
  <div class="stat-card"><div class="label">已创建角色</div><div class="value">{}</div><div class="sub">全职业活跃角色</div></div>
  <div class="stat-card"><div class="label">活跃战盟</div><div class="value green">{}</div><div class="sub">攻城与联盟势力</div></div>
  <div class="stat-card"><div class="label">服务器总承载</div><div class="value amber">{}</div><div class="sub">{}</div></div>
</div>"#,
                format_number(ps.total_accounts),
                format_number(ps.total_characters),
                format_number(ps.total_guilds),
                if total_cap > 0 { format_number(total_cap) } else { "-".to_string() },
                esc(&lines_summary)
            );
        }
        if !top_chars.is_empty() {
            body.push_str(&format!(
                r#"<section class="card"><div class="card-head"><h2>{}<span>勇者大陆巅峰三强</span></h2><a href="/ranking" class="btn btn-sm">{}<span>完整榜单</span></a></div><div class="grid grid-3">"#,
                icons::trophy(18),
                icons::trophy(14)
            ));
            for (idx, r) in top_chars.iter().take(3).enumerate() {
                let medal = match idx {
                    0 => r#"<span class="badge badge-gold">#1 榜首</span>"#,
                    1 => r#"<span class="badge badge-blue">#2 亚军</span>"#,
                    _ => r#"<span class="badge badge-amber">#3 季军</span>"#,
                };
                let enc = urlencoding::encode(&r.name);
                let guild = r.guild_name.as_deref().unwrap_or("无战盟");
                let _ = write!(
                    body,
                    r#"<a class="podium-card" href="/characters/{enc}">
  <div class="podium-top">{medal}<span class="muted">{}</span></div>
  <div class="podium-name">{}</div>
  <div class="podium-meta">{}转 · Lv.{} · 大师 {} · 战盟：{}</div>
</a>"#,
                    esc(&class_name_zh(&r.class_name)),
                    esc(&r.name),
                    r.resets,
                    r.level,
                    r.master_level,
                    esc(guild)
                );
            }
            body.push_str("</div></section>");
        }
    }

    // 公告栏（若有）
    if !announcements.is_empty() {
        body.push_str(&format!(
            r#"<section class="card gold"><div class="card-head"><h2>{}<span>最新公告</span></h2></div><div class="ann-list">"#,
            icons::megaphone(18)
        ));
        for a in announcements {
            let pin_cls = if a.pinned == 1 { " pinned" } else { "" };
            let pin_badge = if a.pinned == 1 {
                format!(r#"<span class="badge badge-gold">{}<span>置顶</span></span>"#, icons::pin(12))
            } else {
                String::new()
            };
            let _ = write!(
                body,
                r#"<article class="ann-item{pin_cls}">
  <div class="ann-meta">{pin_badge}{}<span class="mono">{}</span></div>
  <div class="ann-title">{}</div>
  <p class="ann-content">{}</p>
</article>"#,
                ann_category_badge(&a.category),
                esc(&format_utc_to_beijing(&a.created_at)),
                esc(&a.title),
                esc(&a.content)
            );
        }
        body.push_str("</div></section>");
    }

    // 游戏线路状态
    body.push_str(&format!(
        r#"<section class="card"><div class="card-head"><h2>{}<span>游戏服务器状态</span></h2><a href="/ranking" class="btn btn-sm">{}<span>查看排行榜</span></a></div>"#,
        icons::server(18),
        icons::trophy(14)
    ));
    match status {
        Ok(st) if !st.servers.is_empty() => {
            body.push_str(r#"<div class="grid grid-3">"#);
            for gs in &st.servers {
                let pct = if gs.maximum_players > 0 {
                    ((gs.players * 100) / gs.maximum_players).clamp(0, 100)
                } else {
                    0
                };
                let badge = if gs.is_online {
                    r#"<span class="badge badge-green">运行中</span>"#
                } else {
                    r#"<span class="badge badge-red">维护中</span>"#
                };
                let _ = write!(
                    body,
                    r#"<div class="stat-card">
  <div class="label"><strong>{}</strong>{badge}</div>
  <div class="sub">在线人数：<span class="mono">{} / {}</span></div>
  <div class="bar"><span style="width:{pct}%"></span></div>
</div>"#,
                    esc(&server_name_zh(&gs.name)),
                    gs.players,
                    gs.maximum_players
                );
            }
            body.push_str("</div>");
        }
        Ok(_) => body.push_str(r#"<div class="empty">当前暂无已配置的游戏线路。</div>"#),
        Err(e) => {
            let _ = write!(body, r#"<div class="alert alert-err">{}<span>{}</span></div>"#, icons::alert_circle(16), esc(e));
        }
    }
    body.push_str("</section>");

    // 即将开启的活动
    body.push_str(&format!(
        r#"<section class="card"><div class="card-head"><h2>{}<span>即将开启的活动</span></h2><a href="/events" class="btn btn-sm">{}<span>全部活动</span></a></div>"#,
        icons::calendar(18),
        icons::calendar(14)
    ));
    match events {
        Ok(_) => {
            if flat_events.is_empty() {
                body.push_str(r#"<div class="empty">暂无近期定时活动信息。</div>"#);
            } else {
                body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="home-events-cap" class="table-wrapper"><table><caption id="home-events-cap">近期即将开启的定时活动（北京时间 UTC+8）</caption><thead><tr><th>活动名称</th><th>所在线路</th><th>开启时间</th><th>倒计时</th></tr></thead><tbody>"#);
                for (sname, ev) in flat_events.into_iter().take(6) {
                    let _ = write!(
                        body,
                        r#"<tr><th>{}</th><td data-label="所在线路">{}</td><td data-label="开启时间" class="mono">{}</td><td data-label="倒计时"><span class="badge badge-amber" data-countdown-utc="{}">{}</span></td></tr>"#,
                        esc(&event_name_zh_with(&ev.name, overrides)),
                        esc(&server_name_zh(sname)),
                        esc(&format_utc_to_beijing(&ev.next_start_utc)),
                        esc(&ev.next_start_utc),
                        esc(&format_countdown(&ev.next_start_utc))
                    );
                }
                body.push_str("</tbody></table></div>");
            }
        }
        Err(e) => {
            let _ = write!(body, r#"<div class="alert alert-err">{}<span>{}</span></div>"#, icons::alert_circle(16), esc(e));
        }
    }
    body.push_str("</section>");

    layout(ctx, &body)
}

pub fn register_page(
    ctx: &LayoutCtx<'_>,
    captcha_id: &str,
    captcha_svg: &str,
    ok: Option<&str>,
    err: Option<&str>,
    prev_login: &str,
    prev_email: &str,
) -> String {
    let alert = render_alert(ok, err);
    let body = if !ctx.settings.allow_registration {
        format!(
            r#"<div class="card form-narrow"><h2>{}<span>注册已暂停</span></h2><div class="alert alert-info">{}<span>{}</span></div><a class="btn btn-primary btn-block" href="/login">返回登录</a></div>"#,
            icons::shield(18),
            icons::info(16),
            esc(&ctx.settings.register_closed_message)
        )
    } else {
        let uri = captcha_data_uri(captcha_svg);
        format!(
            r#"<div class="card gold form-narrow">
  <h2>{}<span>注册游戏账号</span></h2>
  <p class="muted">注册成功后可立即使用该账号登录游戏客户端。</p>
  {alert}
  <form method="post" action="/register">
    <div class="field">
      <label for="login_name">游戏账号</label>
      <span id="reg-login-hint" class="hint">3～10 位可见英文字符、数字或符号（不可含空格或中文）。</span>
      <input type="text" id="login_name" name="login_name" value="{}" minlength="3" maxlength="10" pattern="[\x21-\x7E]{{3,10}}" required autocomplete="username" aria-describedby="reg-login-hint" data-error="reg-login-err" placeholder="例如：hero2026">
      <div id="reg-login-err" class="error-msg">{}<span>请输入 3～10 位可见英文/数字/符号，且不含空格。</span></div>
    </div>
    <div class="field">
      <label for="password">登录密码</label>
      <span id="reg-pwd-hint" class="hint">3～20 位可见英文字符、数字或符号。</span>
      <input type="password" id="password" name="password" minlength="3" maxlength="20" pattern="[\x20-\x7E]{{3,20}}" required autocomplete="new-password" aria-describedby="reg-pwd-hint" data-error="reg-pwd-err" placeholder="设置登录密码">
      <div id="reg-pwd-err" class="error-msg">{}<span>请输入 3～20 位可见英文字符。</span></div>
    </div>
    <div class="field">
      <label for="confirm_password">确认密码</label>
      <input type="password" id="confirm_password" name="confirm_password" minlength="3" maxlength="20" required autocomplete="new-password" data-error="reg-pwd2-err" placeholder="再次输入登录密码">
      <div id="reg-pwd2-err" class="error-msg">{}<span>请再次输入密码。</span></div>
    </div>
    <div class="field">
      <label for="email">电子邮箱（可选）</label>
      <span id="reg-mail-hint" class="hint">格式如 you@example.com，不需要可留空。</span>
      <input type="email" id="email" name="email" value="{}" maxlength="120" autocomplete="email" aria-describedby="reg-mail-hint" data-error="reg-mail-err" placeholder="可选填写">
      <div id="reg-mail-err" class="error-msg">{}<span>请输入有效的电子邮箱地址。</span></div>
    </div>
    <div class="field">
      <label for="captcha_code">图形验证码</label>
      <span id="reg-cap-hint" class="hint">点击右侧图片可刷新验证码。</span>
      <input type="hidden" id="reg_captcha_id" name="captcha_id" value="{}">
      <div class="captcha-row">
        <input type="text" id="captcha_code" name="captcha_code" minlength="4" maxlength="4" required autocomplete="off" aria-describedby="reg-cap-hint" data-error="reg-cap-err" placeholder="4 位字符">
        <img id="reg_captcha_img" class="captcha-img" src="{uri}" alt="点击刷新验证码" title="点击刷新验证码" onclick="refreshCaptcha('reg_captcha_img','reg_captcha_id')">
      </div>
      <div id="reg-cap-err" class="error-msg">{}<span>请输入 4 位图形验证码。</span></div>
    </div>
    <button type="submit" class="btn btn-primary btn-block">立即注册</button>
  </form>
  <p class="hint" style="text-align:center;margin-top:14px">已有账号？<a href="/login">点此登录</a></p>
</div>"#,
            icons::plus(18),
            esc(prev_login),
            icons::alert_circle(14),
            icons::alert_circle(14),
            icons::alert_circle(14),
            esc(prev_email),
            icons::alert_circle(14),
            esc(captcha_id),
            icons::alert_circle(14)
        )
    };
    layout(ctx, &body)
}

pub fn login_page(
    ctx: &LayoutCtx<'_>,
    captcha_id: &str,
    captcha_svg: &str,
    ok: Option<&str>,
    err: Option<&str>,
    prev_login: &str,
    next_url: &str,
) -> String {
    let alert = render_alert(ok, err);
    let uri = captcha_data_uri(captcha_svg);
    let body = format!(
        r#"<div class="card gold form-narrow">
  <h2>{}<span>登录玩家中心</span></h2>
  <p class="muted">使用您的游戏账号登录，查看角色状态、修改密码或兑换奖励。</p>
  {alert}
  <form method="post" action="/login">
    <input type="hidden" name="next" value="{}">
    <div class="field">
      <label for="login_name">游戏账号</label>
      <input type="text" id="login_name" name="login_name" value="{}" maxlength="10" required autocomplete="username" data-error="login-user-err" placeholder="请输入游戏账号">
      <div id="login-user-err" class="error-msg">{}<span>请输入游戏账号。</span></div>
    </div>
    <div class="field">
      <label for="password">登录密码</label>
      <input type="password" id="password" name="password" maxlength="20" required autocomplete="current-password" data-error="login-pwd-err" placeholder="请输入游戏密码">
      <div id="login-pwd-err" class="error-msg">{}<span>请输入登录密码。</span></div>
    </div>
    <div class="field">
      <label for="captcha_code">图形验证码</label>
      <span id="login-cap-hint" class="hint">点击右侧图片可刷新。</span>
      <input type="hidden" id="login_captcha_id" name="captcha_id" value="{}">
      <div class="captcha-row">
        <input type="text" id="captcha_code" name="captcha_code" minlength="4" maxlength="4" required autocomplete="off" aria-describedby="login-cap-hint" data-error="login-cap-err" placeholder="4 位字符">
        <img id="login_captcha_img" class="captcha-img" src="{uri}" alt="点击刷新验证码" title="点击刷新验证码" onclick="refreshCaptcha('login_captcha_img','login_captcha_id')">
      </div>
      <div id="login-cap-err" class="error-msg">{}<span>请输入 4 位图形验证码。</span></div>
    </div>
    <button type="submit" class="btn btn-primary btn-block">登录</button>
  </form>
  <p class="hint" style="text-align:center;margin-top:14px">还没有账号？<a href="/register">立即注册</a></p>
</div>"#,
        icons::user(18),
        esc(next_url),
        esc(prev_login),
        icons::alert_circle(14),
        icons::alert_circle(14),
        esc(captcha_id),
        icons::alert_circle(14)
    );
    layout(ctx, &body)
}

#[allow(clippy::too_many_arguments)]
pub fn account_page(
    ctx: &LayoutCtx<'_>,
    csrf: &str,
    login_name: &str,
    snapshot: Option<&WebsiteAccount>,
    pg_chars: Option<&[PgPlayerCharSummary]>,
    assets: Option<&PgAccountAssets>,
    cash_shop: Option<&CashShopSummary>,
    has_cashshop_key: bool,
    logs: &[RedeemLogRow],
    overrides: &HashMap<(String, String), String>,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = format!(
        r#"<div class="page-head"><div><h1>{}<span>个人中心</span></h1><p>当前登录账号：<strong>{}</strong></p></div><a class="btn btn-primary" href="/redeem">{}<span>礼包兑换中心（支持批量）</span></a></div>"#,
        icons::user(22),
        esc(login_name),
        icons::ticket(15)
    );
    body.push_str(&render_alert(ok, err));

    body.push_str(r#"<div class="grid grid-4" style="margin-bottom:18px">"#);
    if let Some(acc) = snapshot {
        let state_badge = if acc.state == "Normal" || acc.state == "GameMaster" {
            format!(r#"<span class="badge badge-green">{}</span>"#, account_state_label(&acc.state))
        } else {
            format!(r#"<span class="badge badge-red">{}</span>"#, account_state_label(&acc.state))
        };
        let online_text = if acc.is_online {
            r#"<span class="badge badge-green">游戏中在线</span>"#
        } else if acc.is_offline_leveling {
            r#"<span class="badge badge-amber">离线挂机中</span>"#
        } else {
            r#"<span class="badge badge-gray">当前离线</span>"#
        };
        let _ = write!(
            body,
            r#"<div class="stat-card"><div class="label">账号状态</div><div style="margin-top:8px;display:flex;gap:6px;flex-wrap:wrap">{state_badge}{online_text}</div><div class="sub">在线状态为登录网站时快照</div></div>"#
        );
    } else {
        body.push_str(r#"<div class="stat-card"><div class="label">账号状态</div><div class="value" style="font-size:1.1rem">已登录</div><div class="sub">重新登录可刷新状态快照</div></div>"#);
    }

    if let Some(cs) = cash_shop {
        let legacy_sub = if cs.w_coin_c > 0 || cs.w_coin_p > 0 {
            format!(
                "历史余额：WCoinC {} · WCoinP {}",
                format_number(cs.w_coin_c),
                format_number(cs.w_coin_p)
            )
        } else {
            "全服统一货币（原哥布林币）· 按 X 键打开商城".to_string()
        };
        let _ = write!(
            body,
            r#"<div class="stat-card" style="grid-column:span 2"><div class="label">小霸王币余额（统一货币）</div><div class="value gold">{}</div><div class="sub">{legacy_sub}</div></div>"#,
            format_number(cs.goblin_points)
        );
    } else if let Some(ast) = assets {
        let legacy_sub = if ast.w_coin_c > 0 || ast.w_coin_p > 0 {
            format!(
                "历史余额：WCoinC {} · WCoinP {}",
                format_number(ast.w_coin_c as i64),
                format_number(ast.w_coin_p as i64)
            )
        } else {
            "实时读取游戏内积分 · 按 X 键打开商城使用".to_string()
        };
        let _ = write!(
            body,
            r#"<div class="stat-card" style="grid-column:span 2"><div class="label">小霸王币余额（游戏内积分）</div><div class="value gold">{}</div><div class="sub">{legacy_sub}</div></div>"#,
            format_number(ast.goblin_points as i64)
        );
    } else if has_cashshop_key {
        body.push_str(r#"<div class="stat-card" style="grid-column:span 2"><div class="label">小霸王币余额</div><div class="sub" style="margin-top:8px">暂未读取到余额，请稍后刷新或进入游戏商城查看。</div></div>"#);
    } else {
        body.push_str(r#"<div class="stat-card" style="grid-column:span 2"><div class="label">商城资产说明</div><div class="sub" style="margin-top:8px">兑换码发放的<strong>小霸王币</strong>（原哥布林币）将在您下次打开游戏内商城（按 X 键）时自动到账。<a href="/settings#xshop">查看 X 店在售清单 →</a></div></div>"#);
    }
    body.push_str("</div>");

    // 我的角色列表（优先实时 PG，提供直达「角色管理」工作台按钮）
    body.push_str(&format!(
        r#"<section class="card"><div class="card-head"><h2>{}<span>我的角色与成长管理</span></h2><span class="hint">点击「角色管理」可查看周期收益、守恒洗点、批量加点与多套加点预设</span></div>"#,
        icons::sword(18)
    ));
    if let Some(chars) = pg_chars {
        if chars.is_empty() {
            body.push_str(r#"<div class="empty">您的账号下还没有创建角色，登录游戏即可创建。</div>"#);
        } else {
            body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="my-chars-cap" class="table-wrapper"><table><caption id="my-chars-cap">当前账号下的角色实时数据</caption><thead><tr><th>角色名</th><th>职业</th><th>等级 / 大师</th><th>转生</th><th>自由点</th><th>金币 (Zen)</th><th>所在位置</th><th>操作</th></tr></thead><tbody>"#);
            for ch in chars {
                let encoded = urlencoding::encode(&ch.name);
                let _ = write!(
                    body,
                    r#"<tr><th><a href="/account/characters/{encoded}">{}</a></th><td data-label="职业">{}</td><td data-label="等级" class="mono">{} / {}</td><td data-label="转生" class="mono">{}</td><td data-label="自由点" class="mono">{}</td><td data-label="金币" class="mono">{}</td><td data-label="位置">{} ({}, {})</td><td data-label="操作"><div class="actions-cell"><a class="btn btn-sm btn-primary" href="/account/characters/{encoded}">{}<span>角色管理</span></a><a class="btn btn-sm" href="/characters/{encoded}">装备</a></div></td></tr>"#,
                    esc(&ch.name),
                    esc(&class_name_zh(&ch.class_name)),
                    ch.level,
                    ch.master_level,
                    ch.resets,
                    format_number(ch.level_up_points as i64),
                    format_number(ch.money as i64),
                    esc(&map_name_zh_with(ch.map_name.as_deref(), overrides)),
                    ch.position_x,
                    ch.position_y,
                    icons::sliders(13)
                );
            }
            body.push_str("</tbody></table></div>");
        }
    } else {
        match snapshot {
            Some(acc) if !acc.characters.is_empty() => {
                body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="my-chars-cap" class="table-wrapper"><table><caption id="my-chars-cap">当前账号下的角色列表与位置快照</caption><thead><tr><th>角色名</th><th>职业</th><th>等级</th><th>大师</th><th>转生</th><th>金币 (Zen)</th><th>所在位置</th><th>操作</th></tr></thead><tbody>"#);
                for ch in &acc.characters {
                    let encoded = urlencoding::encode(&ch.name);
                    let _ = write!(
                        body,
                        r#"<tr><th><a href="/characters/{encoded}">{}</a></th><td data-label="职业">{}</td><td data-label="等级" class="mono">{}</td><td data-label="大师" class="mono">{}</td><td data-label="转生" class="mono">{}</td><td data-label="金币" class="mono">{}</td><td data-label="位置">{} ({}, {})</td><td data-label="操作"><a class="btn btn-sm" href="/characters/{encoded}">查看装备</a></td></tr>"#,
                        esc(&ch.name),
                        esc(&class_name_zh(&ch.class_name)),
                        ch.level,
                        ch.master_level,
                        ch.resets,
                        format_number(ch.money),
                        esc(&map_name_zh_with(ch.map_name.as_deref(), overrides)),
                        ch.position_x,
                        ch.position_y
                    );
                }
                body.push_str("</tbody></table></div>");
            }
            Some(_) => body.push_str(r#"<div class="empty">您的账号下还没有创建角色，登录游戏即可创建。</div>"#),
            None => body.push_str(r#"<div class="empty">会话快照已过期，重新登录后即可查看最新角色与坐标。</div>"#),
        }
    }
    body.push_str("</section>");

    // A4 账号公共仓库与宝石/金币资产总览
    if let Some(ast) = assets {
        let vault_tag = if !ast.vault_initialized {
            r#"<span class="badge badge-gray">尚未开启仓库</span>"#
        } else if ast.is_vault_extended {
            r#"<span class="badge badge-gold">已扩展双页仓库 (240 格)</span>"#
        } else {
            r#"<span class="badge badge-green">标准公共仓库 (120 格)</span>"#
        };
        let _ = write!(
            body,
            r#"<section class="card">
  <div class="card-head"><h2>{}<span>公共仓库与角色资产总览</span></h2>{vault_tag}</div>
  <div class="grid grid-3" style="margin-bottom:14px">
    <div class="stat-card"><div class="label">公共仓库金币 (Zen)</div><div class="value gold">{}</div></div>
    <div class="stat-card"><div class="label">全角色背包金币合计</div><div class="value">{}</div></div>
    <div class="stat-card"><div class="label">账号总金币资产</div><div class="value green">{}</div></div>
  </div>"#,
            icons::package(18),
            format_number(ast.vault_money),
            format_number(ast.total_char_money),
            format_number(ast.vault_money + ast.total_char_money)
        );
        if !ast.jewel_counts.is_empty() {
            body.push_str(r#"<div class="jewel-strip">"#);
            for (jname, cnt) in &ast.jewel_counts {
                let _ = write!(
                    body,
                    r#"<span class="jewel-pill"><span>{}</span><strong class="mono">×{}</strong></span>"#,
                    esc(jname),
                    cnt
                );
            }
            body.push_str("</div>");
        }
        if !ast.recent_items.is_empty() {
            let _ = write!(
                body,
                r#"<details style="margin-top:12px"><summary class="btn btn-sm">展开查看仓库与背包物品清单（共 {} 件）</summary><div class="table-wrapper" style="margin-top:10px"><table><thead><tr><th>存放位置</th><th>物品名称（简体中文）</th><th>强化</th><th>耐久/数量</th></tr></thead><tbody>"#,
                ast.recent_items.len()
            );
            for it in &ast.recent_items {
                let zh = item_name_zh(Some(it.group), Some(it.number), &it.raw_name, overrides);
                let lv = if it.level > 0 { format!("+{}", it.level) } else { "-".to_string() };
                let _ = write!(
                    body,
                    r#"<tr><td>{}</td><th>{}</th><td class="mono">{lv}</td><td class="mono">{:.0}</td></tr>"#,
                    esc(&it.storage_label),
                    esc(&zh),
                    it.durability
                );
            }
            body.push_str("</tbody></table></div></details>");
        }
        body.push_str("</section>");
    }

    let redeem_card = if ctx.settings.allow_redeem {
        format!(
            r#"<section class="card gold">
  <h2>{}<span>快速兑换礼包 / 福利码</span></h2>
  <p class="muted">支持商城币、游戏金币、装备与宝石组合礼包，支持一次批量输入多个兑换码，并提供<strong>兑换前物品预览与自选公共仓库/角色背包</strong>。</p>
  <a class="btn btn-primary btn-block" href="/redeem">{}<span>进入批量预览兑换中心</span></a>
</section>"#,
            icons::ticket(18),
            icons::ticket(15)
        )
    } else {
        format!(
            r#"<section class="card"><h2>{}<span>兑换功能维护中</span></h2><div class="alert alert-info">{}<span>管理员暂时关闭了兑换码入口，请稍后再试。</span></div></section>"#,
            icons::ticket(18),
            icons::info(16)
        )
    };

    let _ = write!(
        body,
        r#"<div class="grid grid-2">
  {redeem_card}
  <section class="card">
    <h2>{}<span>修改游戏密码</span></h2>
    <p class="muted">请先退出游戏角色（离线挂机状态同样无法修改）。</p>
    <form method="post" action="/account/password">
      <input type="hidden" name="csrf" value="{}">
      <div class="field">
        <label for="current_password">当前密码</label>
        <input type="password" id="current_password" name="current_password" maxlength="20" required autocomplete="current-password">
      </div>
      <div class="form-row">
        <div class="field">
          <label for="new_password">新密码</label>
          <span id="acc-npwd-hint" class="hint">3～20 位可见英文字符。</span>
          <input type="password" id="new_password" name="new_password" minlength="3" maxlength="20" pattern="[\x20-\x7E]{{3,20}}" required autocomplete="new-password" aria-describedby="acc-npwd-hint">
        </div>
        <div class="field">
          <label for="confirm_password">确认新密码</label>
          <input type="password" id="confirm_password" name="confirm_password" minlength="3" maxlength="20" required autocomplete="new-password">
        </div>
      </div>
      <button type="submit" class="btn btn-block">确认修改密码</button>
    </form>
  </section>
</div>"#,
        icons::key(18),
        esc(csrf)
    );

    if let Some(cs) = cash_shop {
        if !cs.grants.is_empty() {
            body.push_str(&format!(
                r#"<section class="card"><h2>{}<span>游戏商城发放记录（含待领取）</span></h2><div tabindex="0" role="region" aria-labelledby="cs-grants-cap" class="table-wrapper"><table><caption id="cs-grants-cap">最近 15 笔商城积分变动记录</caption><thead><tr><th>币种</th><th>金额</th><th>说明</th><th>发放时间</th><th>到账状态</th></tr></thead><tbody>"#,
                icons::coins(18)
            ));
            for g in cs.grants.iter().take(15) {
                let status_badge = if let Some(ref applied) = g.applied_at {
                    format!(r#"<span class="badge badge-green">已到账 {}</span>"#, esc(&format_utc_to_beijing(applied)))
                } else {
                    r#"<span class="badge badge-amber">待打开商城领取</span>"#.to_string()
                };
                let sign = if g.amount >= 0 { "+" } else { "" };
                let _ = write!(
                    body,
                    r#"<tr><th>{}</th><td data-label="金额" class="mono">{sign}{}</td><td data-label="说明">{}</td><td data-label="时间" class="mono">{}</td><td data-label="状态">{status_badge}</td></tr>"#,
                    esc(coin_type_label(&g.coin_type)),
                    format_number(g.amount as i64),
                    esc(g.reason.as_deref().unwrap_or("-")),
                    esc(&format_utc_to_beijing(&g.created_at))
                );
            }
            body.push_str("</tbody></table></div></section>");
        }
    }

    body.push_str(&format!(r#"<section class="card"><h2>{}<span>我的兑换记录</span></h2>"#, icons::history(18)));
    if logs.is_empty() {
        body.push_str(r#"<div class="empty">暂无兑换记录。</div>"#);
    } else {
        body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="my-logs-cap" class="table-wrapper"><table><caption id="my-logs-cap">本账号通过门户兑换的历史记录</caption><thead><tr><th>兑换码</th><th>奖励内容</th><th>发放目标</th><th>时间（北京时间）</th><th>状态</th></tr></thead><tbody>"#);
        for l in logs {
            let reward_text = if !l.reward_summary.trim().is_empty() {
                l.reward_summary.clone()
            } else {
                let sign = if l.amount >= 0 { "+" } else { "" };
                format!("{sign}{} {}", format_number(l.amount), coin_type_label(&l.coin_type))
            };
            let target_text = if !l.delivery_target.trim().is_empty() {
                l.delivery_target.as_str()
            } else {
                "商城账号"
            };
            let _ = write!(
                body,
                r#"<tr><th class="mono">{}</th><td data-label="奖励内容">{}</td><td data-label="发放目标">{}</td><td data-label="时间" class="mono">{}</td><td data-label="状态">{}</td></tr>"#,
                esc(&l.code_text),
                esc(&reward_text),
                esc(target_text),
                esc(&format_utc_to_beijing(&l.created_at)),
                status_badge_html(&l.status)
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str("</section>");

    layout(ctx, &body)
}

pub fn redeem_page(
    ctx: &LayoutCtx<'_>,
    csrf: Option<&str>,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let alert = render_alert(ok, err);
    let inner = if !ctx.settings.allow_redeem {
        format!(r#"<div class="alert alert-info">{}<span>管理员暂时关闭了兑换码功能，请稍后再试。</span></div>"#, icons::info(16))
    } else if let Some(login) = ctx.player_login {
        format!(
            r#"<p class="muted">当前领取账号：<strong>{}</strong> · 支持单码与批量兑换（一次最多 20 个，按换行、逗号或分号分隔），先预览物品详情再确认发放。</p>
<div id="redeem-workbench" data-csrf="{}">
  <div class="field">
    <label for="redeem-codes-input">输入兑换码（支持批量粘贴，最多 20 个）</label>
    <span class="hint">不区分大小写；重复输入将自动去重；已兑换过的码会在预览中明确提示您的兑换时间。</span>
    <textarea id="redeem-codes-input" rows="4" placeholder="例如：&#10;MU-XXXX-XXXX-XXXX&#10;VIP-YYYY-YYYY-YYYY" style="text-transform:uppercase;letter-spacing:1px;font-family:var(--mono)"></textarea>
  </div>
  <div class="inline-form" style="margin-bottom:14px">
    <button type="button" id="redeem-preview-btn" class="btn btn-primary">{}<span>校验并预览奖励</span></button>
    <button type="button" id="redeem-clear-btn" class="btn">清空</button>
  </div>
  <div id="redeem-preview-panel" style="display:none"></div>
  <div id="redeem-target-panel" class="target-panel" style="display:none"></div>
  <div id="redeem-confirm-bar" style="display:none;margin-top:14px">
    <button type="button" id="redeem-confirm-btn" class="btn btn-primary btn-block">{}<span>确认兑换全部有效码</span></button>
  </div>
  <div id="redeem-result-panel" style="display:none;margin-top:14px"></div>
</div>
<p class="hint" style="text-align:center;margin-top:16px"><a href="/account">前往个人中心查看仓库资产与历史兑换记录</a></p>"#,
            esc(login),
            esc(csrf.unwrap_or("")),
            icons::search(15),
            icons::check_circle(15)
        )
    } else {
        format!(
            r#"<div class="alert alert-info">{}<span>请先登录您的游戏账号，再进行兑换码预览与领取。</span></div>
<div style="display:flex;gap:10px;flex-wrap:wrap">
  <a class="btn btn-primary" style="flex:1" href="/login?next=/redeem">登录游戏账号</a>
  <a class="btn" style="flex:1" href="/register">注册新账号</a>
</div>"#,
            icons::info(16)
        )
    };

    let body = format!(
        r#"<div class="card gold" style="max-width:860px;margin-inline:auto">
  <h2>{}<span>兑换码与礼包中心</span></h2>
  {alert}
  {inner}
</div>
<div class="card" style="max-width:860px;margin-inline:auto">
  <h3>{}<span>兑换与防吞码安全说明</span></h3>
  <ul style="margin:0;padding-left:20px;color:var(--muted);font-size:0.9rem;display:grid;gap:6px">
    <li>全服已统一单币制：积分奖励仅发放<strong>小霸王币</strong>（原哥布林币），同时支持<strong>游戏金币 (Zen)</strong> 与<strong>装备 / 宝石 / 套装 / 镶嵌物品</strong>组合礼包。</li>
    <li>小霸王币可在游戏内按 <strong>X 键</strong>打开商城选购 98 款道具与 7/30 天持久 Buff；<a href="/settings#xshop">点此浏览当前 X 店全部商品与价格 →</a></li>
    <li>包含游戏内道具或金币时，您可在确认前自选发放至<strong>「公共仓库」</strong>或<strong>「指定角色背包」</strong>（角色绑定物品将自动锁定为指定角色背包）。</li>
    <li>确认前系统自动检测账号离线状态与 2D 网格空间碰撞；若空间不足或账号在线将直接拦截并提示，<strong>绝不消耗任何兑换码</strong>。</li>
  </ul>
</div>"#,
        icons::ticket(18),
        icons::info(16)
    );
    layout(ctx, &body)
}

pub fn ranking_page(
    ctx: &LayoutCtx<'_>,
    tab: &str,
    class_filter: Option<u8>,
    char_ranking: Result<&[RankingEntry], &str>,
    mg_type: Option<&str>,
    mg_days: Option<i32>,
    mg_ranking: Result<&MiniGameRanking, &str>,
) -> String {
    let mut body = format!(
        r#"<div class="page-head"><div><h1>{}<span>全服排行榜</span></h1><p>实时同步 OpenMU 数据（点击角色名可查看公开装备档案）</p></div></div>
<nav class="tabs" aria-label="排行榜分类">
  <a class="tab"{} href="/ranking?tab=level">角色综合榜</a>
  <a class="tab"{} href="/ranking?tab=minigame">小游戏积分榜</a>
</nav>"#,
        icons::trophy(22),
        if tab != "minigame" { r#" aria-current="page""# } else { "" },
        if tab == "minigame" { r#" aria-current="page""# } else { "" }
    );

    if tab == "minigame" {
        body.push_str(r#"<section class="card">"#);
        match mg_ranking {
            Ok(mg) => {
                body.push_str(r#"<div class="tabs">"#);
                for t in &mg.available_types {
                    let active = mg.mini_game_type.as_deref() == Some(t.as_str())
                        || (mg_type.is_none() && mg.mini_game_type.as_deref() == Some(t.as_str()));
                    let _ = write!(
                        body,
                        r#"<a class="tab{}" href="/ranking?tab=minigame&type={}&days={}">{}</a>"#,
                        if active { " active" } else { "" },
                        urlencoding::encode(t),
                        mg_days.unwrap_or(0),
                        esc(&mini_game_label(t))
                    );
                }
                body.push_str("</div>");
                let cur_type = mg.mini_game_type.as_deref().unwrap_or("");
                let _ = write!(
                    body,
                    r#"<div class="tabs">
  <a class="tab{}" href="/ranking?tab=minigame&type={}&days=0">全部时间</a>
  <a class="tab{}" href="/ranking?tab=minigame&type={}&days=7">近 7 天</a>
  <a class="tab{}" href="/ranking?tab=minigame&type={}&days=30">近 30 天</a>
</div>"#,
                    if mg_days.unwrap_or(0) == 0 { " active" } else { "" },
                    urlencoding::encode(cur_type),
                    if mg_days == Some(7) { " active" } else { "" },
                    urlencoding::encode(cur_type),
                    if mg_days == Some(30) { " active" } else { "" },
                    urlencoding::encode(cur_type),
                );
                if mg.entries.is_empty() {
                    body.push_str(r#"<div class="empty">暂无上榜记录。</div>"#);
                } else {
                    body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="mg-rank-cap" class="table-wrapper"><table><caption id="mg-rank-cap">小游戏总积分排行榜</caption><thead><tr><th>角色名</th><th>排名</th><th>职业</th><th>总积分</th><th>最高单场</th><th>参与场次</th></tr></thead><tbody>"#);
                    for e in &mg.entries {
                        let rc = rank_class(e.rank);
                        let enc = urlencoding::encode(&e.character_name);
                        let _ = write!(
                            body,
                            r#"<tr><th><a href="/characters/{enc}">{}</a></th><td data-label="排名" class="{rc}">#{}</td><td data-label="职业">{}</td><td data-label="总积分" class="mono">{}</td><td data-label="最高单场" class="mono">{}</td><td data-label="场次">{}</td></tr>"#,
                            esc(&e.character_name),
                            e.rank,
                            esc(&class_name_zh(&e.class_name)),
                            format_number(e.total_score),
                            format_number(e.best_score as i64),
                            e.game_count
                        );
                    }
                    body.push_str("</tbody></table></div>");
                }
            }
            Err(e) => {
                let _ = write!(body, r#"<div class="alert alert-err">{}<span>{}</span></div>"#, icons::alert_circle(16), esc(e));
            }
        }
        body.push_str("</section>");
    } else {
        body.push_str(r#"<section class="card"><div class="tabs">"#);
        let _ = write!(
            body,
            r#"<a class="tab{}" href="/ranking?tab=level">全职业</a>"#,
            if class_filter.is_none() { " active" } else { "" }
        );
        for (cid, label) in class_filter_options() {
            let _ = write!(
                body,
                r#"<a class="tab{}" href="/ranking?tab=level&class={cid}">{label}</a>"#,
                if class_filter == Some(*cid) { " active" } else { "" }
            );
        }
        body.push_str("</div>");
        match char_ranking {
            Ok(list) if !list.is_empty() => {
                body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="char-rank-cap" class="table-wrapper"><table><caption id="char-rank-cap">按转生、大师等级、等级排序的角色综合榜（Top 100）</caption><thead><tr><th>角色名</th><th>排名</th><th>职业</th><th>转生</th><th>大师等级</th><th>等级</th><th>所属战盟</th></tr></thead><tbody>"#);
                for r in list {
                    let rc = rank_class(r.rank);
                    let enc = urlencoding::encode(&r.name);
                    let guild = r.guild_name.as_deref().unwrap_or("-");
                    let _ = write!(
                        body,
                        r#"<tr><th><a href="/characters/{enc}">{}</a></th><td data-label="排名" class="{rc}">#{}</td><td data-label="职业">{}</td><td data-label="转生" class="mono">{}</td><td data-label="大师等级" class="mono">{}</td><td data-label="等级" class="mono">{}</td><td data-label="战盟">{}</td></tr>"#,
                        esc(&r.name),
                        r.rank,
                        esc(&class_name_zh(&r.class_name)),
                        r.resets,
                        r.master_level,
                        r.level,
                        esc(guild)
                    );
                }
                body.push_str("</tbody></table></div>");
            }
            Ok(_) => body.push_str(r#"<div class="empty">暂无符合条件的角色。</div>"#),
            Err(e) => {
                let _ = write!(body, r#"<div class="alert alert-err">{}<span>{}</span></div>"#, icons::alert_circle(16), esc(e));
            }
        }
        body.push_str("</section>");
    }

    layout(ctx, &body)
}

pub fn character_page(
    ctx: &LayoutCtx<'_>,
    query_name: &str,
    result: Result<Option<&WebsiteCharacter>, &str>,
    overrides: &HashMap<(String, String), String>,
) -> String {
    let mut body = String::new();
    match result {
        Ok(Some(ch)) => {
            let guild = ch.guild_name.as_deref().unwrap_or("无战盟");
            let _ = write!(
                body,
                r#"<div class="page-head">
  <div><h1>{}<span>{}</span></h1><p>{} · 战盟：{}</p></div>
  <a class="btn" href="/ranking">返回排行榜</a>
</div>
<div class="grid grid-4" style="margin-bottom:18px">
  <div class="stat-card"><div class="label">职业</div><div class="value" style="font-size:1.25rem">{}</div></div>
  <div class="stat-card"><div class="label">当前等级</div><div class="value gold">{}</div></div>
  <div class="stat-card"><div class="label">大师等级</div><div class="value green">{}</div></div>
  <div class="stat-card"><div class="label">转生次数</div><div class="value amber">{}</div></div>
</div>
<section class="card"><h2>{}<span>当前穿戴装备</span></h2>"#,
                icons::shield(22),
                esc(&ch.name),
                esc(&class_name_zh(&ch.class_name)),
                esc(guild),
                esc(&class_name_zh(&ch.class_name)),
                ch.level,
                ch.master_level,
                ch.resets,
                icons::sword(18)
            );
            if ch.equipped_items.is_empty() {
                body.push_str(r#"<div class="empty">该角色当前未穿戴装备。</div>"#);
            } else {
                let mut items = ch.equipped_items.clone();
                items.sort_by_key(|i| i.slot);
                body.push_str(r#"<div class="grid grid-3">"#);
                for it in &items {
                    let cls = if it.is_ancient {
                        "item-card anc"
                    } else if it.is_excellent {
                        "item-card exc"
                    } else {
                        "item-card"
                    };
                    let lv = if it.level > 0 { format!(" +{}", it.level) } else { String::new() };
                    let mut tags = String::new();
                    if it.is_ancient { tags.push_str(r#"<span class="badge badge-blue">套装</span> "#); }
                    if it.is_excellent { tags.push_str(r#"<span class="badge badge-green">卓越</span> "#); }
                    if it.has_skill { tags.push_str(r#"<span class="badge badge-purple">带技能</span> "#); }
                    if it.sockets > 0 {
                        let _ = write!(tags, r#"<span class="badge badge-amber">{}孔镶嵌</span> "#, it.sockets);
                    }
                    let mut opts_html = String::new();
                    if let Some(ref set_name) = it.ancient_set_name {
                        let _ = write!(opts_html, "<li>套装：{}</li>", esc(&ancient_set_zh(set_name, overrides)));
                    }
                    for opt in &it.options {
                        let attr_zh = opt
                            .attribute
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .map(attribute_name_zh)
                            .unwrap_or_default();
                        let val = match opt.value {
                            Some(v) if v != 0.0 => {
                                if opt.aggregate.as_deref() == Some("Multiplicate") {
                                    format!(" +{}%", ((v - 1.0) * 100.0).round() as i64)
                                } else if v.abs() < 1.0 && v > 0.0 {
                                    format!(" +{}%", (v * 100.0).round() as i64)
                                } else {
                                    format!(" +{:.0}", v)
                                }
                            }
                            _ => String::new(),
                        };
                        let _ = write!(
                            opts_html,
                            "<li>{}{}{}</li>",
                            esc(&option_type_zh_with(&opt.kind, overrides)),
                            if attr_zh.is_empty() { String::new() } else { format!(" · {}", esc(&attr_zh)) },
                            esc(&val)
                        );
                    }
                    let item_zh = item_name_zh(
                        Some(it.group as i16),
                        Some(it.number as i16),
                        &it.name,
                        overrides,
                    );
                    let _ = write!(
                        body,
                        r#"<div class="{cls}"><div class="item-slot">{}</div><div class="item-name">{}{lv}</div><div>{tags}</div>{}</div>"#,
                        esc(slot_label(it.slot)),
                        esc(&item_zh),
                        if opts_html.is_empty() { String::new() } else { format!(r#"<ul class="item-opts">{opts_html}</ul>"#) }
                    );
                }
                body.push_str("</div>");
            }
            body.push_str("</section>");
        }
        Ok(None) => {
            let _ = write!(
                body,
                r#"<div class="card"><h2>未找到角色</h2><div class="empty">没有找到名为 <strong>{}</strong> 的角色。</div><div style="text-align:center"><a class="btn" href="/ranking">返回排行榜</a></div></div>"#,
                esc(query_name)
            );
        }
        Err(e) => {
            let _ = write!(body, r#"<div class="card"><h2>加载失败</h2><div class="alert alert-err">{}<span>{}</span></div></div>"#, icons::alert_circle(16), esc(e));
        }
    }
    layout(ctx, &body)
}

pub fn events_page(
    ctx: &LayoutCtx<'_>,
    events: Result<&[ServerEvents], &str>,
    overrides: &HashMap<(String, String), String>,
) -> String {
    let mut body = format!(
        r#"<div class="page-head"><div><h1>{}<span>活动预告</span></h1><p>以下时间已自动换算为北京时间（UTC+8），倒计时每秒自动刷新</p></div></div>"#,
        icons::calendar(22)
    );
    match events {
        Ok(servers) if !servers.is_empty() => {
            for (idx, sv) in servers.iter().enumerate() {
                let sname_zh = server_name_zh(&sv.server_name);
                let _ = write!(body, r#"<section class="card"><h2>{}<span>{}</span></h2>"#, icons::server(18), esc(&sname_zh));
                if sv.events.is_empty() {
                    body.push_str(r#"<div class="empty">该线路暂无定时活动。</div>"#);
                } else {
                    let _ = write!(
                        body,
                        r#"<div tabindex="0" role="region" aria-labelledby="ev-cap-{idx}" class="table-wrapper"><table><caption id="ev-cap-{idx}">{} 定时活动排期</caption><thead><tr><th>活动名称</th><th>下次开启时间（北京时间）</th><th>倒计时</th></tr></thead><tbody>"#,
                        esc(&sname_zh)
                    );
                    for ev in &sv.events {
                        let _ = write!(
                            body,
                            r#"<tr><th>{}</th><td data-label="开启时间" class="mono">{}</td><td data-label="倒计时"><span class="badge badge-amber" data-countdown-utc="{}">{}</span></td></tr>"#,
                            esc(&event_name_zh_with(&ev.name, overrides)),
                            esc(&format_utc_to_beijing(&ev.next_start_utc)),
                            esc(&ev.next_start_utc),
                            esc(&format_countdown(&ev.next_start_utc))
                        );
                    }
                    body.push_str("</tbody></table></div>");
                }
                body.push_str("</section>");
            }
        }
        Ok(_) => body.push_str(r#"<div class="card"><div class="empty">当前没有已启动的游戏服务器。</div></div>"#),
        Err(e) => {
            let _ = write!(body, r#"<div class="alert alert-err">{}<span>{}</span></div>"#, icons::alert_circle(16), esc(e));
        }
    }
    layout(ctx, &body)
}

// === Admin Login ===
pub fn admin_login_page(ctx: &LayoutCtx<'_>, err: Option<&str>) -> String {
    let alert = render_alert(None, err);
    let body = format!(
        r#"<div class="card gold form-narrow">
  <h2>{}<span>门户管理后台登录</span></h2>
  <p class="muted">请输入部署环境变量 <code>ADMIN_PASSWORD</code> 中的管理员密码。</p>
  {alert}
  <form method="post" action="/admin/login">
    <div class="field">
      <label for="admin_pwd">管理员密码</label>
      <input type="password" id="admin_pwd" name="password" required autocomplete="current-password" autofocus>
    </div>
    <button type="submit" class="btn btn-primary btn-block">登录后台</button>
  </form>
</div>"#,
        icons::shield(18)
    );
    layout(ctx, &body)
}

// === Admin 1: Overview Dashboard ===
#[allow(clippy::too_many_arguments)]
pub fn admin_overview_page(
    ctx: &AdminCtx<'_>,
    stats: &AdminStats,
    trend: &[DailyPoint],
    server_status: Result<&ServerStatus, &str>,
    recent_logs: &[RedeemLogRow],
    recent_audit: &[AuditLogRow],
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);

    let online_str = match server_status {
        Ok(s) => format_number(s.players),
        Err(_) => "--".to_string(),
    };

    let _ = write!(
        body,
        r#"<div class="grid grid-5" style="margin-bottom:18px">
  <div class="stat-card"><div class="label">当前在线玩家{}</div><div class="value green">{online_str}</div><div class="sub">实时同步 OpenMU</div></div>
  <div class="stat-card"><div class="label">可用 / 总兑换码{}</div><div class="value">{} <span style="font-size:0.95rem;color:var(--muted)">/ {}</span></div><div class="sub">今日成功兑换 {} 笔</div></div>
  <div class="stat-card"><div class="label">累计核销成功{}</div><div class="value gold">{}</div><div class="sub">已启用公告 {} 条</div></div>
  <div class="stat-card"><div class="label">待核对异常{}</div><div class="value {}">{}</div><div class="sub">可在日志页幂等重试</div></div>
  <div class="stat-card"><div class="label">累计发放小霸王币{}</div><div class="value" style="font-size:1.25rem">{}</div><div class="sub">含组合礼包内币额{}</div></div>
</div>"#,
        icons::users(14),
        icons::ticket(14),
        stats.active_codes,
        stats.total_codes,
        stats.today_redemptions,
        icons::check_circle(14),
        stats.total_redemptions,
        stats.announcements_count,
        icons::alert_circle(14),
        if stats.uncertain_logs > 0 { "amber" } else { "" },
        stats.uncertain_logs,
        icons::coins(14),
        format_number(stats.granted_gp),
        if stats.granted_wc_c > 0 || stats.granted_wc_p > 0 {
            format!(" · 旧W币 C:{}/P:{}", format_number(stats.granted_wc_c), format_number(stats.granted_wc_p))
        } else {
            String::new()
        }
    );

    let chart_svg = render_trend_svg(trend);
    let _ = write!(
        body,
        r#"<div class="grid grid-2">
  <section class="card">
    <div class="card-head"><h2>{}<span>近 7 天核销趋势</span></h2><span class="badge badge-gray">北京时间</span></div>
    <div class="chart-box">{chart_svg}</div>
  </section>
  <section class="card">
    <div class="card-head"><h2>{}<span>游戏服务器状态</span></h2><a href="/admin/players" class="btn btn-sm">实时运维</a></div>"#,
        icons::dashboard(16),
        icons::server(16)
    );
    match server_status {
        Ok(st) if !st.servers.is_empty() => {
            body.push_str(r#"<div class="grid" style="gap:10px">"#);
            for gs in &st.servers {
                let pct = if gs.maximum_players > 0 { ((gs.players * 100) / gs.maximum_players).clamp(0, 100) } else { 0 };
                let b = if gs.is_online { r#"<span class="badge badge-green">运行中</span>"# } else { r#"<span class="badge badge-red">停止</span>"# };
                let _ = write!(
                    body,
                    r#"<div style="background:var(--bg-elev);border:1px solid var(--border);border-radius:8px;padding:10px 12px">
  <div style="display:flex;justify-content:space-between;align-items:center"><strong>{}</strong>{b}</div>
  <div class="sub">负载：<span class="mono">{} / {} ({pct}%)</span></div>
  <div class="bar"><span style="width:{pct}%"></span></div>
</div>"#,
                    esc(&gs.name),
                    gs.players,
                    gs.maximum_players
                );
            }
            body.push_str("</div>");
        }
        Ok(_) => body.push_str(r#"<div class="empty">暂无游戏线路。</div>"#),
        Err(e) => { let _ = write!(body, r#"<div class="alert alert-err">{}<span>{}</span></div>"#, icons::alert_circle(16), esc(e)); }
    }
    body.push_str("</section></div>");

    body.push_str(&format!(
        r#"<div class="grid grid-2">
  <section class="card"><div class="card-head"><h2>{}<span>最近核销动态</span></h2><a href="/admin/logs" class="btn btn-sm">全部日志</a></div>"#,
        icons::scroll(16)
    ));
    if recent_logs.is_empty() {
        body.push_str(r#"<div class="empty">暂无核销记录。</div>"#);
    } else {
        body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="ov-logs-cap" class="table-wrapper"><table><caption id="ov-logs-cap">最近 8 条兑换与发放记录</caption><thead><tr><th>账号</th><th>币种 / 数量</th><th>状态</th><th>时间</th></tr></thead><tbody>"#);
        for l in recent_logs.iter().take(8) {
            let reward_txt = if !l.reward_summary.trim().is_empty() {
                l.reward_summary.clone()
            } else {
                let sign = if l.amount >= 0 { "+" } else { "" };
                format!("{} {sign}{}", coin_type_short(&l.coin_type), format_number(l.amount))
            };
            let _ = write!(
                body,
                r#"<tr><th>{}</th><td data-label="资产">{}</td><td data-label="状态">{}</td><td data-label="时间" class="mono">{}</td></tr>"#,
                esc(&l.login_name),
                esc(&reward_txt),
                status_badge_html(&l.status),
                esc(&format_utc_to_beijing(&l.created_at))
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str("</section>");

    body.push_str(&format!(
        r#"<section class="card"><div class="card-head"><h2>{}<span>最近管理操作</span></h2><a href="/admin/audit" class="btn btn-sm">全部审计</a></div>"#,
        icons::history(16)
    ));
    if recent_audit.is_empty() {
        body.push_str(r#"<div class="empty">暂无操作日志。</div>"#);
    } else {
        body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="ov-audit-cap" class="table-wrapper"><table><caption id="ov-audit-cap">最近 8 条管理员操作审计</caption><thead><tr><th>操作</th><th>对象</th><th>时间</th></tr></thead><tbody>"#);
        for a in recent_audit.iter().take(8) {
            let _ = write!(
                body,
                r#"<tr><th>{}</th><td data-label="对象">{}</td><td data-label="时间" class="mono">{}</td></tr>"#,
                esc(&a.action),
                esc(&a.target),
                esc(&format_utc_to_beijing(&a.created_at))
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str("</section></div>");

    admin_layout(ctx, &body)
}

fn render_trend_svg(points: &[DailyPoint]) -> String {
    if points.is_empty() {
        return r#"<div class="empty">暂无趋势数据</div>"#.to_string();
    }
    let max_val = points.iter().map(|p| p.count).max().unwrap_or(0).max(1);
    let w = 520.0_f64;
    let h = 190.0_f64;
    let pad_top = 24.0_f64;
    let pad_bot = 30.0_f64;
    let plot_h = h - pad_top - pad_bot;
    let step = w / (points.len() as f64);
    let bar_w = (step * 0.52).min(42.0);

    let mut svg = format!(
        r##"<svg class="chart-svg" viewBox="0 0 {w} {h}" role="img" aria-label="近7天兑换成功趋势柱状图">"##
    );
    // grid lines
    for i in 0..=2 {
        let y = pad_top + plot_h * (i as f64) / 2.0;
        svg.push_str(&format!(
            r##"<line x1="8" y1="{y:.1}" x2="512" y2="{y:.1}" stroke="#2e3b55" stroke-dasharray="4 4"/>"##
        ));
    }
    for (idx, p) in points.iter().enumerate() {
        let cx = step * (idx as f64) + step / 2.0;
        let x = cx - bar_w / 2.0;
        let bh = (p.count as f64 / max_val as f64) * plot_h;
        let bh_draw = if p.count > 0 { bh.max(4.0) } else { 2.0 };
        let y = pad_top + plot_h - bh_draw;
        let fill = if p.count > 0 { "#22c55e" } else { "#334155" };
        let _ = write!(
            svg,
            r##"<rect x="{x:.1}" y="{y:.1}" width="{bar_w:.1}" height="{bh_draw:.1}" rx="4" fill="{fill}"/><text x="{cx:.1}" y="{:.1}" text-anchor="middle" fill="#e2e8f0" font-size="11" font-weight="600">{}</text><text x="{cx:.1}" y="{:.1}" text-anchor="middle" fill="#94a3b8" font-size="11">{}</text>"##,
            y - 6.0,
            p.count,
            h - 10.0,
            esc(&p.label)
        );
    }
    svg.push_str("</svg>");
    svg
}

// === Admin 2: Redeem Codes Management ===
#[allow(clippy::too_many_arguments)]
pub fn admin_codes_page(
    ctx: &AdminCtx<'_>,
    codes: &[RedeemCodeRow],
    notes: &[String],
    batches: &[BatchSummaryRow],
    templates: &[RewardTemplateRow],
    prefill_payload: &str,
    catalog: &OpenMuCatalog,
    overrides: &HashMap<(String, String), String>,
    filter: &CodeFilter<'_>,
    generated: Option<&[String]>,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);

    if let Some(list) = generated {
        if !list.is_empty() {
            let joined = list.join("\n");
            let _ = write!(
                body,
                r#"<section class="card gold">
  <div class="card-head">
    <h2>{}<span>本次新生成 {} 个兑换码</span></h2>
    <div class="inline-form">
      <button type="button" class="btn btn-sm btn-primary" onclick="copyText('new-codes-box', this)">{}<span>一键复制全部</span></button>
      <button type="button" class="btn btn-sm" onclick="downloadText('new-codes-box', 'mu-redeem-codes.txt')">{}<span>下载 TXT</span></button>
    </div>
  </div>
  <textarea id="new-codes-box" class="code-box" readonly>{}</textarea>
</section>"#,
                icons::check_circle(16),
                list.len(),
                icons::copy(14),
                icons::download(14),
                esc(&joined)
            );
        }
    }

    // 多物品 / 装备 / 宝石 / 货币组合礼包制码器
    let builder_html = views_admin_ext::render_bundle_builder_widget(
        "codes-bundle-builder",
        "codes_reward_payload",
        prefill_payload,
        templates,
    );
    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head">
    <h2>{}<span>生成多物品 / 装备 / 组合礼包兑换码（简体中文）</span></h2>
    <div class="inline-form">
      <a class="btn btn-sm" href="/admin/templates">{}<span>管理模板库</span></a>
      <a class="btn btn-sm" href="/admin/catalog">{}<span>同步 OpenMU 道具目录</span></a>
    </div>
  </div>
  <form method="post" action="/admin/codes/generate-bundle">
    <input type="hidden" name="csrf" value="{}">
    {builder_html}
    <div class="form-row" style="margin-top:12px">
      <div class="field"><label for="b_qty">生成个数</label><input type="number" id="b_qty" name="quantity" min="1" max="500" value="10" required></div>
      <div class="field"><label for="b_max">每码可用次数</label><input type="number" id="b_max" name="max_uses" min="1" max="100000" value="1" required></div>
      <div class="field"><label for="b_prefix">前缀（可选）</label><input type="text" id="b_prefix" name="prefix" maxlength="10" value="MU" placeholder="VIP / GIFT"></div>
      <div class="field"><label for="b_exp">有效天数（0=永久）</label><input type="number" id="b_exp" name="expires_days" min="0" max="3650" value="30"></div>
    </div>
    <div class="form-row" style="align-items:end">
      <div class="field" style="margin-bottom:0"><label for="b_note">批次备注</label><input type="text" id="b_note" name="note" maxlength="100" placeholder="例如：开服新手礼包 / 节日道具补偿"></div>
      <div class="field" style="margin-bottom:0"><label for="b_save_tpl">同时存为模板（可选）</label><input type="text" id="b_save_tpl" name="save_template_name" maxlength="60" placeholder="留空不保存"></div>
      <div class="field" style="margin-bottom:8px"><label class="checkbox-line"><input type="checkbox" name="per_account_once" value="1" checked> 每账号限兑 1 次</label></div>
      <div class="field" style="margin-bottom:0"><button type="submit" class="btn btn-primary btn-block">{}<span>生成礼包兑换码</span></button></div>
    </div>
  </form>
</section>"#,
        icons::package(16),
        icons::layers(14),
        icons::refresh(14),
        esc(ctx.csrf),
        icons::plus(15)
    );

    let _ = write!(
        body,
        r#"<details class="card" style="padding:14px 18px">
  <summary style="cursor:pointer;font-weight:700">{} 快速生成纯「小霸王币」兑换码（经典模式）</summary>
  <form method="post" action="/admin/codes/generate" style="margin-top:12px">
    <input type="hidden" name="csrf" value="{}">
    <div class="form-row">
      <div class="field">
        <label for="coin_type">统一货币</label>
        <select id="coin_type" name="coin_type">
          <option value="GoblinPoints" selected>小霸王币（原哥布林币）</option>
        </select>
      </div>
      <div class="field">
        <label for="amount">单次奖励数量</label>
        <input type="number" id="amount" name="amount" min="1" max="10000000" value="1000" required>
      </div>
      <div class="field">
        <label for="quantity">生成个数</label>
        <input type="number" id="quantity" name="quantity" min="1" max="500" value="10" required>
      </div>
      <div class="field">
        <label for="max_uses">每码可用次数</label>
        <input type="number" id="max_uses" name="max_uses" min="1" max="100000" value="1" required>
      </div>
      <div class="field">
        <label for="prefix">前缀（可选）</label>
        <input type="text" id="prefix" name="prefix" maxlength="10" value="MU" placeholder="VIP / NEW">
      </div>
      <div class="field">
        <label for="expires_days">有效天数（0=永久）</label>
        <input type="number" id="expires_days" name="expires_days" min="0" max="3650" value="30">
      </div>
    </div>
    <div class="form-row" style="align-items:end">
      <div class="field" style="grid-column:span 2;margin-bottom:0">
        <label for="note">批次备注</label>
        <input type="text" id="note" name="note" maxlength="100" placeholder="例如：开服新手礼包 / QQ群活动奖励">
      </div>
      <div class="field" style="margin-bottom:8px">
        <label class="checkbox-line"><input type="checkbox" name="per_account_once" value="1" checked> 每账号限兑 1 次</label>
      </div>
      <div class="field" style="margin-bottom:0">
        <button type="submit" class="btn btn-primary btn-block">{}<span>立即生成</span></button>
      </div>
    </div>
  </form>
</details>"#,
        icons::coins(15),
        esc(ctx.csrf),
        icons::plus(15)
    );

    // B5 批次汇总看板
    body.push_str(&views_admin_ext::render_batch_summary_section(
        batches, catalog, overrides,
    ));

    let qs = format!(
        "q={}&status={}&coin={}&note={}",
        urlencoding::encode(filter.search),
        urlencoding::encode(filter.status),
        urlencoding::encode(filter.coin_type),
        urlencoding::encode(filter.note),
    );
    let mut note_opts = format!(r#"<option value=""{}>全部批次</option>"#, if filter.note.is_empty() { " selected" } else { "" });
    for n in notes {
        let sel = if filter.note == n.as_str() { " selected" } else { "" };
        let _ = write!(note_opts, r#"<option value="{}"{sel}>{}</option>"#, esc(n), esc(n));
    }

    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head">
    <h2>{}<span>兑换码列表（最多展示 300 条）</span></h2>
    <div class="inline-form">
      <a class="btn btn-sm" href="/admin/codes/export?{qs}">{}<span>导出 CSV</span></a>
      <a class="btn btn-sm" href="/admin/codes/export-txt?{qs}">{}<span>导出 TXT</span></a>
    </div>
  </div>
  <form method="get" action="/admin/codes" class="inline-form" style="margin-bottom:12px">
    <input type="text" name="q" value="{}" placeholder="搜索兑换码或备注">
    <select name="status">
      <option value=""{}>全部状态</option>
      <option value="active"{}>可用中</option>
      <option value="used"{}>已领完</option>
      <option value="disabled"{}>已停用</option>
      <option value="expired"{}>已过期</option>
    </select>
    <select name="coin">
      <option value=""{}>全部类型</option>
      <option value="GoblinPoints"{}>小霸王币</option>
      <option value="Bundle"{}>组合礼包</option>
      <option value="Item"{}>道具装备</option>
      <option value="Zen"{}>金币 Zen</option>
      <option value="WCoinC"{}>WCoinC（历史）</option>
      <option value="WCoinP"{}>WCoinP（历史）</option>
    </select>
    <select name="note">{note_opts}</select>
    <button type="submit" class="btn btn-sm btn-primary">{}<span>筛选</span></button>
    <a href="/admin/codes" class="btn btn-sm">重置</a>
  </form>
  <div class="bulk-bar">
    <span>已勾选 <strong id="bulk-selected-count" class="mono">0</strong> 项</span>
    <div class="inline-form">
      <form method="post" action="/admin/codes/batch" style="margin:0" onsubmit="return prepareBulkIds(this,'enable')">
        <input type="hidden" name="csrf" value="{}"><input type="hidden" name="ids" value=""><input type="hidden" name="action" value="enable">
        <button type="submit" class="btn btn-sm">批量启用</button>
      </form>
      <form method="post" action="/admin/codes/batch" style="margin:0" onsubmit="return prepareBulkIds(this,'disable')">
        <input type="hidden" name="csrf" value="{}"><input type="hidden" name="ids" value=""><input type="hidden" name="action" value="disable">
        <button type="submit" class="btn btn-sm">批量停用</button>
      </form>
      <form method="post" action="/admin/codes/batch" style="margin:0" onsubmit="return prepareBulkIds(this,'delete')" data-confirm-title="批量删除未使用的兑换码" data-confirm="将永久删除所选兑换码中「未使用过」的记录，已被领取过的会自动保留。确认继续？" data-confirm-label="确认删除">
        <input type="hidden" name="csrf" value="{}"><input type="hidden" name="ids" value=""><input type="hidden" name="action" value="delete">
        <button type="submit" class="btn btn-sm btn-danger">{}<span>批量删除未使用</span></button>
      </form>
    </div>
  </div>"#,
        icons::ticket(16),
        icons::download(14),
        icons::download(14),
        esc(filter.search),
        if filter.status.is_empty() { " selected" } else { "" },
        if filter.status == "active" { " selected" } else { "" },
        if filter.status == "used" { " selected" } else { "" },
        if filter.status == "disabled" { " selected" } else { "" },
        if filter.status == "expired" { " selected" } else { "" },
        if filter.coin_type.is_empty() { " selected" } else { "" },
        if filter.coin_type == "GoblinPoints" { " selected" } else { "" },
        if filter.coin_type == "Bundle" { " selected" } else { "" },
        if filter.coin_type == "Item" { " selected" } else { "" },
        if filter.coin_type == "Zen" { " selected" } else { "" },
        if filter.coin_type == "WCoinC" { " selected" } else { "" },
        if filter.coin_type == "WCoinP" { " selected" } else { "" },
        icons::search(14),
        esc(ctx.csrf),
        esc(ctx.csrf),
        esc(ctx.csrf),
        icons::trash(14)
    );

    if codes.is_empty() {
        body.push_str(r#"<div class="empty">没有符合筛选条件的兑换码。</div>"#);
    } else {
        let now = chrono::Utc::now();
        body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="codes-cap" class="table-wrapper"><table><caption id="codes-cap">兑换码明细列表</caption><thead><tr><th><input type="checkbox" aria-label="全选本页兑换码" onchange="toggleSelectAllCodes(this)"> 兑换码</th><th>奖励内容（简体中文）</th><th>已用/上限</th><th>状态</th><th>过期时间</th><th>备注</th><th>操作</th></tr></thead><tbody>"#);
        for c in codes {
            let expired = c
                .expires_at
                .as_deref()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .is_some_and(|dt| dt.with_timezone(&chrono::Utc) <= now);
            let badge = if c.enabled == 0 {
                r#"<span class="badge badge-red">已停用</span>"#
            } else if expired {
                r#"<span class="badge badge-gray">已过期</span>"#
            } else if c.used_count >= c.max_uses {
                r#"<span class="badge badge-amber">已领完</span>"#
            } else {
                r#"<span class="badge badge-green">可用</span>"#
            };
            let reward_desc = parse_code_rewards(c)
                .map(|e| summarize_rewards_zh(&e, catalog, overrides))
                .unwrap_or_else(|_| format!("{} {}", format_number(c.amount), coin_type_short(&c.coin_type)));
            let exp_text = c.expires_at.as_deref().map(format_utc_to_beijing).unwrap_or_else(|| "永不过期".to_string());
            let toggle = if c.enabled == 1 {
                format!(
                    r#"<form method="post" action="/admin/codes/{}/disable" style="margin:0"><input type="hidden" name="csrf" value="{}"><button class="btn btn-sm" type="submit">停用</button></form>"#,
                    c.id, esc(ctx.csrf)
                )
            } else {
                format!(
                    r#"<form method="post" action="/admin/codes/{}/enable" style="margin:0"><input type="hidden" name="csrf" value="{}"><button class="btn btn-sm" type="submit">启用</button></form>"#,
                    c.id, esc(ctx.csrf)
                )
            };
            let del = if c.used_count == 0 {
                format!(
                    r#"<form method="post" action="/admin/codes/{}/delete" style="margin:0" data-confirm-title="删除兑换码" data-confirm="确认永久删除兑换码 {}？" data-confirm-label="删除"><input type="hidden" name="csrf" value="{}"><button class="btn btn-sm btn-danger" type="submit">删除</button></form>"#,
                    c.id, esc(&c.code), esc(ctx.csrf)
                )
            } else {
                String::new()
            };
            let _ = write!(
                body,
                r#"<tr>
  <th class="mono"><label class="checkbox-line" style="font-weight:700"><input type="checkbox" class="code-row-check" value="{}" onchange="updateBulkCount()"><span>{}</span></label></th>
  <td data-label="奖励内容">{}</td>
  <td data-label="使用" class="mono">{} / {}</td>
  <td data-label="状态">{badge}</td>
  <td data-label="过期" class="mono">{}</td>
  <td data-label="备注">{}</td>
  <td data-label="操作"><div class="actions-cell"><button type="button" class="btn btn-sm" onclick="copyLiteral('{}')">复制</button>{toggle}{del}</div></td>
</tr>"#,
                c.id,
                esc(&c.code),
                esc(&reward_desc),
                c.used_count,
                c.max_uses,
                esc(&exp_text),
                esc(&c.note),
                esc(&c.code)
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str("</section>");
    admin_layout(ctx, &body)
}

// === Admin 3: Redemption & Grant Logs ===
pub fn admin_logs_page(
    ctx: &AdminCtx<'_>,
    logs: &[RedeemLogRow],
    search: &str,
    status_filter: &str,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);
    let qs = format!("q={}&status={}", urlencoding::encode(search), urlencoding::encode(status_filter));
    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head">
    <h2>{}<span>核销与发放日志（最近 300 条）</span></h2>
    <a class="btn btn-sm" href="/admin/logs/export?{qs}">{}<span>导出 CSV</span></a>
  </div>
  <form method="get" action="/admin/logs" class="inline-form" style="margin-bottom:12px">
    <input type="text" name="q" value="{}" placeholder="搜索账号 / 兑换码 / 流水号">
    <select name="status">
      <option value=""{}>全部状态</option>
      <option value="succeeded"{}>发放成功</option>
      <option value="uncertain"{}>待核对（超时）</option>
      <option value="pending"{}>处理中</option>
      <option value="failed"{}>已失败回滚</option>
    </select>
    <button type="submit" class="btn btn-sm btn-primary">{}<span>查询</span></button>
    <a href="/admin/logs" class="btn btn-sm">重置</a>
  </form>"#,
        icons::scroll(16),
        icons::download(14),
        esc(search),
        if status_filter.is_empty() { " selected" } else { "" },
        if status_filter == "succeeded" { " selected" } else { "" },
        if status_filter == "uncertain" { " selected" } else { "" },
        if status_filter == "pending" { " selected" } else { "" },
        if status_filter == "failed" { " selected" } else { "" },
        icons::search(14)
    );

    if logs.is_empty() {
        body.push_str(r#"<div class="empty">暂无符合条件的日志记录。</div>"#);
    } else {
        body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="logs-cap" class="table-wrapper"><table><caption id="logs-cap">兑换码核销与管理员资产发放全量流水</caption><thead><tr><th>账号</th><th>兑换码</th><th>奖励明细</th><th>发放目标</th><th>状态</th><th>时间（北京时间）</th><th>流水号 / 说明</th><th>操作</th></tr></thead><tbody>"#);
        for l in logs {
            let sign = if l.amount >= 0 { "+" } else { "" };
            let reward_txt = if !l.reward_summary.trim().is_empty() {
                l.reward_summary.clone()
            } else {
                format!("{} {sign}{}", coin_type_short(&l.coin_type), format_number(l.amount))
            };
            let target_txt = if !l.delivery_target.trim().is_empty() {
                l.delivery_target.as_str()
            } else {
                "商城账号"
            };
            let retry = if l.status == "uncertain" || l.status == "pending" {
                format!(
                    r#"<form method="post" action="/admin/logs/{}/retry" style="margin:0"><input type="hidden" name="csrf" value="{}"><button class="btn btn-sm btn-primary" type="submit">{}<span>幂等重试</span></button></form>"#,
                    l.id, esc(ctx.csrf), icons::refresh(13)
                )
            } else {
                "-".to_string()
            };
            let err_note = l.error_message.as_deref().unwrap_or("");
            let _ = write!(
                body,
                r#"<tr>
  <th>{}</th>
  <td data-label="兑换码" class="mono">{}</td>
  <td data-label="奖励明细">{}</td>
  <td data-label="发放目标">{}</td>
  <td data-label="状态">{}</td>
  <td data-label="时间" class="mono">{}</td>
  <td data-label="流水" class="mono" style="max-width:260px;word-break:break-all">{}{}</td>
  <td data-label="操作">{retry}</td>
</tr>"#,
                esc(&l.login_name),
                esc(&l.code_text),
                esc(&reward_txt),
                esc(target_txt),
                status_badge_html(&l.status),
                esc(&format_utc_to_beijing(&l.created_at)),
                esc(&l.reference),
                if err_note.is_empty() { String::new() } else { format!(r#"<br><span style="color:#fca5a5">{}</span>"#, esc(err_note)) }
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str("</section>");
    admin_layout(ctx, &body)
}

// === Admin 4: Manual Grants & Balance Lookup ===
#[allow(clippy::too_many_arguments)]
pub fn admin_grants_page(
    ctx: &AdminCtx<'_>,
    prefill_login: &str,
    lookup_login: &str,
    lookup_result: Option<Result<Option<&CashShopSummary>, &str>>,
    templates: &[RewardTemplateRow],
    prefill_payload: &str,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);

    // B2: GM 直发游戏内道具 / 礼包 / 金币
    let gm_builder = views_admin_ext::render_bundle_builder_widget(
        "gm-bundle-builder",
        "gm_reward_payload",
        prefill_payload,
        templates,
    );
    let _ = write!(
        body,
        r#"<section class="card gold">
  <div class="card-head">
    <h2>{}<span>GM 直发游戏内道具 / 礼包 / 金币 (B2)</span></h2>
    <span class="badge {}">{}</span>
  </div>
  <p class="muted">直接向指定离线玩家账号的「公共仓库」或「指定角色背包」发放装备、宝石、Zen 或组合礼包（自动 2D 网格碰撞检测与审计记录）。</p>
  <form method="post" action="/admin/grant-bundle" id="gm-grant-bundle-form">
    <input type="hidden" name="csrf" value="{}">
    <input type="hidden" name="character_name" id="gm_char_name" value="">
    <div class="form-row" style="align-items:end">
      <div class="field"><label for="gm_login">目标游戏账号</label><input type="text" id="gm_login" name="login_name" value="{}" maxlength="10" required placeholder="精确登录账号"></div>
      <div class="field">
        <label for="gm_target_kind">发放目标</label>
        <select id="gm_target_kind" name="target_kind">
          <option value="vault">公共仓库（全角色共享）</option>
          <option value="character">指定角色背包</option>
        </select>
      </div>
      <div class="field">
        <label for="gm_char_id">目标角色（选背包时需加载）</label>
        <div class="inline-form">
          <select id="gm_char_id" name="character_id" style="flex:1"><option value="">先点击右侧加载角色</option></select>
          <button type="button" id="gm-load-chars-btn" class="btn btn-sm">加载角色</button>
        </div>
      </div>
      <div class="field"><label for="gm_reason">发放备注</label><input type="text" id="gm_reason" name="reason" maxlength="120" value="GM 活动/补偿直发"></div>
    </div>
    {gm_builder}
    <div style="margin-top:12px">
      <button type="submit" class="btn btn-primary">{}<span>立即直发该礼包</span></button>
    </div>
  </form>
</section>"#,
        icons::package(16),
        if ctx.has_pg { "badge-green" } else { "badge-amber" },
        if ctx.has_pg { "已就绪（PG 直连）" } else { "仅可发商城币（未连 PG）" },
        esc(ctx.csrf),
        esc(prefill_login),
        icons::send(14)
    );
    let _ = write!(
        body,
        r#"<div class="grid grid-2">
  <section class="card">
    <div class="card-head"><h2>{}<span>手动发放小霸王币</span></h2></div>
    <p class="muted">直接向指定游戏账号发放统一货币「小霸王币」，系统自动生成唯一流水号防重复。</p>
    <form method="post" action="/admin/grant">
      <input type="hidden" name="csrf" value="{}">
      <input type="hidden" name="mode" value="grant">
      <div class="field"><label for="grant_login">目标游戏账号</label><input type="text" id="grant_login" name="login_name" value="{}" maxlength="10" required placeholder="输入精确的登录账号"></div>
      <div class="form-row">
        <div class="field"><label for="grant_coin">币种</label><select id="grant_coin" name="coin_type"><option value="GoblinPoints" selected>小霸王币（统一货币）</option></select></div>
        <div class="field"><label for="grant_amount">发放数量</label><input type="number" id="grant_amount" name="amount" min="1" max="10000000" value="500" required></div>
      </div>
      <div class="field"><label for="grant_reason">发放原因</label><input type="text" id="grant_reason" name="reason" maxlength="120" value="管理员活动奖励"></div>
      <button type="submit" class="btn btn-primary btn-block">确认发放</button>
    </form>
  </section>
  <section class="card">
    <div class="card-head"><h2>{}<span>手动扣除小霸王币</span></h2></div>
    <p class="muted">用于误发回收或违规处罚，最低扣至 0（需弹窗二次确认）。</p>
    <form method="post" action="/admin/grant" data-confirm-title="确认扣除玩家资产" data-confirm="即将从目标账号扣除指定数量的小霸王币，操作将写入审计日志。确认执行？" data-confirm-label="确认扣除">
      <input type="hidden" name="csrf" value="{}">
      <input type="hidden" name="mode" value="deduct">
      <div class="field"><label for="ded_login">目标游戏账号</label><input type="text" id="ded_login" name="login_name" value="{}" maxlength="10" required placeholder="输入精确的登录账号"></div>
      <div class="form-row">
        <div class="field"><label for="ded_coin">币种</label><select id="ded_coin" name="coin_type"><option value="GoblinPoints" selected>小霸王币（统一货币）</option></select></div>
        <div class="field"><label for="ded_amount">扣除数量（填正数）</label><input type="number" id="ded_amount" name="amount" min="1" max="10000000" value="100" required></div>
      </div>
      <div class="field"><label for="ded_reason">扣除原因</label><input type="text" id="ded_reason" name="reason" maxlength="120" value="误发回收"></div>
      <button type="submit" class="btn btn-danger btn-block">确认扣除</button>
    </form>
  </section>
</div>"#,
        icons::coins(16),
        esc(ctx.csrf),
        esc(prefill_login),
        icons::alert_circle(16),
        esc(ctx.csrf),
        esc(prefill_login)
    );

    let _ = write!(
        body,
        r#"<section class="card"><div class="card-head"><h2>{}<span>玩家商城币余额查询</span></h2></div>"#,
        icons::search(16)
    );
    if !ctx.has_cashshop_key {
        body.push_str(&format!(
            r#"<div class="alert alert-info">{}<span>尚未配置可选环境变量 <code>OPENMU_CASHSHOP_KEY</code>（在 OpenMU 后台创建 <strong>Cash Shop</strong> 角色密钥后填入 Portainer 环境变量即可启用实时余额查询）。</span></div>"#,
            icons::info(16)
        ));
    } else {
        let _ = write!(
            body,
            r#"<form method="get" action="/admin/grants" class="inline-form" style="margin-bottom:14px">
  <input type="text" name="login" value="{}" maxlength="10" placeholder="输入游戏账号查询余额" required>
  <button type="submit" class="btn btn-primary btn-sm">{}<span>查询余额</span></button>
</form>"#,
            esc(lookup_login),
            icons::search(14)
        );
        match lookup_result {
            Some(Ok(Some(cs))) => {
                let _ = write!(
                    body,
                    r#"<div class="grid grid-3" style="margin-bottom:14px">
  <div class="stat-card" style="grid-column:span 2"><div class="label">小霸王币余额（统一货币）</div><div class="value gold">{}</div></div>
  <div class="stat-card"><div class="label">历史 W币 C / P（已停用）</div><div class="value muted" style="font-size:1.1rem">{} / {}</div></div>
</div>"#,
                    format_number(cs.goblin_points),
                    format_number(cs.w_coin_c),
                    format_number(cs.w_coin_p)
                );
                if !cs.grants.is_empty() {
                    body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="adm-cs-cap" class="table-wrapper"><table><caption id="adm-cs-cap">该账号最近商城币发放明细</caption><thead><tr><th>币种</th><th>金额</th><th>原因</th><th>操作者</th><th>时间</th><th>状态</th></tr></thead><tbody>"#);
                    for g in cs.grants.iter().take(20) {
                        let sign = if g.amount >= 0 { "+" } else { "" };
                        let st = if let Some(ref ap) = g.applied_at {
                            format!(r#"<span class="badge badge-green">已到账 {}</span>"#, esc(&format_utc_to_beijing(ap)))
                        } else {
                            r#"<span class="badge badge-amber">待领取</span>"#.to_string()
                        };
                        let _ = write!(
                            body,
                            r#"<tr><th>{}</th><td data-label="金额" class="mono">{sign}{}</td><td data-label="原因">{}</td><td data-label="操作者">{}</td><td data-label="时间" class="mono">{}</td><td data-label="状态">{st}</td></tr>"#,
                            esc(coin_type_short(&g.coin_type)),
                            format_number(g.amount as i64),
                            esc(g.reason.as_deref().unwrap_or("-")),
                            esc(g.granted_by.as_deref().unwrap_or("-")),
                            esc(&format_utc_to_beijing(&g.created_at))
                        );
                    }
                    body.push_str("</tbody></table></div>");
                }
            }
            Some(Ok(None)) => {
                body.push_str(r#"<div class="empty">未找到该游戏账号。</div>"#);
            }
            Some(Err(e)) => {
                let _ = write!(body, r#"<div class="alert alert-err">{}<span>{}</span></div>"#, icons::alert_circle(16), esc(e));
            }
            None => {}
        }
    }
    body.push_str("</section>");
    admin_layout(ctx, &body)
}

// === Admin 5: Players & Optional Live Operator Tools ===
#[allow(clippy::too_many_arguments)]
pub fn admin_players_page(
    ctx: &AdminCtx<'_>,
    char_query: &str,
    char_res: Option<Result<Option<&WebsiteCharacter>, &str>>,
    online_query: &str,
    online_res: Option<Result<bool, &str>>,
    ranking: Result<&[RankingEntry], &str>,
    server_status: Result<&ServerStatus, &str>,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);

    // 实时运维工具（Operator 密钥解锁）
    body.push_str(&format!(
        r#"<section class="card"><div class="card-head"><h2>{}<span>实时游戏运维工具</span></h2>{}</div>"#,
        icons::send(16),
        if ctx.has_operator_key {
            r#"<span class="badge badge-green">已连接 Operator 密钥</span>"#
        } else {
            r#"<span class="badge badge-gray">未启用</span>"#
        }
    ));
    if !ctx.has_operator_key {
        body.push_str(&format!(
            r#"<div class="alert alert-info" style="margin-bottom:0">{}<span>配置可选环境变量 <code>OPENMU_OPERATOR_KEY</code>（OpenMU 后台 <strong>Operator</strong> 角色密钥）后，可在这里直接推送全服金色公告、查询账号是否在线、封禁/解封离线账号及管理员重置密码。</span></div>"#,
            icons::info(16)
        ));
    } else {
        let mut server_opts = String::new();
        if let Ok(st) = server_status {
            for gs in &st.servers {
                let _ = write!(server_opts, r#"<option value="{}">{} ({})</option>"#, gs.id, esc(&gs.name), if gs.is_online { "在线" } else { "停止" });
            }
        }
        if server_opts.is_empty() {
            server_opts.push_str(r#"<option value="0">Server 0</option>"#);
        }
        let online_html = match online_res {
            Some(Ok(true)) => format!(r#"<span class="badge badge-green">{} 当前游戏中在线</span>"#, esc(online_query)),
            Some(Ok(false)) => format!(r#"<span class="badge badge-gray">{} 当前离线</span>"#, esc(online_query)),
            Some(Err(e)) => format!(r#"<span class="badge badge-red">{}</span>"#, esc(e)),
            None => String::new(),
        };
        let _ = write!(
            body,
            r#"<div class="grid grid-2">
  <form method="post" action="/admin/players/broadcast">
    <input type="hidden" name="csrf" value="{}">
    <div class="field"><label for="bc_srv">目标线路</label><select id="bc_srv" name="server_id">{server_opts}</select></div>
    <div class="field"><label for="bc_msg">全服金色公告内容</label><input type="text" id="bc_msg" name="message" maxlength="120" required placeholder="例如：10 分钟后重启维护，请提前下线"></div>
    <button type="submit" class="btn btn-primary btn-block">{}<span>推送全服公告</span></button>
  </form>
  <div style="display:grid;gap:14px">
    <form method="get" action="/admin/players" class="inline-form">
      <input type="text" name="online" value="{}" maxlength="10" placeholder="输入账号查在线状态" required>
      <button type="submit" class="btn btn-sm">查询在线</button>
      {online_html}
    </form>
    <form method="post" action="/admin/players/state" data-confirm-title="修改账号状态" data-confirm="确认更改该离线账号的状态（封禁/解封）？" data-confirm-label="确认修改">
      <input type="hidden" name="csrf" value="{}">
      <div class="form-row">
        <div class="field" style="margin-bottom:0"><label for="st_login">账号</label><input type="text" id="st_login" name="login_name" maxlength="10" required placeholder="离线账号"></div>
        <div class="field" style="margin-bottom:0"><label for="st_val">状态</label><select id="st_val" name="state"><option value="Normal">正常（解封）</option><option value="Banned">封禁</option><option value="TemporarilyBanned">临时封禁</option></select></div>
      </div>
      <div class="form-row" style="margin-top:8px;align-items:end">
        <div class="field" style="margin-bottom:0"><label for="st_reason">原因（必填）</label><input type="text" id="st_reason" name="reason" maxlength="200" required placeholder="封禁或解封说明"></div>
        <button type="submit" class="btn btn-danger">应用状态</button>
      </div>
    </form>
    <form method="post" action="/admin/players/reset-password" data-confirm-title="管理员重置密码" data-confirm="确认重置该离线账号的游戏密码？" data-confirm-label="确认重置">
      <input type="hidden" name="csrf" value="{}">
      <div class="form-row" style="align-items:end">
        <div class="field" style="margin-bottom:0"><label for="rp_login">账号</label><input type="text" id="rp_login" name="login_name" maxlength="10" required placeholder="离线账号"></div>
        <div class="field" style="margin-bottom:0"><label for="rp_pwd">新密码</label><input type="password" id="rp_pwd" name="new_password" minlength="3" maxlength="20" required></div>
        <button type="submit" class="btn">重置密码</button>
      </div>
    </form>
  </div>
</div>"#,
            esc(ctx.csrf),
            icons::send(14),
            esc(online_query),
            esc(ctx.csrf),
            esc(ctx.csrf)
        );
    }
    body.push_str("</section>");

    // 角色查询
    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head"><h2>{}<span>角色档案与装备查询</span></h2></div>
  <form method="get" action="/admin/players" class="inline-form" style="margin-bottom:12px">
    <input type="text" name="char" value="{}" placeholder="输入精确角色名">
    <button type="submit" class="btn btn-primary btn-sm">{}<span>查询</span></button>
  </form>"#,
        icons::search(16),
        esc(char_query),
        icons::search(14)
    );
    match char_res {
        Some(Ok(Some(ch))) => {
            let enc = urlencoding::encode(&ch.name);
            let _ = write!(
                body,
                r#"<div class="stat-card">
  <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px">
    <div><strong>{}</strong> · {} · Lv.{} / 大师 {} / {} 转 · 战盟：{} · 穿戴 {} 件</div>
    <a class="btn btn-sm" href="/characters/{enc}" target="_blank" rel="noopener">查看完整装备页</a>
  </div>
</div>"#,
                esc(&ch.name),
                esc(&class_name_zh(&ch.class_name)),
                ch.level,
                ch.master_level,
                ch.resets,
                esc(ch.guild_name.as_deref().unwrap_or("无")),
                ch.equipped_items.len()
            );
        }
        Some(Ok(None)) => body.push_str(r#"<div class="empty">未找到该角色。</div>"#),
        Some(Err(e)) => { let _ = write!(body, r#"<div class="alert alert-err">{}<span>{}</span></div>"#, icons::alert_circle(16), esc(e)); }
        None => {}
    }
    body.push_str("</section>");

    // 全服 Top 30 巡检
    body.push_str(&format!(r#"<section class="card"><div class="card-head"><h2>{}<span>全服角色 Top 30</span></h2></div>"#, icons::trophy(16)));
    match ranking {
        Ok(list) if !list.is_empty() => {
            body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="adm-top-cap" class="table-wrapper"><table><caption id="adm-top-cap">全服排名前 30 角色巡检</caption><thead><tr><th>角色名</th><th>排名</th><th>职业</th><th>转生</th><th>大师</th><th>等级</th><th>战盟</th><th>档案</th></tr></thead><tbody>"#);
            for r in list.iter().take(30) {
                let enc = urlencoding::encode(&r.name);
                let _ = write!(
                    body,
                    r#"<tr><th>{}</th><td data-label="排名">#{}</td><td data-label="职业">{}</td><td data-label="转生" class="mono">{}</td><td data-label="大师" class="mono">{}</td><td data-label="等级" class="mono">{}</td><td data-label="战盟">{}</td><td data-label="操作"><a class="btn btn-sm" href="/characters/{enc}" target="_blank" rel="noopener">查看</a></td></tr>"#,
                    esc(&r.name),
                    r.rank,
                    esc(&class_name_zh(&r.class_name)),
                    r.resets,
                    r.master_level,
                    r.level,
                    esc(r.guild_name.as_deref().unwrap_or("-"))
                );
            }
            body.push_str("</tbody></table></div>");
        }
        Ok(_) => body.push_str(r#"<div class="empty">暂无角色数据。</div>"#),
        Err(e) => { let _ = write!(body, r#"<div class="alert alert-err">{}<span>{}</span></div>"#, icons::alert_circle(16), esc(e)); }
    }
    body.push_str("</section>");
    admin_layout(ctx, &body)
}

// === Admin 6: Announcements & Dynamic Site Settings ===
pub fn admin_announcements_page(
    ctx: &AdminCtx<'_>,
    announcements: &[AnnouncementRow],
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);
    let s = ctx.settings;

    let _ = write!(
        body,
        r#"<div class="grid grid-2">
  <section class="card">
    <div class="card-head"><h2>{}<span>发布新公告</span></h2></div>
    <form method="post" action="/admin/announcements/create">
      <input type="hidden" name="csrf" value="{}">
      <div class="form-row">
        <div class="field" style="grid-column:span 2"><label for="ann_title">公告标题</label><input type="text" id="ann_title" name="title" maxlength="100" required placeholder="例如：周末双倍经验活动开启"></div>
        <div class="field"><label for="ann_cat">分类</label><select id="ann_cat" name="category"><option value="notice">公告</option><option value="event">活动</option><option value="update">更新</option><option value="maintenance">维护</option></select></div>
      </div>
      <div class="field"><label for="ann_content">公告正文</label><textarea id="ann_content" name="content" rows="4" maxlength="2000" required placeholder="输入展示在首页的公告内容…"></textarea></div>
      <div class="inline-form" style="margin-bottom:14px">
        <label class="checkbox-line"><input type="checkbox" name="pinned" value="1"> 置顶显示</label>
        <label class="checkbox-line"><input type="checkbox" name="enabled" value="1" checked> 立即发布</label>
      </div>
      <button type="submit" class="btn btn-primary btn-block">发布公告</button>
    </form>
  </section>

  <section class="card">
    <div class="card-head"><h2>{}<span>站点运行参数（即时生效，无需重启）</span></h2></div>
    <form method="post" action="/admin/settings">
      <input type="hidden" name="csrf" value="{}">
      <div class="form-row">
        <div class="field"><label for="st_title">站点标题</label><input type="text" id="st_title" name="site_title" value="{}" maxlength="60" required></div>
        <div class="field"><label for="st_ver">客户端版本说明</label><input type="text" id="st_ver" name="client_version" value="{}" maxlength="60"></div>
      </div>
      <div class="form-row">
        <div class="field"><label for="st_dom">对外游戏域名</label><input type="text" id="st_dom" name="game_domain" value="{}" maxlength="100" required></div>
        <div class="field"><label for="st_port">对外游戏端口</label><input type="number" id="st_port" name="game_port" value="{}" min="1" max="65535" required></div>
      </div>
      <div class="field"><label for="st_dl">客户端下载地址（可选）</label><input type="url" id="st_dl" name="client_download_url" value="{}" placeholder="https://..."></div>
      <div class="field"><label for="st_banner">首页顶部横幅提示（可选）</label><input type="text" id="st_banner" name="banner_notice" value="{}" maxlength="240" placeholder="留空则不显示顶部横幅"></div>
      <div class="field"><label for="st_closed">关闭注册时提示语</label><input type="text" id="st_closed" name="register_closed_message" value="{}" maxlength="200"></div>
      <div class="inline-form" style="margin-bottom:14px">
        <label class="checkbox-line"><input type="checkbox" name="allow_registration" value="1"{}> 开放玩家自助注册</label>
        <label class="checkbox-line"><input type="checkbox" name="allow_redeem" value="1"{}> 开放兑换码领取</label>
        <label class="checkbox-line"><input type="checkbox" name="show_home_highlights" value="1"{}> 首页展示动态亮点与三强榜</label>
      </div>
      <hr style="border:none;border-top:1px solid var(--border);margin:14px 0">
      <h3 style="margin:0 0 10px;font-size:0.96rem">玩家自助服务与监控规则 (B4)</h3>
      <div class="inline-form" style="margin-bottom:10px;flex-wrap:wrap">
        <label class="checkbox-line"><input type="checkbox" name="allow_stat_reset" value="1"{}> 开放自助洗点与预设切换</label>
        <label class="checkbox-line"><input type="checkbox" name="allow_batch_add_stats" value="1"{}> 开放自助批量加点</label>
        <label class="checkbox-line"><input type="checkbox" name="allow_self_unstuck" value="1"{}> 开放自助脱离卡死</label>
        <label class="checkbox-line"><input type="checkbox" name="allow_self_clear_pk" value="1"{}> 开放自助洗红</label>
      </div>
      <div class="form-row">
        <div class="field">
          <label for="st_rst_lim">每日洗点/切换预设上限（0=不限）</label>
          <input type="number" id="st_rst_lim" name="daily_stat_reset_limit" value="{}" min="0" max="999">
        </div>
        <div class="field">
          <label for="st_rst_ft">洗点/切换收费方式</label>
          <select id="st_rst_ft" name="stat_reset_fee_type">
            <option value="free"{}>免费（默认）</option>
            <option value="Zen"{}>金币 (Zen)</option>
            <option value="GoblinPoints"{}>小霸王币</option>
            <option value="WCoinC"{}>WCoin (C)（历史）</option>
            <option value="WCoinP"{}>WCoin (P)（历史）</option>
          </select>
        </div>
        <div class="field">
          <label for="st_rst_fa">洗点收费金额（免费填 0）</label>
          <input type="number" id="st_rst_fa" name="stat_reset_fee_amount" value="{}" min="0" max="2000000000">
        </div>
      </div>
      <div class="form-row">
        <div class="field">
          <label for="st_pk_ft">洗红收费方式</label>
          <select id="st_pk_ft" name="clear_pk_fee_type">
            <option value="free"{}>免费（默认）</option>
            <option value="Zen"{}>金币 (Zen)</option>
            <option value="GoblinPoints"{}>小霸王币</option>
            <option value="WCoinC"{}>WCoin (C)（历史）</option>
          </select>
        </div>
        <div class="field">
          <label for="st_pk_fa">洗红收费金额</label>
          <input type="number" id="st_pk_fa" name="clear_pk_fee_amount" value="{}" min="0" max="2000000000">
        </div>
        <div class="field">
          <label for="st_map_sec">各地图在线监控默认刷新间隔（秒，0=手动）</label>
          <input type="number" id="st_map_sec" name="live_map_refresh_secs" value="{}" min="0" max="600">
        </div>
      </div>
      <button type="submit" class="btn btn-primary btn-block">保存站点与自助规则设置</button>
    </form>
  </section>
</div>"#,
        icons::megaphone(16),
        esc(ctx.csrf),
        icons::settings(16),
        esc(ctx.csrf),
        esc(&s.site_title),
        esc(&s.client_version),
        esc(&s.game_domain),
        s.game_port,
        esc(s.client_download_url.as_deref().unwrap_or("")),
        esc(s.banner_notice.as_deref().unwrap_or("")),
        esc(&s.register_closed_message),
        if s.allow_registration { " checked" } else { "" },
        if s.allow_redeem { " checked" } else { "" },
        if s.show_home_highlights { " checked" } else { "" },
        if s.allow_stat_reset { " checked" } else { "" },
        if s.allow_batch_add_stats { " checked" } else { "" },
        if s.allow_self_unstuck { " checked" } else { "" },
        if s.allow_self_clear_pk { " checked" } else { "" },
        s.daily_stat_reset_limit,
        if s.stat_reset_fee_type == "free" { " selected" } else { "" },
        if s.stat_reset_fee_type == "Zen" { " selected" } else { "" },
        if s.stat_reset_fee_type == "GoblinPoints" { " selected" } else { "" },
        if s.stat_reset_fee_type == "WCoinC" { " selected" } else { "" },
        if s.stat_reset_fee_type == "WCoinP" { " selected" } else { "" },
        s.stat_reset_fee_amount,
        if s.clear_pk_fee_type == "free" { " selected" } else { "" },
        if s.clear_pk_fee_type == "Zen" { " selected" } else { "" },
        if s.clear_pk_fee_type == "GoblinPoints" { " selected" } else { "" },
        if s.clear_pk_fee_type == "WCoinC" { " selected" } else { "" },
        s.clear_pk_fee_amount,
        s.live_map_refresh_secs
    );

    body.push_str(&format!(r#"<section class="card"><div class="card-head"><h2>{}<span>已发布公告列表</span></h2></div>"#, icons::scroll(16)));
    if announcements.is_empty() {
        body.push_str(r#"<div class="empty">还没有发布任何公告。</div>"#);
    } else {
        body.push_str(r#"<div class="ann-list">"#);
        for a in announcements {
            let mut pin_str = String::new();
            if a.pinned == 1 { pin_str.push_str(r#"<span class="badge badge-gold">置顶</span>"#); }
            let en_str = if a.enabled == 1 { r#"<span class="badge badge-green">展示中</span>"# } else { r#"<span class="badge badge-gray">已隐藏</span>"# };
            let _ = write!(
                body,
                r#"<div class="ann-item{}">
  <div class="ann-meta">{pin_str}{}{en_str}<span class="mono">{}</span></div>
  <div class="ann-title">{}</div>
  <p class="ann-content" style="margin-bottom:10px">{}</p>
  <details style="margin-bottom:8px">
    <summary class="btn btn-sm" style="display:inline-flex">编辑内容</summary>
    <form method="post" action="/admin/announcements/{}/update" style="margin-top:10px">
      <input type="hidden" name="csrf" value="{}">
      <div class="form-row">
        <div class="field"><label>标题</label><input type="text" name="title" value="{}" maxlength="100" required></div>
        <div class="field"><label>分类</label><select name="category">
          <option value="notice"{}>公告</option>
          <option value="event"{}>活动</option>
          <option value="update"{}>更新</option>
          <option value="maintenance"{}>维护</option>
        </select></div>
      </div>
      <div class="field"><label>正文</label><textarea name="content" rows="3" maxlength="2000" required>{}</textarea></div>
      <div class="inline-form">
        <label class="checkbox-line"><input type="checkbox" name="pinned" value="1"{}> 置顶</label>
        <label class="checkbox-line"><input type="checkbox" name="enabled" value="1"{}> 展示</label>
        <button type="submit" class="btn btn-sm btn-primary">保存修改</button>
      </div>
    </form>
  </details>
  <form method="post" action="/admin/announcements/{}/delete" style="display:inline" data-confirm-title="删除公告" data-confirm="确认删除公告《{}》？" data-confirm-label="删除">
    <input type="hidden" name="csrf" value="{}">
    <button type="submit" class="btn btn-sm btn-danger">删除</button>
  </form>
</div>"#,
                if a.pinned == 1 { " pinned" } else { "" },
                ann_category_badge(&a.category),
                esc(&format_utc_to_beijing(&a.created_at)),
                esc(&a.title),
                esc(&a.content),
                a.id,
                esc(ctx.csrf),
                esc(&a.title),
                if a.category == "notice" { " selected" } else { "" },
                if a.category == "event" { " selected" } else { "" },
                if a.category == "update" { " selected" } else { "" },
                if a.category == "maintenance" { " selected" } else { "" },
                esc(&a.content),
                if a.pinned == 1 { " checked" } else { "" },
                if a.enabled == 1 { " checked" } else { "" },
                a.id,
                esc(&a.title),
                esc(ctx.csrf)
            );
        }
        body.push_str("</div>");
    }
    body.push_str("</section>");
    admin_layout(ctx, &body)
}

// === Admin 7: Audit Logs ===
pub fn admin_audit_page(ctx: &AdminCtx<'_>, logs: &[AuditLogRow], search: &str) -> String {
    let mut body = format!(
        r#"<section class="card">
  <div class="card-head"><h2>{}<span>管理员操作审计日志（最近 300 条）</span></h2></div>
  <form method="get" action="/admin/audit" class="inline-form" style="margin-bottom:12px">
    <input type="text" name="q" value="{}" placeholder="搜索操作类型 / 对象 / IP / 详情">
    <button type="submit" class="btn btn-sm btn-primary">{}<span>查询</span></button>
    <a href="/admin/audit" class="btn btn-sm">重置</a>
  </form>"#,
        icons::history(16),
        esc(search),
        icons::search(14)
    );
    if logs.is_empty() {
        body.push_str(r#"<div class="empty">暂无操作审计日志。</div>"#);
    } else {
        body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="audit-cap" class="table-wrapper"><table><caption id="audit-cap">后台关键操作不可抵赖审计记录</caption><thead><tr><th>操作类型</th><th>对象</th><th>详情</th><th>来源 IP</th><th>时间（北京时间）</th></tr></thead><tbody>"#);
        for a in logs {
            let _ = write!(
                body,
                r#"<tr><th>{}</th><td data-label="对象">{}</td><td data-label="详情" style="max-width:340px;word-break:break-word">{}</td><td data-label="IP" class="mono">{}</td><td data-label="时间" class="mono">{}</td></tr>"#,
                esc(&a.action),
                esc(&a.target),
                esc(&a.detail),
                esc(&a.ip),
                esc(&format_utc_to_beijing(&a.created_at))
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str("</section>");
    admin_layout(ctx, &body)
}

fn rank_class(rank: i32) -> &'static str {
    match rank {
        1 => "rank-1",
        2 => "rank-2",
        3 => "rank-3",
        _ => "",
    }
}

fn status_badge_html(status: &str) -> String {
    let cls = match status {
        "succeeded" => "badge-green",
        "pending" | "uncertain" => "badge-amber",
        "failed" => "badge-red",
        _ => "badge-gray",
    };
    format!(r#"<span class="badge {cls}">{}</span>"#, redeem_status_label(status))
}

// === Admin 8: Game Accounts & Characters Management (requires OPENMU_PG_URL) ===

fn account_state_code_badge(state: i32) -> String {
    let cls = match state {
        0 => "badge-green",
        2 | 3 => "badge-purple",
        4 | 5 => "badge-red",
        1 => "badge-blue",
        _ => "badge-gray",
    };
    format!(r#"<span class="badge {cls}">{}</span>"#, account_state_code_label(state))
}

fn char_status_badge(status: i32) -> String {
    let cls = match status {
        0 => "badge-green",
        32 => "badge-purple",
        1 => "badge-red",
        _ => "badge-gray",
    };
    format!(r#"<span class="badge {cls}">{}</span>"#, character_status_label(status))
}

fn hero_state_badge(state: i32) -> String {
    let cls = match state {
        1 | 2 => "badge-blue",
        4..=6 => "badge-red",
        _ => "badge-gray",
    };
    format!(r#"<span class="badge {cls}">{}</span>"#, hero_state_label(state))
}

fn fmt_dt_bj(dt: &chrono::DateTime<chrono::Utc>) -> String {
    dt.with_timezone(&beijing_offset()).format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn admin_accounts_setup_page(ctx: &AdminCtx<'_>, err: Option<&str>) -> String {
    let mut body = render_alert(None, err);
    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head"><h2>{}<span>尚未连接 OpenMU 数据库</span></h2><span class="badge badge-gray">未启用 OPENMU_PG_URL</span></div>
  <p class="muted">OpenMU 官方 API 暂不提供账号列表、角色删除和账号删除接口。配置可选环境变量 <code>OPENMU_PG_URL</code> 后，即可在此直接：</p>
  <ul style="margin:10px 0 14px;padding-left:20px;color:var(--text);font-size:0.9rem;display:grid;gap:6px">
    <li>分页浏览、搜索所有游戏账号（支持按账号名、邮箱、旗下角色名搜索）</li>
    <li>批量封禁 / 临时封禁 / 解封账号</li>
    <li>编辑账号邮箱、安全码、仓库密码、扩展仓库、仓库金币、禁言时长与权限状态</li>
    <li>深度管理游戏角色：等级、大师等级、转生、五维属性、金币、升级点、一键洗红名、一键回勇者大陆 / 传送任意地图坐标</li>
    <li>安全删除游戏角色与整个游戏账号（强制离线校验 + 输入名称二次确认 + 清理孤儿仓库/背包 + 审计留痕）</li>
    <li>一键解散战盟（解决盟主角色无法删除的问题）与强制踢下线（配合 <code>OPENMU_OPERATOR_KEY</code>）</li>
  </ul>
  <div class="alert alert-info" style="margin-bottom:0">{}<span>请在 Portainer 的 <code>openmu-portal</code> 堆栈中同时接入 OpenMU 数据库所在内部网络（如 <code>openmu_openmu-internal</code>），并添加环境变量 <code>OPENMU_PG_URL=postgres://postgres:你的数据库密码@openmu-postgres:5432/openmu</code> 后重新部署。</span></div>
</section>"#,
        icons::server(18),
        icons::info(16)
    );
    admin_layout(ctx, &body)
}

#[allow(clippy::too_many_arguments)]
pub fn admin_accounts_page(
    ctx: &AdminCtx<'_>,
    stats: Option<&PgStats>,
    rows: &[PgAccountRow],
    total: i64,
    search: &str,
    state_filter: &str,
    sort: &str,
    page: i64,
    page_size: i64,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);

    if let Some(st) = stats {
        let _ = write!(
            body,
            r#"<div class="grid grid-5" style="margin-bottom:18px">
  <div class="stat-card"><div class="label">游戏账号总数{}</div><div class="value">{}</div><div class="sub">正常 {} · 封禁 {} · GM {}</div></div>
  <div class="stat-card"><div class="label">游戏角色总数{}</div><div class="value green">{}</div><div class="sub">现有战盟 {} 个</div></div>
  <div class="stat-card"><div class="label">今日新注册{}</div><div class="value gold">{}</div><div class="sub">北京时间当日</div></div>
  <div class="stat-card"><div class="label">全服小霸王币{}</div><div class="value gold" style="font-size:1.25rem">{}</div><div class="sub">玩家存档余额汇总</div></div>
  <div class="stat-card"><div class="label">历史 W币 C / P{}</div><div class="value muted" style="font-size:1.05rem">{} / {}</div><div class="sub">已停用</div></div>
</div>"#,
            icons::users(14),
            format_number(st.total_accounts),
            st.active_accounts,
            st.banned_accounts,
            st.gm_accounts,
            icons::sword(14),
            format_number(st.total_characters),
            st.total_guilds,
            icons::plus(14),
            st.today_registrations,
            icons::coins(14),
            format_number(st.total_gp),
            icons::coins(14),
            format_number(st.total_wc_c),
            format_number(st.total_wc_p)
        );
    }

    let _ = write!(
        body,
        r#"<section class="card">
  <div class="card-head">
    <h2>{}<span>游戏账号列表（共 {} 个）</span></h2>
    <span class="badge badge-gray">第 {} 页</span>
  </div>
  <form method="get" action="/admin/accounts" class="inline-form" style="margin-bottom:12px">
    <input type="text" name="q" value="{}" placeholder="搜索账号名 / 邮箱 / 旗下角色名">
    <select name="state">
      <option value=""{}>全部状态</option>
      <option value="normal"{}>正常</option>
      <option value="banned"{}>已封禁 / 临时封禁</option>
      <option value="gm"{}>管理员 (GM)</option>
      <option value="spectator"{}>观战</option>
    </select>
    <select name="sort">
      <option value="reg_desc"{}>按注册时间（最新）</option>
      <option value="seen_desc"{}>按最近登录（最新）</option>
      <option value="chars_desc"{}>按角色数量（最多）</option>
      <option value="login_asc"{}>按账号名 (A-Z)</option>
    </select>
    <button type="submit" class="btn btn-sm btn-primary">{}<span>筛选</span></button>
    <a href="/admin/accounts" class="btn btn-sm">重置</a>
  </form>
  <div class="bulk-bar">
    <span>已勾选 <strong id="bulk-selected-count" class="mono">0</strong> 个账号</span>
    <div class="inline-form">
      <form method="post" action="/admin/accounts/batch" style="margin:0" onsubmit="return prepareBulkIds(this,'unban')">
        <input type="hidden" name="csrf" value="{}"><input type="hidden" name="ids" value=""><input type="hidden" name="action" value="unban">
        <button type="submit" class="btn btn-sm">批量解封</button>
      </form>
      <form method="post" action="/admin/accounts/batch" style="margin:0" onsubmit="return prepareBulkIds(this,'tempban')" data-confirm-title="批量临时封禁" data-confirm="确认将勾选的账号全部设为临时封禁状态？" data-confirm-label="确认临时封禁">
        <input type="hidden" name="csrf" value="{}"><input type="hidden" name="ids" value=""><input type="hidden" name="action" value="tempban">
        <button type="submit" class="btn btn-sm">批量临时封禁</button>
      </form>
      <form method="post" action="/admin/accounts/batch" style="margin:0" onsubmit="return prepareBulkIds(this,'ban')" data-confirm-title="批量永久封禁" data-confirm="确认将勾选的账号全部永久封禁？已在线账号需在详情页踢下线后生效。" data-confirm-label="确认封禁">
        <input type="hidden" name="csrf" value="{}"><input type="hidden" name="ids" value=""><input type="hidden" name="action" value="ban">
        <button type="submit" class="btn btn-sm btn-danger">批量永久封禁</button>
      </form>
    </div>
  </div>"#,
        icons::shield(16),
        format_number(total),
        page,
        esc(search),
        if state_filter.is_empty() { " selected" } else { "" },
        if state_filter == "normal" { " selected" } else { "" },
        if state_filter == "banned" { " selected" } else { "" },
        if state_filter == "gm" { " selected" } else { "" },
        if state_filter == "spectator" { " selected" } else { "" },
        if sort == "reg_desc" || sort.is_empty() { " selected" } else { "" },
        if sort == "seen_desc" { " selected" } else { "" },
        if sort == "chars_desc" { " selected" } else { "" },
        if sort == "login_asc" { " selected" } else { "" },
        icons::search(14),
        esc(ctx.csrf),
        esc(ctx.csrf),
        esc(ctx.csrf)
    );

    if rows.is_empty() {
        body.push_str(r#"<div class="empty">没有符合筛选条件的游戏账号。</div>"#);
    } else {
        body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="acc-list-cap" class="table-wrapper"><table><caption id="acc-list-cap">OpenMU 游戏账号全量分页列表</caption><thead><tr><th><input type="checkbox" aria-label="全选本页账号" onchange="toggleSelectAllCodes(this)"> 账号名</th><th>状态</th><th>邮箱</th><th>角色数 / 最高级</th><th>小霸王币（旧C/P）</th><th>注册时间</th><th>最近登录</th><th>操作</th></tr></thead><tbody>"#);
        for a in rows {
            let enc_login = urlencoding::encode(&a.login_name);
            let mail = if a.email.is_empty() { "-" } else { &a.email };
            let _ = write!(
                body,
                r#"<tr>
  <th class="mono"><label class="checkbox-line" style="font-weight:700"><input type="checkbox" class="code-row-check" value="{}" onchange="updateBulkCount()"><a href="/admin/accounts/{enc_login}">{}</a></label></th>
  <td data-label="状态">{}</td>
  <td data-label="邮箱" style="max-width:180px;word-break:break-all">{}</td>
  <td data-label="角色" class="mono">{} 个 / Lv.{}</td>
  <td data-label="币余额" class="mono"><strong>{}</strong> <span class="muted">({}/{})</span></td>
  <td data-label="注册" class="mono">{}</td>
  <td data-label="最近登录" class="mono">{}</td>
  <td data-label="操作"><div class="actions-cell">
    <a class="btn btn-sm btn-primary" href="/admin/accounts/{enc_login}">管理</a>
    <a class="btn btn-sm" href="/admin/grants?prefill={enc_login}">资产</a>
    <form method="post" action="/admin/accounts/{enc_login}/delete" style="margin:0" data-confirm-title="永久删除游戏账号" data-confirm="警告：将永久删除账号 {} 及其名下全部 {} 个角色、装备、背包与仓库，操作不可恢复！若未配置 Operator 密钥请先确认该账号已退出游戏。" data-confirm-match="{}" data-confirm-label="永久删除账号">
      <input type="hidden" name="csrf" value="{}">
      <input type="hidden" name="confirm_name" value="">
      <button type="submit" class="btn btn-sm btn-danger">删除</button>
    </form>
  </div></td>
</tr>"#,
                a.id,
                esc(&a.login_name),
                account_state_code_badge(a.state),
                esc(mail),
                a.char_count,
                a.max_level,
                format_number(a.goblin_points as i64),
                format_number(a.w_coin_c as i64),
                format_number(a.w_coin_p as i64),
                esc(&fmt_dt_bj(&a.registration_date)),
                esc(&fmt_dt_bj(&a.last_seen_date)),
                esc(&a.login_name),
                a.char_count,
                esc(&a.login_name),
                esc(ctx.csrf)
            );
        }
        body.push_str("</tbody></table></div>");
    }

    let total_pages = ((total + page_size - 1) / page_size).max(1);
    let qs_base = format!(
        "q={}&state={}&sort={}",
        urlencoding::encode(search),
        urlencoding::encode(state_filter),
        urlencoding::encode(sort)
    );
    let prev_btn = if page > 1 {
        format!(r#"<a class="btn btn-sm" href="/admin/accounts?{qs_base}&page={}">上一页</a>"#, page - 1)
    } else {
        String::new()
    };
    let next_btn = if page < total_pages {
        format!(r#"<a class="btn btn-sm" href="/admin/accounts?{qs_base}&page={}">下一页</a>"#, page + 1)
    } else {
        String::new()
    };
    let _ = write!(
        body,
        r#"<div class="pagination"><span>第 {page} / {total_pages} 页 · 每页 {page_size} 条</span><div class="inline-form">{prev_btn}{next_btn}</div></div></section>"#
    );
    admin_layout(ctx, &body)
}

#[allow(clippy::too_many_arguments)]
pub fn admin_account_detail_page(
    ctx: &AdminCtx<'_>,
    acc: &PgAccountDetail,
    chars: &[PgCharacterRow],
    is_online: Option<Result<bool, &str>>,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);
    let enc_login = urlencoding::encode(&acc.login_name);

    let online_html = match is_online {
        Some(Ok(true)) => format!(
            r#"<span class="badge badge-green">游戏中在线</span>
<form method="post" action="/admin/accounts/{enc_login}/disconnect" style="margin:0" data-confirm-title="强制踢下线" data-confirm="确认断开账号 {} 的当前游戏连接？" data-confirm-label="踢下线">
  <input type="hidden" name="csrf" value="{}">
  <button type="submit" class="btn btn-sm btn-danger">强制踢下线</button>
</form>"#,
            esc(&acc.login_name),
            esc(ctx.csrf)
        ),
        Some(Ok(false)) => r#"<span class="badge badge-gray">当前离线</span>"#.to_string(),
        Some(Err(e)) => format!(r#"<span class="badge badge-amber">在线检测异常：{}</span>"#, esc(e)),
        None => r#"<span class="badge badge-gray">未配 Operator 密钥，修改前请确保已离线</span>"#.to_string(),
    };

    let chat_ban_str = match acc.chat_ban_until {
        Some(dt) if dt > chrono::Utc::now() => format!("禁言至 {}", fmt_dt_bj(&dt)),
        _ => "未禁言".to_string(),
    };
    let vault_money_str = acc
        .vault_money
        .map(|m| format_number(m as i64))
        .unwrap_or_else(|| "未初始化".to_string());

    let _ = write!(
        body,
        r#"<div class="page-head">
  <div>
    <h1>{}<span>账号：{}</span></h1>
    <p>UUID：<span class="mono">{}</span></p>
  </div>
  <div class="inline-form">
    {online_html}
    <a class="btn btn-sm btn-primary" href="/admin/grants?prefill={enc_login}">发放 / 扣除商城币</a>
    <a class="btn btn-sm" href="/admin/accounts">返回账号列表</a>
  </div>
</div>

<div class="kv-grid" style="margin-bottom:18px">
  <div class="kv-item"><div class="k">账号状态</div><div class="v">{}</div></div>
  <div class="kv-item"><div class="k">小霸王币（旧 WCoinC / P）</div><div class="v mono">{} <span class="muted">({} / {})</span></div></div>
  <div class="kv-item"><div class="k">仓库金币 (Zen)</div><div class="v mono">{vault_money_str}</div></div>
  <div class="kv-item"><div class="k">禁言状态</div><div class="v">{}</div></div>
  <div class="kv-item"><div class="k">注册时间（北京时间）</div><div class="v mono">{}</div></div>
  <div class="kv-item"><div class="k">最近登录（北京时间）</div><div class="v mono">{}</div></div>
</div>"#,
        icons::shield(22),
        esc(&acc.login_name),
        acc.id,
        account_state_code_badge(acc.state),
        format_number(acc.goblin_points as i64),
        format_number(acc.w_coin_c as i64),
        format_number(acc.w_coin_p as i64),
        esc(&chat_ban_str),
        esc(&fmt_dt_bj(&acc.registration_date)),
        esc(&fmt_dt_bj(&acc.last_seen_date))
    );

    // 账号名下角色列表
    body.push_str(&format!(
        r#"<section class="card"><div class="card-head"><h2>{}<span>旗下游戏角色（{} 个）</span></h2><span class="badge badge-gray">修改或删除前请确保账号已离线</span></div>"#,
        icons::sword(16),
        chars.len()
    ));
    if chars.is_empty() {
        body.push_str(r#"<div class="empty">该账号下暂无游戏角色。</div>"#);
    } else {
        body.push_str(r#"<div tabindex="0" role="region" aria-labelledby="acc-chars-cap" class="table-wrapper"><table><caption id="acc-chars-cap">该账号下的全部角色及战盟/坐标/操作</caption><thead><tr><th>角色名</th><th>职业</th><th>等级 / 大师 / 转生</th><th>状态 / 红名</th><th>金币 (Zen)</th><th>位置</th><th>战盟</th><th>操作</th></tr></thead><tbody>"#);
        for ch in chars {
            let enc_char = urlencoding::encode(&ch.name);
            let money_s = ch.money.map(|m| format_number(m as i64)).unwrap_or_else(|| "-".to_string());
            let guild_html = match (&ch.guild_name, ch.guild_id, ch.guild_status) {
                (Some(gn), Some(gid), Some(2)) => format!(
                    r#"<div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap"><span>{}</span><span class="badge badge-amber">盟主</span><form method="post" action="/admin/guilds/{gid}/disband" style="margin:0" data-confirm-title="解散战盟" data-confirm="确认永久解散战盟「{}」？解散后所有成员将退出该战盟，随后可删除盟主角色。" data-confirm-match="{}" data-confirm-label="确认解散"><input type="hidden" name="csrf" value="{}"><input type="hidden" name="confirm_name" value=""><input type="hidden" name="back" value="/admin/accounts/{enc_login}"><button type="submit" class="btn btn-sm btn-danger">解散</button></form></div>"#,
                    esc(gn),
                    esc(gn),
                    esc(gn),
                    esc(ctx.csrf)
                ),
                (Some(gn), _, Some(st)) => format!("{} <span class=\"badge badge-gray\">{}</span>", esc(gn), guild_position_label(st)),
                _ => "-".to_string(),
            };
            let _ = write!(
                body,
                r#"<tr>
  <th><a href="/admin/characters/{}">{}</a><div class="sub">槽位 {}</div></th>
  <td data-label="职业">{}</td>
  <td data-label="等级" class="mono">Lv.{} / M.{} / {}转</td>
  <td data-label="状态"><div style="display:flex;gap:4px;flex-wrap:wrap">{}{}</div><div class="sub">PK: {}</div></td>
  <td data-label="金币" class="mono">{money_s}</td>
  <td data-label="位置">{} ({}, {})</td>
  <td data-label="战盟">{guild_html}</td>
  <td data-label="操作"><div class="actions-cell">
    <a class="btn btn-sm btn-primary" href="/admin/characters/{}">编辑</a>
    <a class="btn btn-sm" href="/characters/{enc_char}" target="_blank" rel="noopener">装备</a>
    <form method="post" action="/admin/characters/{}/clear-pk" style="margin:0"><input type="hidden" name="csrf" value="{}"><input type="hidden" name="back" value="/admin/accounts/{enc_login}"><button type="submit" class="btn btn-sm">洗红</button></form>
    <form method="post" action="/admin/characters/{}/move-lorencia" style="margin:0"><input type="hidden" name="csrf" value="{}"><input type="hidden" name="back" value="/admin/accounts/{enc_login}"><button type="submit" class="btn btn-sm">回城</button></form>
    <form method="post" action="/admin/characters/{}/delete" style="margin:0" data-confirm-title="永久删除游戏角色" data-confirm="警告：将永久删除角色「{}」及其全部穿戴装备、背包物品、技能、任务与好友记录，不可恢复！" data-confirm-match="{}" data-confirm-label="永久删除角色">
      <input type="hidden" name="csrf" value="{}"><input type="hidden" name="confirm_name" value=""><input type="hidden" name="back" value="/admin/accounts/{enc_login}">
      <button type="submit" class="btn btn-sm btn-danger">删除</button>
    </form>
  </div></td>
</tr>"#,
                ch.id,
                esc(&ch.name),
                ch.character_slot,
                esc(&class_name_zh(&ch.class_name)),
                ch.level,
                ch.master_level,
                ch.resets,
                char_status_badge(ch.character_status),
                hero_state_badge(ch.hero_state),
                ch.pk_count,
                esc(&map_name_zh(ch.map_name.as_deref())),
                ch.position_x,
                ch.position_y,
                ch.id,
                ch.id,
                esc(ctx.csrf),
                ch.id,
                esc(ctx.csrf),
                ch.id,
                esc(&ch.name),
                esc(&ch.name),
                esc(ctx.csrf)
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str("</section>");

    // 账号属性编辑 + 密码重置 + 危险区
    let vault_money_input = if let Some(m) = acc.vault_money {
        format!(
            r#"<div class="field"><label for="acc_vmoney">仓库金币 (Zen)</label><input type="number" id="acc_vmoney" name="vault_money" min="0" max="2000000000" value="{m}"></div>"#
        )
    } else {
        r#"<div class="field"><label>仓库金币 (Zen)</label><input type="text" value="未初始化仓库" disabled></div>"#.to_string()
    };

    let pwd_reset_card = if ctx.has_operator_key {
        format!(
            r#"<section class="card">
  <div class="card-head"><h2>{}<span>重置账号密码</span></h2></div>
  <p class="muted">通过 OpenMU Operator API 写入 BCrypt 密码哈希（要求账号当前离线）。</p>
  <form method="post" action="/admin/accounts/{enc_login}/reset-password" data-confirm-title="重置账号密码" data-confirm="确认重置账号 {} 的游戏密码？" data-confirm-label="确认重置">
    <input type="hidden" name="csrf" value="{}">
    <div class="field"><label for="rp_new_pwd">新密码（3～20 位可见英文字符）</label><input type="password" id="rp_new_pwd" name="new_password" minlength="3" maxlength="20" required autocomplete="new-password"></div>
    <button type="submit" class="btn btn-primary btn-block">执行重置密码</button>
  </form>
</section>"#,
            icons::key(16),
            esc(&acc.login_name),
            esc(ctx.csrf)
        )
    } else {
        format!(
            r#"<section class="card"><div class="card-head"><h2>{}<span>重置账号密码</span></h2></div><div class="alert alert-info" style="margin-bottom:0">{}<span>配置可选环境变量 <code>OPENMU_OPERATOR_KEY</code> 后可在此一键安全重置离线账号密码。</span></div></section>"#,
            icons::key(16),
            icons::info(16)
        )
    };

    let _ = write!(
        body,
        r#"<div class="grid grid-2">
  <section class="card">
    <div class="card-head"><h2>{}<span>编辑账号属性</span></h2></div>
    <p class="muted">在线玩家退出游戏时可能会回写覆盖存档，建议先踢下线后再保存。</p>
    <form method="post" action="/admin/accounts/{enc_login}/update">
      <input type="hidden" name="csrf" value="{}">
      <div class="form-row">
        <div class="field"><label for="acc_state">账号状态 / 权限</label><select id="acc_state" name="state">
          <option value="0"{}>正常</option>
          <option value="1"{}>观战</option>
          <option value="2"{}>管理员 (GM)</option>
          <option value="3"{}>隐身管理员</option>
          <option value="4"{}>永久封禁</option>
          <option value="5"{}>临时封禁</option>
        </select></div>
        <div class="field"><label for="acc_chatban">禁言操作</label><select id="acc_chatban" name="chat_ban_action">
          <option value="keep">保持当前状态</option>
          <option value="clear">解除禁言</option>
          <option value="1h">禁言 1 小时</option>
          <option value="24h">禁言 24 小时</option>
          <option value="7d">禁言 7 天</option>
          <option value="30d">禁言 30 天</option>
        </select></div>
      </div>
      <div class="form-row">
        <div class="field"><label for="acc_email">电子邮箱</label><input type="text" id="acc_email" name="email" value="{}" maxlength="120"></div>
        <div class="field"><label for="acc_lang">语言代码</label><input type="text" id="acc_lang" name="language_iso_code" value="{}" maxlength="3" placeholder="zh / en"></div>
      </div>
      <div class="form-row">
        <div class="field"><label for="acc_sec">安全码（删角/踢人）</label><input type="text" id="acc_sec" name="security_code" value="{}" maxlength="20"></div>
        <div class="field"><label for="acc_vpwd">仓库密码</label><input type="text" id="acc_vpwd" name="vault_password" value="{}" maxlength="20"></div>
      </div>
      <div class="form-row" style="align-items:end">
        {vault_money_input}
        <div class="field" style="margin-bottom:8px"><label class="checkbox-line"><input type="checkbox" name="is_vault_extended" value="1"{}> 已开启扩展仓库</label></div>
      </div>
      <button type="submit" class="btn btn-primary btn-block">保存账号属性</button>
    </form>
  </section>

  <div style="display:grid;gap:18px;align-content:start">
    {pwd_reset_card}
    <section class="card danger-zone">
      <div class="card-head"><h2 style="color:#fca5a5">{}<span>危险操作：永久删除账号</span></h2></div>
      <p class="muted">将从 OpenMU PostgreSQL 永久删除账号 <strong>{}</strong> 及名下全部 <strong>{}</strong> 个角色、穿戴装备、背包、仓库、邮件与商城发放记录，<strong>无法撤销</strong>。若账号下有战盟盟主角色，请先在上方点击「解散」。</p>
      <form method="post" action="/admin/accounts/{enc_login}/delete" data-confirm-title="永久删除游戏账号" data-confirm="此操作不可恢复！将彻底删除账号 {} 及全部 {} 个角色与物品数据。" data-confirm-match="{}" data-confirm-label="我确认永久删除">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="confirm_name" value="">
        <button type="submit" class="btn btn-danger btn-block">{}<span>永久删除该账号</span></button>
      </form>
    </section>
  </div>
</div>"#,
        icons::settings(16),
        esc(ctx.csrf),
        if acc.state == 0 { " selected" } else { "" },
        if acc.state == 1 { " selected" } else { "" },
        if acc.state == 2 { " selected" } else { "" },
        if acc.state == 3 { " selected" } else { "" },
        if acc.state == 4 { " selected" } else { "" },
        if acc.state == 5 { " selected" } else { "" },
        esc(&acc.email),
        esc(&acc.language_iso_code),
        esc(&acc.security_code),
        esc(&acc.vault_password),
        if acc.is_vault_extended { " checked" } else { "" },
        icons::trash(16),
        esc(&acc.login_name),
        chars.len(),
        esc(&acc.login_name),
        chars.len(),
        esc(&acc.login_name),
        esc(ctx.csrf),
        icons::trash(15)
    );

    admin_layout(ctx, &body)
}

#[allow(clippy::too_many_arguments)]
pub fn admin_character_edit_page(
    ctx: &AdminCtx<'_>,
    ch: &PgCharacterDetail,
    stats: &PgCharacterStats,
    maps: &[PgMapOption],
    is_online: Option<Result<bool, &str>>,
    ok: Option<&str>,
    err: Option<&str>,
) -> String {
    let mut body = render_alert(ok, err);
    let enc_login = urlencoding::encode(&ch.login_name);
    let enc_name = urlencoding::encode(&ch.name);

    let online_badge = match is_online {
        Some(Ok(true)) => r#"<span class="badge badge-green">所属账号在线中（请先踢下线再保存）</span>"#.to_string(),
        Some(Ok(false)) => r#"<span class="badge badge-gray">所属账号离线</span>"#.to_string(),
        Some(Err(e)) => format!(r#"<span class="badge badge-amber">在线检测异常：{}</span>"#, esc(e)),
        None => r#"<span class="badge badge-gray">请确认玩家已下线</span>"#.to_string(),
    };

    let mut map_opts = String::new();
    for m in maps {
        let sel = if ch.current_map_id == Some(m.id) { " selected" } else { "" };
        let _ = write!(
            map_opts,
            r#"<option value="{}"{sel}>#{} {}</option>"#,
            m.id,
            m.number,
            esc(&map_name_zh(Some(&m.name)))
        );
    }

    let money_input = if let Some(m) = ch.money {
        format!(r#"<input type="number" id="ch_money" name="money" min="0" max="2000000000" value="{m}">"#)
    } else {
        r#"<input type="text" value="未初始化背包" disabled>"#.to_string()
    };

    let _ = write!(
        body,
        r#"<div class="page-head">
  <div>
    <h1>{}<span>角色管理：{}</span></h1>
    <p>{} · 所属账号：<a href="/admin/accounts/{enc_login}"><strong>{}</strong></a> · 槽位 {} · 创建时间 <span class="mono">{}</span></p>
  </div>
  <div class="inline-form">
    {online_badge}
    <a class="btn btn-sm" href="/characters/{enc_name}" target="_blank" rel="noopener">查看装备页</a>
    <a class="btn btn-sm" href="/admin/accounts/{enc_login}">返回账号详情</a>
  </div>
</div>

<section class="card">
  <div class="card-head">
    <h2>{}<span>快捷操作</span></h2>
    <div class="inline-form">
      <form method="post" action="/admin/characters/{}/clear-pk" style="margin:0">
        <input type="hidden" name="csrf" value="{}"><input type="hidden" name="back" value="/admin/characters/{}">
        <button type="submit" class="btn btn-sm btn-primary">一键洗红名</button>
      </form>
      <form method="post" action="/admin/characters/{}/move-lorencia" style="margin:0">
        <input type="hidden" name="csrf" value="{}"><input type="hidden" name="back" value="/admin/characters/{}">
        <button type="submit" class="btn btn-sm">一键回勇者大陆 (125,125)</button>
      </form>
    </div>
  </div>
  <div class="kv-grid">
    <div class="kv-item"><div class="k">经验值 (EXP)</div><div class="v mono">{}</div></div>
    <div class="kv-item"><div class="k">大师经验值</div><div class="v mono">{}</div></div>
    <div class="kv-item"><div class="k">当前位置</div><div class="v">{} ({}, {})</div></div>
    <div class="kv-item"><div class="k">战盟</div><div class="v">{}</div></div>
  </div>
</section>

<section class="card">
  <div class="card-head"><h2>{}<span>编辑角色属性、状态与坐标</span></h2></div>
  <form method="post" action="/admin/characters/{}/update">
    <input type="hidden" name="csrf" value="{}">
    <h3 style="margin:0 0 10px;font-size:0.95rem;color:var(--muted)">身份、状态与背包</h3>
    <div class="form-row">
      <div class="field"><label for="ch_status">角色状态</label><select id="ch_status" name="character_status">
        <option value="0"{}>正常</option>
        <option value="1"{}>已封禁</option>
        <option value="32"{}>管理员 (GM 图标)</option>
      </select></div>
      <div class="field"><label for="ch_hero">红名 / 英雄状态</label><select id="ch_hero" name="hero_state">
        <option value="0"{}>新手</option>
        <option value="1"{}>英雄</option>
        <option value="2"{}>微光英雄</option>
        <option value="3"{}>正常</option>
        <option value="4"{}>红名警告</option>
        <option value="5"{}>一阶红名</option>
        <option value="6"{}>二阶恶人</option>
      </select></div>
      <div class="field"><label for="ch_pk">PK 击杀数</label><input type="number" id="ch_pk" name="pk_count" min="0" max="999999" value="{}"></div>
      <div class="field"><label for="ch_inv_ext">扩展背包页数 (0-4)</label><input type="number" id="ch_inv_ext" name="inventory_extensions" min="0" max="4" value="{}"></div>
      <div class="field"><label for="ch_money">背包金币 (Zen)</label>{money_input}</div>
    </div>

    <h3 style="margin:14px 0 10px;font-size:0.95rem;color:var(--muted)">地图位置传送</h3>
    <div class="form-row">
      <div class="field" style="grid-column:span 2"><label for="ch_map">所在地图</label><select id="ch_map" name="current_map_id">{map_opts}</select></div>
      <div class="field"><label for="ch_px">坐标 X (0-255)</label><input type="number" id="ch_px" name="position_x" min="0" max="255" value="{}"></div>
      <div class="field"><label for="ch_py">坐标 Y (0-255)</label><input type="number" id="ch_py" name="position_y" min="0" max="255" value="{}"></div>
    </div>

    <h3 style="margin:14px 0 10px;font-size:0.95rem;color:var(--muted)">等级、转生与自由点数</h3>
    <div class="form-row">
      <div class="field"><label for="ch_lv">等级 (1-400)</label><input type="number" id="ch_lv" name="level" min="1" max="400" value="{}"></div>
      <div class="field"><label for="ch_mlv">大师等级 (0-400)</label><input type="number" id="ch_mlv" name="master_level" min="0" max="400" value="{}"></div>
      <div class="field"><label for="ch_rs">转生次数</label><input type="number" id="ch_rs" name="resets" min="0" max="100000" value="{}"></div>
      <div class="field"><label for="ch_pts">未分配升级点</label><input type="number" id="ch_pts" name="level_up_points" min="0" max="500000" value="{}"></div>
      <div class="field"><label for="ch_mpts">未分配大师点</label><input type="number" id="ch_mpts" name="master_level_up_points" min="0" max="10000" value="{}"></div>
    </div>

    <h3 style="margin:14px 0 10px;font-size:0.95rem;color:var(--muted)">基础五维属性</h3>
    <div class="form-row">
      <div class="field"><label for="st_str">力量</label><input type="number" id="st_str" name="strength" min="0" max="65535" value="{}"></div>
      <div class="field"><label for="st_agi">敏捷</label><input type="number" id="st_agi" name="agility" min="0" max="65535" value="{}"></div>
      <div class="field"><label for="st_vit">体力</label><input type="number" id="st_vit" name="vitality" min="0" max="65535" value="{}"></div>
      <div class="field"><label for="st_ene">智力</label><input type="number" id="st_ene" name="energy" min="0" max="65535" value="{}"></div>
      <div class="field"><label for="st_cmd">统率</label><input type="number" id="st_cmd" name="leadership" min="0" max="65535" value="{}"></div>
    </div>

    <button type="submit" class="btn btn-primary btn-block">保存角色修改</button>
  </form>
</section>

<section class="card danger-zone">
  <div class="card-head"><h2 style="color:#fca5a5">{}<span>危险操作：永久删除角色</span></h2></div>
  <p class="muted">将永久删除角色 <strong>{}</strong> 及全部穿戴装备、背包物品、技能、任务与好友记录，操作不可恢复。若该角色为战盟盟主，请先返回账号详情页解散战盟。</p>
  <form method="post" action="/admin/characters/{}/delete" data-confirm-title="永久删除游戏角色" data-confirm="此操作不可恢复！将彻底删除角色「{}」的所有数据。" data-confirm-match="{}" data-confirm-label="我确认永久删除">
    <input type="hidden" name="csrf" value="{}">
    <input type="hidden" name="confirm_name" value="">
    <input type="hidden" name="back" value="/admin/accounts/{enc_login}">
    <button type="submit" class="btn btn-danger btn-block">{}<span>永久删除该角色</span></button>
  </form>
</section>"#,
        icons::sword(22),
        esc(&ch.name),
        esc(&class_name_zh(&ch.class_name)),
        esc(&ch.login_name),
        ch.character_slot,
        esc(&fmt_dt_bj(&ch.create_date)),
        icons::settings(16),
        ch.id,
        esc(ctx.csrf),
        ch.id,
        ch.id,
        esc(ctx.csrf),
        ch.id,
        format_number(ch.experience),
        format_number(ch.master_experience),
        esc(&map_name_zh(ch.map_name.as_deref())),
        ch.position_x,
        ch.position_y,
        esc(ch.guild_name.as_deref().unwrap_or("无战盟")),
        icons::settings(16),
        ch.id,
        esc(ctx.csrf),
        if ch.character_status == 0 { " selected" } else { "" },
        if ch.character_status == 1 { " selected" } else { "" },
        if ch.character_status == 32 { " selected" } else { "" },
        if ch.hero_state == 0 { " selected" } else { "" },
        if ch.hero_state == 1 { " selected" } else { "" },
        if ch.hero_state == 2 { " selected" } else { "" },
        if ch.hero_state == 3 { " selected" } else { "" },
        if ch.hero_state == 4 { " selected" } else { "" },
        if ch.hero_state == 5 { " selected" } else { "" },
        if ch.hero_state == 6 { " selected" } else { "" },
        ch.pk_count,
        ch.inventory_extensions,
        ch.position_x,
        ch.position_y,
        stats.level,
        stats.master_level,
        stats.resets,
        ch.level_up_points,
        ch.master_level_up_points,
        stats.strength,
        stats.agility,
        stats.vitality,
        stats.energy,
        stats.leadership,
        icons::trash(16),
        esc(&ch.name),
        ch.id,
        esc(&ch.name),
        esc(&ch.name),
        esc(ctx.csrf),
        icons::trash(15)
    );

    admin_layout(ctx, &body)
}


#[cfg(test)]
mod tests {
    use super::*;

    fn test_settings() -> EffectiveSettings {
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
    fn player_pages_never_render_game_domain_or_port() {
        let settings = test_settings();
        let ctx = LayoutCtx {
            settings: &settings,
            active: "home",
            player_login: Some("hero"),
            player_csrf: Some("csrf123"),
            title: "首页",
        };
        let status = ServerStatus {
            players: 42,
            servers: vec![GameServerStatus {
                id: 0,
                name: "GameServer 1".to_string(),
                is_online: true,
                players: 42,
                maximum_players: 300,
            }],
        };
        let events = vec![ServerEvents {
            server_id: 0,
            server_name: "GameServer 1".to_string(),
            events: vec![ScheduledEvent {
                id: "1".to_string(),
                name: "BloodCastleStartPlugIn".to_string(),
                next_start_utc: "2026-12-22T12:00:00Z".to_string(),
            }],
        }];
        let mg = MiniGameRanking {
            mini_game_type: None,
            available_types: vec![],
            days: None,
            entries: vec![],
        };

        let ov = HashMap::new();
        let pages = [
            ("home", home_page(&ctx, Ok(&status), Ok(&events), &[], &[], None, &ov)),
            ("redeem", redeem_page(&ctx, Some("csrf123"), None, None)),
            ("events", events_page(&ctx, Ok(&events), &ov)),
            ("ranking", ranking_page(&ctx, "level", None, Ok(&[]), None, None, Ok(&mg))),
            ("account", account_page(&ctx, "csrf123", "hero", None, None, None, None, false, &[], &ov, None, None)),
        ];

        for (name, html) in pages {
            assert!(
                !html.contains("secret-mu-host.internal"),
                "page `{name}` leaked game_domain"
            );
            assert!(
                !html.contains("55901"),
                "page `{name}` leaked game_port"
            );
        }
    }

    #[test]
    fn events_page_renders_chinese_for_openmu_plugin_names() {
        let settings = test_settings();
        let ctx = LayoutCtx {
            settings: &settings,
            active: "events",
            player_login: None,
            player_csrf: None,
            title: "活动预告",
        };
        let events = vec![ServerEvents {
            server_id: 0,
            server_name: "GameServer 1".to_string(),
            events: vec![
                ScheduledEvent {
                    id: "1".to_string(),
                    name: "BloodCastleStartPlugIn".to_string(),
                    next_start_utc: "2026-12-22T12:00:00Z".to_string(),
                },
                ScheduledEvent {
                    id: "2".to_string(),
                    name: "ChaosCastleStartPlugIn".to_string(),
                    next_start_utc: "2026-12-22T13:00:00Z".to_string(),
                },
            ],
        }];
        let html = events_page(&ctx, Ok(&events), &HashMap::new());
        assert!(html.contains("血色城堡"), "missing Chinese translation for BloodCastle");
        assert!(html.contains("赤色要塞"), "missing Chinese translation for ChaosCastle");
        assert!(!html.contains("BloodCastleStartPlugIn"), "leaked raw plugin name");
        assert!(!html.contains("ChaosCastleStartPlugIn"), "leaked raw plugin name");
    }

    #[test]
    fn character_page_translates_items_by_group_and_number() {
        let settings = test_settings();
        let ctx = LayoutCtx {
            settings: &settings,
            active: "ranking",
            player_login: None,
            player_csrf: None,
            title: "角色档案",
        };
        let ch = WebsiteCharacter {
            name: "Hero".to_string(),
            class_name: "Blade Master".to_string(),
            level: 400,
            master_level: 0,
            resets: 0,
            guild_name: None,
            equipped_items: vec![WebsiteItem {
                slot: 0,
                group: 0,
                number: 19,
                name: "Divine Sword of Archangel".to_string(),
                level: 13,
                is_excellent: true,
                is_ancient: false,
                ancient_set_name: None,
                has_skill: true,
                sockets: 0,
                options: vec![],
            }],
        };
        let html = character_page(&ctx, "Hero", Ok(Some(&ch)), &HashMap::new());
        assert!(html.contains("大天使之剑"), "expected Chinese item via (0,19), got html");
    }
}
