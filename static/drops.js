/* === OpenMU Portal — 掉落与装备图鉴 (/drops) === */
(function () {
  var app = document.getElementById("drops-app");
  if (!app) return;

  var DATA = null;
  var curTab = "drop";
  var activeLegend = "";
  var itemQuick = "all";
  var boxQuick = "all";
  var collapsed = new Set();
  var searchTimer = null;
  var setById = {};
  var mapByIdx = {};

  var TAB_HASHES = { drop: "drop", sets: "sets", items: "items", options: "options", special: "special", boxes: "boxes" };
  var ENH = {
    weapon: [0, 3, 6, 9, 12, 15, 18, 21, 24, 27, 31, 36, 42, 49, 57, 66],
    armor: [0, 3, 6, 9, 12, 15, 18, 21, 24, 27, 31, 36, 42, 49, 57, 66],
    shield_def: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    shield_dr: [0, 3, 6, 9, 12, 15, 18, 21, 24, 27, 31, 36, 42, 49, 57, 66],
    staff_even: [0, 3, 7, 10, 14, 17, 21, 24, 28, 31, 35, 40, 45, 50, 56, 63],
    staff_odd: [0, 4, 7, 11, 14, 18, 21, 25, 28, 32, 36, 40, 45, 51, 57, 63],
    scepter_even: [0, 1, 3, 4, 6, 7, 9, 10, 12, 13, 15, 18, 21, 24, 28, 33],
    scepter_odd: [0, 2, 3, 5, 6, 8, 9, 11, 12, 14, 16, 18, 21, 25, 29, 33],
    dur: [0, 1, 2, 3, 4, 6, 8, 10, 12, 14, 17, 21, 26, 32, 39, 47]
  };

  function esc(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#x27;");
  }

  function fmtNum(v) {
    return Number(v || 0).toLocaleString("zh-CN");
  }

  function fmtPct(v) {
    if (v < 0.001) return (v * 100).toFixed(3) + "%";
    return (v * 100).toFixed(2) + "%";
  }

  function hi(text, q) {
    var safe = esc(text);
    if (!q) return safe;
    var escRe = q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    return safe.replace(new RegExp(escRe, "gi"), function (m) {
      return "<mark>" + m + "</mark>";
    });
  }

  function isSkillCat(cat) {
    return cat === "技能石/卷轴" || cat === "技能卷轴/羊皮纸" || cat === "技能卷轴/羊皮卷";
  }

  function isMiscCat(cat) {
    return cat === "药水/消耗品" || cat === "宠物/材料/门票" || cat === "宝箱/材料/杂物";
  }

  function tagBtn(itemIdx, cls, q, showAncBadge) {
    var it = DATA.items[itemIdx];
    if (!it) return "";
    var finalCls = cls;
    var note = it.en;
    if (cls === "jwl" && !it.jwl) {
      finalCls = "ot";
      note += " · 宝石组杂物(0.1%)";
    } else if (it.anc && it.anc.length) {
      note += " · 远古套装部件";
    }
    var sup = "";
    if (showAncBadge && it.anc) sup += '<span class="drops-sup">套</span>';
    if (showAncBadge && it.g380 && cls !== "g380") sup += '<span class="drops-sup g380">380</span>';
    return (
      '<button type="button" class="dtag ' + finalCls + '" data-item="' + itemIdx +
      '" title="' + esc(note) + '">' + hi(it.zh, q) + sup + "</button>"
    );
  }

  function renderTagList(indices, cls, q, onlyAnc, onlyG380) {
    var list = indices || [];
    if (onlyAnc) list = list.filter(function (i) { return Boolean(DATA.items[i].anc); });
    if (onlyG380) list = list.filter(function (i) { return Boolean(DATA.items[i].g380); });
    if (!list.length) return '<span class="drops-none">-</span>';
    return '<div class="drops-tags">' + list.map(function (i) { return tagBtn(i, cls, q, true); }).join("") + "</div>";
  }

  function catBadges(it) {
    var out = "";
    if (it.sck > 0) out += '<span class="dtag sck static">镶宝' + it.sck + "孔</span>";
    else if (it.jwl) out += '<span class="dtag jwl static">宝石</span>';
    else if (it.cat === "首饰/指环") out += '<span class="dtag jry static">首饰</span>';
    else if (it.cat === "武器") out += '<span class="dtag wp static">武器</span>';
    else if (it.cat === "防具") out += '<span class="dtag ar static">防具</span>';
    else if (it.cat === "盾牌") out += '<span class="dtag sh static">盾牌</span>';
    else if (isSkillCat(it.cat)) out += '<span class="dtag skl static">技能</span>';
    else out += '<span class="dtag ot static">' + esc(it.cat) + "</span>";
    if (it.jg && !it.jwl) out += ' <span class="dtag ot static" title="默认置于 0.1% 宝石组">宝石组</span>';
    if (it.anc) out += ' <span class="dtag anc static">套装</span>';
    if (it.g380) out += ' <span class="dtag g380 static">380级</span>';
    if (it.exc) out += ' <span class="dtag exc static">可卓</span>';
    return out;
  }

  function itemStatsSummary(it) {
    var parts = [];
    if (it.dmg) parts.push("攻 " + it.dmg[0] + "~" + it.dmg[1]);
    if (it.mp) parts.push("魔力 +" + Math.floor(it.mp / 2) + "%");
    if (it.def) parts.push("防 " + it.def);
    if (it.dr) parts.push("防率 " + it.dr);
    if (it.spd) parts.push("攻速 " + it.spd);
    if (it.wspd) parts.push("移速 +" + it.wspd);
    if (it.dur) parts.push("耐久 " + it.dur);
    if (it.sk) parts.push("技能:" + it.sk);
    return parts.join(" · ") || "-";
  }

  function reqText(req) {
    if (!req) return "-";
    var r = [];
    if (req.lv) r.push("Lv." + req.lv);
    if (req.str) r.push("力" + req.str);
    if (req.agi) r.push("敏" + req.agi);
    if (req.vit) r.push("体" + req.vit);
    if (req.ene) r.push("智" + req.ene);
    if (req.cmd) r.push("统" + req.cmd);
    return r.join(" / ") || "-";
  }

  function computeLeveledStats(it, lv) {
    var lines = [];
    var durB = (ENH.dur[lv] || 0);
    if (it.dmg) {
      var dB = ENH.weapon[lv] || 0;
      lines.push(["攻击力", (it.dmg[0] + dB) + " ~ " + (it.dmg[1] + dB)]);
    }
    if (it.mp) {
      var tbl = it.growth === "scepter"
        ? (it.mp % 2 === 0 ? ENH.scepter_even : ENH.scepter_odd)
        : (it.mp % 2 === 0 ? ENH.staff_even : ENH.staff_odd);
      var lbl = it.growth === "scepter" ? "宠物攻击提升" : (it.g === 5 && it.sk ? "诅咒力提升" : "魔法力提升");
      lines.push([lbl, "+" + Math.floor(it.mp / 2 + (tbl[lv] || 0)) + "%"]);
    }
    if (it.def) {
      var defB = it.growth === "shield" ? (ENH.shield_def[lv] || 0) : (ENH.armor[lv] || 0);
      lines.push(["防御力", String(it.def + defB)]);
    }
    if (it.dr) {
      lines.push(["防御成功率", String(it.dr + (ENH.shield_dr[lv] || 0))]);
    }
    if (it.spd) lines.push([it.g === 10 ? "攻击速度加成" : "攻击速度", String(it.spd)]);
    if (it.wspd) lines.push(["移动速度加成", "+" + it.wspd]);
    if (it.dur) lines.push(["耐久度", String(Math.min(255, it.dur + durB))]);
    if (it.w && it.h) lines.push(["占用格数", it.w + " × " + it.h]);
    if (it.sk) lines.push(["附带技能", it.sk]);
    return lines;
  }

  function openItemModal(itemIdx) {
    var it = DATA.items[itemIdx];
    if (!it) return;
    var dlg = document.getElementById("drops-item-dialog");
    var titleEl = document.getElementById("did-title");
    var subEl = document.getElementById("did-sub");
    var bodyEl = document.getElementById("did-body");
    if (!dlg || !bodyEl) return;

    titleEl.textContent = it.zh;
    subEl.innerHTML = esc(it.en) + " · <span class=\"mono\">(" + it.g + "," + it.n + ")</span> · DropLv " + it.dl +
      (it.mdl != null ? " ~ " + it.mdl : "") + " " + catBadges(it);

    var maxLv = it.ml || 0;
    var html = "";

    // Stats + +0~+15 slider
    var baseLines = computeLeveledStats(it, 0);
    if (baseLines.length) {
      html += '<div class="did-section">';
      html += '<div class="did-sec-head"><strong>基础属性</strong>';
      if (maxLv >= 1 && (it.dmg || it.def || it.mp || it.dr)) {
        html += '<label class="did-lv-ctrl">强化预览 <strong id="did-lv-val" class="mono">+0</strong>' +
          '<input id="did-lv-slider" type="range" min="0" max="' + maxLv + '" value="0"></label>';
      }
      html += "</div>";
      html += '<div class="did-stat-grid" id="did-stat-grid"></div>';
      html += "</div>";
    }

    // Requirements & classes
    if (it.req || (it.cls && it.cls.length)) {
      html += '<div class="did-section"><div class="did-sec-head"><strong>穿戴需求与适用职业</strong></div>';
      html += '<div class="did-kv"><span>属性需求</span><strong>' + esc(reqText(it.req)) + "</strong></div>";
      if (it.cls && it.cls.length) {
        html += '<div class="did-kv"><span>适用职业</span><div class="drops-tags">' +
          it.cls.map(function (c) { return '<span class="dtag ar static">' + esc(c) + "</span>"; }).join("") +
          "</div></div>";
      }
      html += "</div>";
    }

    // Ancient sets membership
    if (it.anc && it.anc.length) {
      html += '<div class="did-section"><div class="did-sec-head"><strong>所属远古套装</strong></div>';
      it.anc.forEach(function (sid) {
        var st = setById[sid];
        if (!st) return;
        var pc = st.pieces.filter(function (p) { return p.i === itemIdx; })[0];
        html += '<div class="did-set-box">';
        html += '<div class="did-set-top"><strong class="drops-sky">' + esc(st.zh) + "</strong>" +
          (pc && pc.bonus ? '<span class="dtag anc static">单件 ' + esc(pc.bonus) + "</span>" : "") +
          '<button type="button" class="btn btn-sm did-jump-set" data-set-name="' + esc(st.zh) + '">查看完整套装</button></div>';
        html += '<div class="did-set-preview">' + st.bonuses.slice(0, 4).map(function (b) {
          return "<span>" + (b.full ? "全套" : b.cnt + "件") + ": " + esc(b.text) + "</span>";
        }).join(" · ") + "</div></div>";
      });
      html += "</div>";
    }

    // Option eligibility
    var notes = [];
    if (it.exc) notes.push("支持卓越属性（野外怪物 0.01% 随机池最多 2 条；本服昆顿/金银箱最高 6 条 70%）");
    if (it.sck > 0) notes.push("最多支持 " + it.sck + " 个镶嵌槽（默认未入常规随机池，需手动配置 SocketItem 组）");
    if (it.g380) notes.push("支持 380 级守护宝石额外 PVP 属性（可在「词条与强化属性」页查询）");
    if (it.jwl) notes.push("位于全局 0.1% 宝石掉落组（所有达标等级常规地图）");
    if (it.jg && !it.jwl) notes.push("位于全局 0.1% 宝石掉落组（OpenMU 默认归入 Jewel 组）");
    var xshopHit = DATA.server_overrides && DATA.server_overrides.xshop_items && DATA.server_overrides.xshop_items[it.g + "," + it.n];
    if (xshopHit) {
      var priceTxt = xshopHit.min_price === xshopHit.max_price
        ? fmtNum(xshopHit.min_price)
        : (fmtNum(xshopHit.min_price) + "~" + fmtNum(xshopHit.max_price));
      notes.push("X 店在售：" + xshopHit.zh + "（" + xshopHit.specs + " / " + priceTxt + " 小霸王币）");
    }
    if (notes.length) {
      html += '<div class="did-section"><div class="did-sec-head"><strong>特殊规则</strong></div><ul class="did-notes">' +
        notes.map(function (n) { return "<li>" + esc(n) + "</li>"; }).join("") + "</ul>" +
        (xshopHit ? '<div style="margin-top:8px"><a class="btn btn-sm" href="/settings?q=' + encodeURIComponent(it.zh) + '#xshop">去当前 X 店查看 →</a></div>' : "") +
        "</div>";
    }

    // Drop sources
    html += '<div class="did-section"><div class="did-sec-head"><strong>掉落出处</strong></div>';
    if (it.drp && !it.sck) {
      html += '<div class="did-kv"><span>普通怪Lv段</span><strong class="mono">' + esc(it.nr || "-") + "</strong></div>";
      if (it.m && it.m.length) {
        html += '<div class="did-kv"><span>普通掉落地图</span><div class="drops-tags">' +
          it.m.map(function (mi) { return '<button type="button" class="dtag ar did-jump-map" data-map-num="' + mapByIdx[mi].num + '">' + esc(mapByIdx[mi].zh) + "</button>"; }).join("") +
          "</div></div>";
      }
      if (it.exc && it.er) {
        html += '<div class="did-kv"><span>卓越怪Lv段</span><strong class="mono drops-exc-txt">' + esc(it.er) + "</strong></div>";
        if (it.em && it.em.length) {
          html += '<div class="did-kv"><span>卓越掉落地图</span><div class="drops-tags">' +
            it.em.map(function (mi) { return '<button type="button" class="dtag exc did-jump-map" data-map-num="' + mapByIdx[mi].num + '">' + esc(mapByIdx[mi].zh) + "</button>"; }).join("") +
            "</div></div>";
        }
      }
    } else if (it.jg) {
      html += '<div class="did-kv"><span>获取方式</span><strong>全部符合等级段 (' + esc(it.nr) + ') 的常规地图，0.1% 全局宝石组</strong></div>';
    } else if (it.sck > 0) {
      html += '<div class="did-kv"><span>获取方式</span><strong>默认未加入普通随机掉落池（需服务端配置 SocketItem 组或宝箱/活动）</strong></div>';
    } else {
      html += '<div class="did-kv"><span>获取方式</span><strong>见「宝箱与礼盒」或「全局与专属掉落」</strong></div>';
    }
    html += "</div>";

    bodyEl.innerHTML = html;

    function renderGrid(lv) {
      var grid = document.getElementById("did-stat-grid");
      var lvEl = document.getElementById("did-lv-val");
      if (lvEl) lvEl.textContent = "+" + lv;
      if (!grid) return;
      grid.innerHTML = computeLeveledStats(it, lv).map(function (pair) {
        return '<div class="did-stat"><span>' + esc(pair[0]) + "</span><strong>" + esc(pair[1]) + "</strong></div>";
      }).join("");
    }
    if (baseLines.length) renderGrid(0);

    var slider = document.getElementById("did-lv-slider");
    if (slider) {
      slider.addEventListener("input", function () { renderGrid(parseInt(slider.value, 10) || 0); });
    }
    bodyEl.querySelectorAll(".did-jump-set").forEach(function (b) {
      b.addEventListener("click", function () {
        dlg.close();
        document.getElementById("drops-q").value = b.getAttribute("data-set-name") || "";
        activeLegend = "";
        syncLegendUI();
        switchTab("sets");
      });
    });
    bodyEl.querySelectorAll(".did-jump-map").forEach(function (b) {
      b.addEventListener("click", function () {
        dlg.close();
        document.getElementById("drops-map-filter").value = b.getAttribute("data-map-num") || "";
        switchTab("drop");
      });
    });

    dlg.showModal();
  }

  function syncLegendUI() {
    app.querySelectorAll("#drops-legend .dchip").forEach(function (c) {
      c.classList.toggle("active", c.getAttribute("data-f") === activeLegend);
    });
  }

  function switchTab(tab) {
    if (!TAB_HASHES[tab]) tab = "drop";
    curTab = tab;
    app.querySelectorAll(".drops-tab").forEach(function (b) {
      var on = b.getAttribute("data-tab") === tab;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", on ? "true" : "false");
    });
    if (location.hash !== "#" + tab) {
      history.replaceState(null, "", "#" + tab);
    }
    render();
  }

  function renderDropTab(q, mf, box, countEl) {
    var show = function (k) { return !activeLegend || activeLegend === k; };
    var onlyAnc = activeLegend === "anc";
    var onlyG380 = activeLegend === "g380";

    if (activeLegend === "sck") {
      countEl.textContent = "镶宝装备默认未入随机池";
      box.innerHTML = '<div class="empty">OpenMU 默认设置将 <strong>' + DATA.stats.sockets +
        ' 件镶宝装备</strong> 排除在常规怪物随机掉落池之外。请切换到「<strong>装备图鉴与反查 → 镶宝装备</strong>」查看属性与需求。</div>';
      return;
    }

    var html = "";
    var shownMaps = 0;
    var shownMons = 0;

    for (var mi = 0; mi < DATA.maps.length; mi++) {
      var m = DATA.maps[mi];
      if (mf && String(m.num) !== mf) continue;
      var mapMatch = q && (m.zh + " " + m.en + " " + m.num + " " + m.sp.join(" ")).toLowerCase().indexOf(q) >= 0;

      var mons = [];
      for (var kj = 0; kj < m.mons.length; kj++) {
        var mon = m.mons[kj];
        if (activeLegend === "exc" && !mon.e.length) continue;
        if (activeLegend === "jwl" && !mon.j.length) continue;
        if (activeLegend === "jry" && !mon.n.concat(mon.e).some(function (idx) { return DATA.items[idx].cat === "首饰/指环"; })) continue;
        if (onlyAnc && !mon.n.concat(mon.e).some(function (idx) { return Boolean(DATA.items[idx].anc); })) continue;
        if (onlyG380 && !mon.n.concat(mon.e).some(function (idx) { return Boolean(DATA.items[idx].g380); })) continue;

        if (!q || mapMatch) {
          mons.push(mon);
          continue;
        }
        var hay = (mon.zh + " " + mon.en + " " + mon.id).toLowerCase();
        if (hay.indexOf(q) >= 0) {
          mons.push(mon);
          continue;
        }
        var hitItem = mon.n.concat(mon.e, mon.j).some(function (idx) {
          var it = DATA.items[idx];
          return (it.zh + " " + it.en).toLowerCase().indexOf(q) >= 0;
        });
        if (hitItem) mons.push(mon);
      }

      if (!mons.length) continue;
      shownMaps++;
      shownMons += mons.length;
      var isCol = !q && !mf && !activeLegend && collapsed.has(m.num);

      html += '<section class="drops-map-card">';
      html += '<button type="button" class="drops-map-head" data-map="' + m.num + '" aria-expanded="' + (!isCol) + '">';
      html += '<span class="drops-map-name">[' + m.num + "] " + hi(m.zh, q) + "</span>";
      html += '<span class="drops-map-en">' + hi(m.en, q) + "</span>";
      html += '<span class="badge badge-gray">' + mons.length + " 种怪</span>";
      if (!m.dz) html += '<span class="badge badge-red">不掉金币</span>';
      m.sp.forEach(function (s) {
        html += '<span class="badge badge-amber">专属：' + hi(s, q) + "</span>";
      });
      html += '<span class="drops-map-toggle">' + (isCol ? "▸ 展开" : "▾ 收起") + "</span>";
      html += "</button>";

      if (!isCol) {
        html += '<div class="drops-mon-list">';
        for (var x = 0; x < mons.length; x++) {
          var mn = mons[x];
          var wp = [], ar = [], sh = [], jry = [], skl = [], ot = [];
          for (var ii = 0; ii < mn.n.length; ii++) {
            var idx = mn.n[ii];
            var it = DATA.items[idx];
            if (it.cat === "武器") wp.push(idx);
            else if (it.cat === "防具") ar.push(idx);
            else if (it.cat === "盾牌") sh.push(idx);
            else if (it.cat === "首饰/指环") jry.push(idx);
            else if (isSkillCat(it.cat)) skl.push(idx);
            else ot.push(idx);
          }

          var rows = "";
          if ((show("wp") || onlyAnc || onlyG380) && (!onlyAnc && !onlyG380 || wp.some(function (i) { return onlyAnc ? DATA.items[i].anc : DATA.items[i].g380; })))
            rows += '<span class="dlabel dl-wp">武器 (普通)</span>' + renderTagList(wp, "wp", q, onlyAnc, onlyG380);
          if ((show("ar") || onlyAnc || onlyG380) && (!onlyAnc && !onlyG380 || ar.some(function (i) { return onlyAnc ? DATA.items[i].anc : DATA.items[i].g380; })))
            rows += '<span class="dlabel dl-ar">防具 (普通)</span>' + renderTagList(ar, "ar", q, onlyAnc, onlyG380);
          if ((show("sh") || onlyAnc || onlyG380) && (!onlyAnc && !onlyG380 || sh.some(function (i) { return onlyAnc ? DATA.items[i].anc : DATA.items[i].g380; })))
            rows += '<span class="dlabel dl-sh">盾牌 (普通)</span>' + renderTagList(sh, "sh", q, onlyAnc, onlyG380);
          if ((show("jry") || onlyAnc) && (!onlyAnc || jry.some(function (i) { return DATA.items[i].anc; })))
            rows += '<span class="dlabel dl-jry">首饰/指环</span>' + renderTagList(jry, "jry", q, onlyAnc, false);
          if (show("skl"))
            rows += '<span class="dlabel dl-skl">技能/羊皮纸</span>' + renderTagList(skl, "skl", q, false, false);
          if (show("ot"))
            rows += '<span class="dlabel dl-ot">药水/杂物</span>' + renderTagList(ot, "ot", q, false, false);
          if (show("jwl"))
            rows += '<span class="dlabel dl-jwl">宝石组 0.1%</span>' + renderTagList(mn.j, "jwl", q, false, false);

          if (show("exc") || onlyAnc || onlyG380) {
            var ew = [], ea = [], es = [], ej = [];
            mn.e.forEach(function (idx) {
              var it = DATA.items[idx];
              if (onlyAnc && !it.anc) return;
              if (onlyG380 && !it.g380) return;
              if (it.cat === "武器") ew.push(idx);
              else if (it.cat === "防具") ea.push(idx);
              else if (it.cat === "盾牌") es.push(idx);
              else if (it.cat === "首饰/指环") ej.push(idx);
            });
            var excBody = '<span class="drops-none">-（Lv &lt; 25 或当前筛选无）</span>';
            if (ew.length || ea.length || es.length || ej.length) {
              excBody = '<div class="drops-sub-exc">';
              if (ew.length) excBody += '<div class="drops-sub-line"><span>武器</span>' + ew.map(function (i) { return tagBtn(i, "exc", q, true); }).join("") + "</div>";
              if (ea.length) excBody += '<div class="drops-sub-line"><span>防具</span>' + ea.map(function (i) { return tagBtn(i, "exc", q, true); }).join("") + "</div>";
              if (es.length) excBody += '<div class="drops-sub-line"><span>盾牌</span>' + es.map(function (i) { return tagBtn(i, "exc", q, true); }).join("") + "</div>";
              if (ej.length) excBody += '<div class="drops-sub-line"><span>首饰</span>' + ej.map(function (i) { return tagBtn(i, "exc", q, true); }).join("") + "</div>";
              excBody += "</div>";
            }
            rows += '<span class="dlabel dl-exc">卓越 0.01%</span>' + excBody;
          }

          html += '<article class="drops-mon-card">';
          html += '<div class="drops-mon-top">';
          html += '<span class="drops-mon-name">' + hi(mn.zh, q) + ' <span class="drops-mon-en">(' + hi(mn.en, q) + " #" + mn.id + ")</span></span>";
          html += '<span class="drops-stat">Lv <b>' + mn.lv + "</b></span>";
          html += '<span class="drops-stat">HP <b>' + fmtNum(mn.hp) + "</b></span>";
          html += '<span class="drops-stat">攻 <b>' + mn.dmg[0] + "-" + mn.dmg[1] + "</b></span>";
          html += '<span class="drops-stat">防 <b>' + mn.def + "</b></span>";
          html += '<span class="drops-stat">刷怪 <b>' + mn.qty + "</b></span>";
          html += '<span class="drops-stat">普DropLv <b class="mono">' + esc(mn.nr) + "</b></span>";
          if (mn.er) html += '<span class="drops-stat drops-exc-txt">卓DropLv <b class="mono">' + esc(mn.er) + "</b></span>";
          html += "</div>";
          html += '<div class="drops-grid">' + rows + "</div>";
          html += "</article>";
        }
        html += "</div>";
      }
      html += "</section>";
    }

    countEl.textContent = "显示 " + shownMaps + " 张地图 / " + shownMons + " 条怪物";
    box.innerHTML = html || '<div class="empty">没有匹配的地图、怪物或装备。</div>';

    box.querySelectorAll(".drops-map-head").forEach(function (el) {
      el.addEventListener("click", function () {
        var n = Number(el.getAttribute("data-map"));
        if (collapsed.has(n)) collapsed.delete(n); else collapsed.add(n);
        render();
      });
    });
  }

  function renderSetsTab(q, clsFilter, box, countEl) {
    var sets = DATA.sets.filter(function (s) {
      if (clsFilter && s.cls.indexOf(clsFilter) < 0) return false;
      if (!q) return true;
      var hay = [
        s.zh, s.en, s.series, s.cls.join(" "),
        s.pieces.map(function (p) { return p.zh + " " + p.bonus; }).join(" "),
        s.bonuses.map(function (b) { return b.text; }).join(" ")
      ].join(" ").toLowerCase();
      return hay.indexOf(q) >= 0;
    });

    countEl.textContent = "显示 " + sets.length + " / " + DATA.sets.length + " 套远古套装";

    var html = '<div class="drops-sets-grid">';
    sets.forEach(function (s) {
      var grouped = {};
      var order = [];
      s.bonuses.forEach(function (b) {
        var k = b.full ? "full" : String(b.cnt);
        if (!grouped[k]) { grouped[k] = []; order.push({ k: k, cnt: b.cnt, full: b.full }); }
        grouped[k].push(b.text);
      });

      html += '<article class="drops-set-card">';
      html += '<div class="drops-set-head">';
      html += '<div><h3 class="drops-sky">' + hi(s.zh, q) + '</h3><div class="drops-set-sub">' + hi(s.en, q) +
        (s.series ? " · " + hi(s.series, q) + "系列底子" : "") + " · 共 " + s.pieces.length + " 件</div></div>";
      html += '<div class="drops-tags">' + s.cls.map(function (c) { return '<span class="dtag ar static">' + esc(c) + "</span>"; }).join("") + "</div>";
      html += "</div>";

      html += '<div class="drops-set-label">套装部件（点击查看单件属性与强化）</div>';
      html += '<div class="drops-tags" style="margin-bottom:10px">';
      s.pieces.forEach(function (p) {
        var cls = p.g <= 5 ? "wp" : (p.g === 6 ? "sh" : (p.g === 13 ? "jry" : "anc"));
        if (p.i != null) {
          html += '<button type="button" class="dtag ' + cls + '" data-item="' + p.i + '">' +
            hi(p.zh, q) + (p.bonus ? ' <span class="drops-pc-b">' + esc(p.bonus.replace(" +5/+10", "")) + "</span>" : "") + "</button>";
        } else {
          html += '<span class="dtag anc static">' + hi(p.zh, q) + "</span>";
        }
      });
      html += "</div>";

      html += '<div class="drops-set-label">套装激活属性（穿戴不同部位累计生效）</div>';
      html += '<div class="drops-bonus-list">';
      order.forEach(function (grp) {
        html += '<div class="drops-bonus-row' + (grp.full ? " full" : "") + '">';
        html += '<span class="drops-bonus-k">' + (grp.full ? "全套 " + grp.cnt + "件" : grp.cnt + "件") + "</span>";
        html += '<span class="drops-bonus-v">' + grouped[grp.k].map(function (t) { return hi(t, q); }).join("、") + "</span>";
        html += "</div>";
      });
      html += "</div>";
      html += "</article>";
    });
    html += "</div>";

    // Regular whole armor set bonuses
    if (DATA.options.armor_set_bonus) {
      html += '<section class="card" style="margin-top:16px">';
      html += '<div class="card-head"><h3>普通整套防具奖励规则（同系列头/甲/腿/手/靴）</h3><span class="badge badge-gold">OpenMU 默认</span></div>';
      html += '<div class="table-wrapper"><table><thead><tr><th>穿戴条件</th><th>额外套装属性</th></tr></thead><tbody>';
      DATA.options.armor_set_bonus.forEach(function (r) {
        html += "<tr><th>" + esc(r.cond) + '</th><td class="drops-exc-txt">' + esc(r.effect) + "</td></tr>";
      });
      html += "</tbody></table></div></section>";
    }

    box.innerHTML = sets.length ? html : '<div class="empty">没有匹配的远古套装。</div>';
  }

  function renderItemsTab(q, clsFilter, box, countEl) {
    var fKey = activeLegend || itemQuick;
    var rows = [];
    for (var i = 0; i < DATA.items.length; i++) {
      var it = DATA.items[i];
      if (fKey === "anc" && !it.anc) continue;
      if (fKey === "sck" && !(it.sck > 0)) continue;
      if (fKey === "g380" && !it.g380) continue;
      if (fKey === "jwl" && !it.jwl) continue;
      if (fKey === "jry" && it.cat !== "首饰/指环") continue;
      if (fKey === "wp" && it.cat !== "武器") continue;
      if (fKey === "ar" && it.cat !== "防具") continue;
      if (fKey === "sh" && it.cat !== "盾牌") continue;
      if (fKey === "skl" && !isSkillCat(it.cat)) continue;
      if (fKey === "ot" && !isMiscCat(it.cat)) continue;
      if (fKey === "exc" && !it.exc) continue;
      if (clsFilter && (!it.cls || it.cls.indexOf(clsFilter) < 0)) continue;
      if (q) {
        var qNorm = q.replace(/\//g, ",");
        var mapNames = (it.m || []).concat(it.em || []).map(function (mi) { return mapByIdx[mi].zh; }).join(" ");
        var hay = (it.g + "," + it.n + " " + it.g + "/" + it.n + " " + it.zh + " " + it.en + " " + it.cat + " " + mapNames + " " + (it.sk || "")).toLowerCase();
        if (hay.indexOf(q) < 0 && hay.indexOf(qNorm) < 0) continue;
      }
      rows.push({ idx: i, it: it });
    }

    countEl.textContent = "显示 " + rows.length + " 件物品（点击行查看详情与强化预览）";
    if (!rows.length) {
      box.innerHTML = '<div class="empty">没有匹配的物品。</div>';
      return;
    }

    var html = '<div class="table-wrapper"><table><thead><tr>' +
      "<th>ID</th><th>物品名称</th><th>分类/标签</th><th>基础属性</th><th>穿戴需求</th><th>适用职业</th><th>普通 DropLv / 地图</th><th>卓越 DropLv</th>" +
      "</tr></thead><tbody>";

    var limit = Math.min(rows.length, 300);
    for (var r = 0; r < limit; r++) {
      var it = rows[r].it;
      var nMaps = (it.m || []).slice(0, 4).map(function (mi) { return mapByIdx[mi].zh; }).join("、");
      if ((it.m || []).length > 4) nMaps += " 等" + it.m.length + "图";
      html += '<tr class="drops-row-click" data-item="' + rows[r].idx + '">';
      html += '<td class="mono" data-label="ID">' + it.g + "," + it.n + "</td>";
      html += '<th>' + hi(it.zh, q) + '<div class="drops-cell-sub">' + hi(it.en, q) + "</div></th>";
      html += '<td data-label="分类">' + catBadges(it) + "</td>";
      html += '<td data-label="基础属性">' + esc(itemStatsSummary(it)) + "</td>";
      html += '<td data-label="穿戴需求">' + esc(reqText(it.req)) + "</td>";
      html += '<td data-label="职业">' + esc((it.cls || []).join("/") || "-") + "</td>";
      html += '<td data-label="普通出处"><span class="mono">' + esc(it.nr || "-") + "</span>" +
        (nMaps ? '<div class="drops-cell-sub">' + hi(nMaps, q) + "</div>" : "") + "</td>";
      html += '<td class="mono drops-exc-txt" data-label="卓越Lv段">' + esc(it.er || "-") + "</td>";
      html += "</tr>";
    }
    html += "</tbody></table></div>";
    if (rows.length > limit) {
      html += '<p class="hint" style="margin-top:8px">当前匹配 ' + rows.length + " 件，表格仅展示前 " + limit + " 条；请输入关键词或使用上方分类缩小范围。</p>";
    }
    box.innerHTML = html;
  }

  function renderOptionsTab(q, box, countEl) {
    var opt = DATA.options;
    countEl.textContent = "卓越 / 再生 / 380守护 / 镶宝荧光 / 强化规则";

    var html = '<div class="drops-opt-section">';
    // 1. Excellent
    html += '<section class="card"><div class="card-head"><h3>卓越属性词条（Excellent）</h3><span class="dtag exc static">野外 0.01%（最多2条） · 定制宝箱最多 6 条</span></div>';
    html += '<div class="grid grid-3">';
    opt.excellent.forEach(function (g) {
      html += '<div class="drops-subcard"><h4 class="drops-exc-txt">' + esc(g.group) + '</h4><ul class="drops-opt-list">' +
        g.items.map(function (t) { return "<li>" + hi(t, q) + "</li>"; }).join("") + "</ul></div>";
    });
    html += "</div>";
    var ov = DATA.server_overrides;
    if (ov && ov.exc_distribution && ov.exc_distribution.length) {
      var mx = Math.max.apply(null, ov.exc_distribution.map(function (d) { return d.pct || 0; })) || 1;
      html += '<div class="drops-subcard" style="margin-top:12px"><div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px;margin-bottom:8px">' +
        '<h4 class="drops-amber" style="margin:0">本服定制宝箱卓越概率（昆顿 +1～+5 / 金箱 / 银箱）</h4>' +
        '<a class="btn btn-sm" href="/settings#xshop">查看当前设置与 X 店 →</a></div>' +
        '<div class="exc-dist-list">' +
        ov.exc_distribution.map(function (d) {
          var w = Math.max(2, Math.min(100, (d.pct / mx) * 100));
          return '<div class="exc-dist-row' + (d.count === ov.boxes_exc_max ? " full" : "") + '">' +
            '<span class="exc-dist-k">' + d.count + ' 条卓越</span>' +
            '<div class="exc-dist-bar"><span style="width:' + w.toFixed(1) + '%"></span></div>' +
            '<span class="exc-dist-v mono">' + d.pct.toFixed(2) + '%</span></div>';
        }).join("") +
        '</div><p class="hint" style="margin:8px 0 0">第 1 条 100% 必出，第 2～' + ov.boxes_exc_max + ' 条每条独立追加率 ' +
        Math.round((ov.boxes_exc_chance || 0.7) * 100) + '%（期望平均 ' + (ov.boxes_avg_options || 4.5).toFixed(2) + ' 条）。</p></div>';
    }
    html += "</section>";

    // 2. Enhancement + Luck + Life
    var eh = opt.enhancement;
    html += '<section class="card"><div class="card-head"><h3>常规强化成长（+0 ～ +15）、幸运与追加属性</h3><span class="badge badge-gold">OpenMU 数值</span></div>';
    html += '<div class="grid grid-2" style="margin-bottom:12px">' +
      '<div class="drops-subcard"><h4>幸运属性（+幸运）</h4><p class="muted" style="margin:0">' + esc(eh.luck) + "</p></div>" +
      '<div class="drops-subcard"><h4>生命宝石追加属性（+追加）</h4><p class="muted" style="margin:0">' + esc(eh.life_option) + "</p></div>" +
      "</div>";
    html += '<div class="table-wrapper"><table><thead><tr><th>成长类型</th>' +
      [1, 3, 5, 7, 9, 10, 11, 12, 13, 14, 15].map(function (l) { return "<th>+" + l + "</th>"; }).join("") +
      "</tr></thead><tbody>";
    [
      ["武器攻击 / 防具防御", eh.weapon_dmg],
      ["盾牌防御力", eh.shield_def],
      ["盾牌防御率", eh.shield_dr],
      ["法杖魔力% (偶)", eh.staff_even],
      ["权杖宠物% (偶)", eh.scepter_even],
      ["耐久度加成", eh.dur_bonus]
    ].forEach(function (pair) {
      html += "<tr><th>" + esc(pair[0]) + "</th>" +
        [1, 3, 5, 7, 9, 10, 11, 12, 13, 14, 15].map(function (l) { return '<td class="mono">+' + pair[1][l] + "</td>"; }).join("") +
        "</tr>";
    });
    html += "</tbody></table></div></section>";

    // 3. Guardian Lv380
    html += '<section class="card"><div class="card-head"><h3>追加 380 级装备属性（守护宝石 · 共 ' + DATA.stats.g380 + ' 件支持装备）</h3><span class="dtag g380 static">玛雅合成 · PVP专属</span></div>';
    html += '<div class="grid grid-3">';
    opt.guardian.forEach(function (g) {
      html += '<div class="drops-subcard"><h4 class="drops-orange">' + esc(g.slot) + '</h4><ul class="drops-opt-list">' +
        g.opts.map(function (t) { return "<li>" + hi(t, q) + "</li>"; }).join("") + "</ul></div>";
    });
    html += "</div></section>";

    // 4. Harmony
    html += '<section class="card"><div class="card-head"><h3>再生强化属性（Harmony）</h3><span class="dtag jwl static">精炼塔 · 随机1条</span></div>';
    html += '<div class="grid grid-3">';
    opt.harmony.forEach(function (g) {
      html += '<div class="drops-subcard"><h4 class="drops-amber">' + esc(g.group) + '</h4>' +
        '<div class="table-wrapper" style="max-block-size:none"><table><thead><tr><th>属性</th><th>最低强化</th><th>数值范围</th></tr></thead><tbody>' +
        g.rows.map(function (r) {
          return "<tr><th>" + hi(r.name, q) + '</th><td class="mono">' + esc(r.min_lv) + '</td><td class="mono">' + esc(r.range) + "</td></tr>";
        }).join("") + "</tbody></table></div></div>";
    });
    html += "</div></section>";

    // 5. Socket System
    html += '<section class="card"><div class="card-head"><h3>镶宝荧光系统（Socket · 共 ' + DATA.stats.sockets + ' 件镶宝装备）</h3><span class="dtag sck static">最高 5 孔</span></div>';
    html += '<div class="grid grid-3" style="margin-bottom:14px">' +
      opt.socket_bonus.map(function (b) {
        return '<div class="drops-subcard"><h4 class="drops-blue">' + esc(b.target) + '</h4><ul class="drops-opt-list">' +
          b.opts.map(function (t) { return "<li>" + esc(t) + "</li>"; }).join("") + "</ul></div>";
      }).join("") + "</div>";
    html += '<div class="grid grid-2">';
    opt.socket.forEach(function (g) {
      html += '<div class="drops-subcard"><h4 class="drops-blue">' + esc(g.elem) + '</h4>' +
        '<div class="table-wrapper" style="max-block-size:none"><table><thead><tr><th>荧光属性</th><th>Lv1</th><th>Lv2</th><th>Lv3</th><th>Lv4</th><th>Lv5</th></tr></thead><tbody>' +
        g.rows.map(function (r) {
          return "<tr><th>" + hi(r.name, q) + "</th>" +
            r.lv.map(function (v) { return '<td class="mono">' + esc(v) + "</td>"; }).join("") + "</tr>";
        }).join("") + "</tbody></table></div></div>";
    });
    html += "</div></section>";

    html += "</div>";
    box.innerHTML = html;
  }

  function renderSpecialTab(q, box, countEl) {
    var rows = DATA.specials.filter(function (r) {
      if (!q) return true;
      return (r.scope + " " + r.src_id + " " + r.src_name + " " + r.kind + " " + r.items).toLowerCase().indexOf(q) >= 0;
    });
    countEl.textContent = "显示 " + rows.length + " 条全局/专属掉落组";
    if (!rows.length) { box.innerHTML = '<div class="empty">没有匹配的掉落组。</div>'; return; }
    box.innerHTML =
      '<div class="table-wrapper"><table><thead><tr>' +
      "<th>作用域</th><th>编号</th><th>来源</th><th>概率</th><th>类型</th><th>怪Lv区间</th><th>物品Lv</th><th>内容明细</th>" +
      "</tr></thead><tbody>" +
      rows.map(function (r) {
        return '<tr><td data-label="作用域">' + hi(r.scope, q) +
          '</td><td class="mono" data-label="编号">' + hi(r.src_id, q) +
          "</td><th>" + hi(r.src_name, q) +
          '</th><td class="mono" data-label="概率">' + fmtPct(r.chance) +
          '</td><td data-label="类型">' + esc(r.kind) +
          '</td><td class="mono" data-label="怪Lv">' + (r.min_lv != null ? r.min_lv : "-") + " ~ " + (r.max_lv != null ? r.max_lv : "-") +
          '</td><td class="mono" data-label="物品Lv">' + esc(r.item_lv) +
          '</td><td data-label="明细">' + hi(r.items, q) + "</td></tr>";
      }).join("") + "</tbody></table></div>";
  }

  function renderBoxesTab(q, box, countEl) {
    var rows = DATA.boxes.filter(function (r) {
      if (boxQuick === "custom" && !r.custom) return false;
      if (boxQuick === "xshop" && !r.xshop) return false;
      if (!q) return true;
      return (r.source + " " + r.desc_zh + " " + r.desc_en + " " + r.item_type + " " + r.items).toLowerCase().indexOf(q) >= 0;
    });
    countEl.textContent = "显示 " + rows.length + " / " + DATA.boxes.length + " 个宝箱与礼盒掉落组（含 7 个本服定制 6 卓越宝箱）";
    if (!rows.length) {
      box.innerHTML = '<div class="empty">没有匹配的宝箱或礼盒。<br><button type="button" class="btn btn-sm" id="drops-box-reset" style="margin-top:10px">清空筛选</button></div>';
      var rb = document.getElementById("drops-box-reset");
      if (rb) rb.addEventListener("click", function () {
        boxQuick = "all";
        document.getElementById("drops-q").value = "";
        render();
      });
      return;
    }
    var curName = (DATA.server_overrides && DATA.server_overrides.currency_name) || "小霸王币";
    box.innerHTML =
      '<div class="table-wrapper"><table><thead><tr>' +
      "<th>来源</th><th>宝箱 / 礼盒说明</th><th>概率</th><th>卓越规则</th><th>等级 / 开启</th><th>池内数</th><th>物品明细</th>" +
      "</tr></thead><tbody>" +
      rows.map(function (r) {
        var excRule = r.custom
          ? '<span class="dtag exc static">最多 ' + (r.exc_max || 6) + " 条 / " + Math.round((r.exc_chance || 0.7) * 100) + "%</span>"
          : esc(r.item_type);
        var xshopLine = "";
        if (r.xshop) {
          var pTxt = r.xshop.min_price === r.xshop.max_price ? fmtNum(r.xshop.min_price) : (fmtNum(r.xshop.min_price) + "~" + fmtNum(r.xshop.max_price));
          xshopLine = '<div class="drops-cell-sub"><a href="/settings?q=' + encodeURIComponent(r.xshop.zh) + '#xshop">X店在售：' + esc(r.xshop.zh) + " · " + pTxt + " " + esc(curName) + "</a></div>";
        }
        return '<tr><td data-label="来源">' + esc(r.source) +
          "</td><th>" + hi(r.desc_zh, q) + (r.custom ? ' <span class="badge badge-gold">本服定制</span>' : "") +
          '<div class="drops-cell-sub">' + hi(r.desc_en, q) + "</div>" + xshopLine +
          '</th><td class="mono" data-label="概率">' + fmtPct(r.chance) +
          '</td><td data-label="规则">' + excRule +
          '</td><td class="mono" data-label="等级">' + esc(r.level) +
          '</td><td class="mono" data-label="池内数">' + r.count +
          '</td><td data-label="明细">' + hi(r.items, q) + "</td></tr>";
      }).join("") + "</tbody></table></div>";
  }

  function render() {
    if (!DATA) return;
    var q = (document.getElementById("drops-q").value || "").trim().toLowerCase();
    var mf = document.getElementById("drops-map-filter").value;
    var clsFilter = document.getElementById("drops-class-filter").value;
    var box = document.getElementById("drops-content");
    var countEl = document.getElementById("drops-count");

    var isDrop = curTab === "drop";
    var isSets = curTab === "sets";
    var isItems = curTab === "items";

    document.getElementById("drops-map-filter").style.display = isDrop ? "" : "none";
    document.getElementById("drops-class-filter").style.display = (isSets || isItems) ? "" : "none";
    document.getElementById("drops-expand-all").style.display = isDrop ? "" : "none";
    document.getElementById("drops-collapse-all").style.display = isDrop ? "" : "none";
    document.getElementById("drops-legend").style.display = (isDrop || isItems) ? "flex" : "none";

    var qpb = document.getElementById("drops-quick-pills");
    if (isItems) {
      qpb.style.display = "flex";
      var curF = activeLegend || itemQuick;
      var defs = [
        ["all", "全部 (" + DATA.stats.items + ")"],
        ["anc", "远古套装 (" + DATA.stats.ancient + ")"],
        ["sck", "镶宝装备 (" + DATA.stats.sockets + ")"],
        ["g380", "380级守护 (" + DATA.stats.g380 + ")"],
        ["jwl", "宝石 (" + DATA.stats.jewels + ")"],
        ["jry", "首饰/指环 (" + DATA.stats.jewelry + ")"],
        ["wp", "武器"], ["ar", "防具"], ["sh", "盾牌"], ["skl", "技能/羊皮纸"]
      ];
      qpb.innerHTML = defs.map(function (d) {
        return '<button type="button" class="drops-qpill' + (curF === d[0] ? " active" : "") + '" data-q="' + d[0] + '">' + d[1] + "</button>";
      }).join("");
      qpb.querySelectorAll("button").forEach(function (b) {
        b.addEventListener("click", function () {
          itemQuick = b.getAttribute("data-q");
          activeLegend = "";
          syncLegendUI();
          render();
        });
      });
    } else if (curTab === "boxes") {
      qpb.style.display = "flex";
      var bDefs = [
        ["all", "全部宝箱 (" + DATA.boxes.length + ")"],
        ["custom", "本服定制 6卓越/70% (7)"],
        ["xshop", "X店关联 (昆顿/金银钥匙)"]
      ];
      qpb.innerHTML = bDefs.map(function (d) {
        return '<button type="button" class="drops-qpill' + (boxQuick === d[0] ? " active" : "") + '" data-bq="' + d[0] + '">' + d[1] + "</button>";
      }).join("");
      qpb.querySelectorAll("button").forEach(function (b) {
        b.addEventListener("click", function () {
          boxQuick = b.getAttribute("data-bq");
          render();
        });
      });
    } else {
      qpb.style.display = "none";
    }

    if (curTab === "drop") renderDropTab(q, mf, box, countEl);
    else if (curTab === "sets") renderSetsTab(q, clsFilter, box, countEl);
    else if (curTab === "items") renderItemsTab(q, clsFilter, box, countEl);
    else if (curTab === "options") renderOptionsTab(q, box, countEl);
    else if (curTab === "special") renderSpecialTab(q, box, countEl);
    else if (curTab === "boxes") renderBoxesTab(q, box, countEl);
  }

  function initEvents() {
    app.querySelectorAll(".drops-tab").forEach(function (b) {
      b.addEventListener("click", function () { switchTab(b.getAttribute("data-tab")); });
    });
    app.querySelectorAll("#drops-legend .dchip").forEach(function (c) {
      c.addEventListener("click", function () {
        var f = c.getAttribute("data-f");
        activeLegend = activeLegend === f ? "" : f;
        syncLegendUI();
        render();
      });
    });
    document.getElementById("drops-q").addEventListener("input", function () {
      clearTimeout(searchTimer);
      searchTimer = setTimeout(render, 120);
    });
    document.getElementById("drops-map-filter").addEventListener("change", render);
    document.getElementById("drops-class-filter").addEventListener("change", render);
    document.getElementById("drops-expand-all").addEventListener("click", function () {
      collapsed.clear();
      render();
    });
    document.getElementById("drops-collapse-all").addEventListener("click", function () {
      DATA.maps.forEach(function (m) { collapsed.add(m.num); });
      render();
    });

    // Event delegation for clicking any item tag or table row
    app.addEventListener("click", function (e) {
      var target = e.target.closest("[data-item]");
      if (target && app.contains(target)) {
        var idx = Number(target.getAttribute("data-item"));
        if (!isNaN(idx)) openItemModal(idx);
      }
    });

    // Dialog close & light dismiss fallback
    var dlg = document.getElementById("drops-item-dialog");
    var closeBtn = document.getElementById("did-close");
    if (closeBtn && dlg) closeBtn.addEventListener("click", function () { dlg.close(); });
    if (dlg && !("closedBy" in HTMLDialogElement.prototype)) {
      var downOut = false;
      var outside = function (e) {
        var r = dlg.getBoundingClientRect();
        return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
      };
      dlg.addEventListener("pointerdown", function (e) { downOut = outside(e); });
      dlg.addEventListener("pointerup", function (e) { if (downOut && outside(e)) dlg.close(); });
    }
  }

  function hydrate(data) {
    DATA = data;
    data.sets.forEach(function (s) { setById[s.id] = s; });
    data.maps.forEach(function (m, i) { mapByIdx[i] = m; });
    data.maps.slice(2).forEach(function (m) { collapsed.add(m.num); });

    var st = data.stats;
    document.getElementById("drops-kpis").innerHTML = [
      ["地图 / 刷怪", st.maps + " / " + st.spawns, "gold"],
      ["收录物品", String(st.items), ""],
      ["远古套装", st.sets + " 套 / " + st.ancient + " 件", "drops-sky"],
      ["镶宝 / 380级", st.sockets + " / " + st.g380, "drops-blue"],
      ["宝箱掉落组", String(st.boxes), "amber"]
    ].map(function (k) {
      return '<div class="stat-card"><div class="label">' + k[0] + '</div><div class="value ' + k[2] + '" style="font-size:1.3rem">' + k[1] + "</div></div>";
    }).join("");

    var sel = document.getElementById("drops-map-filter");
    data.maps.forEach(function (m) {
      var o = document.createElement("option");
      o.value = String(m.num);
      o.textContent = "[" + m.num + "] " + m.zh + " (" + m.en + ")";
      sel.appendChild(o);
    });

    var h = (location.hash || "").replace("#", "");
    if (TAB_HASHES[h]) curTab = h;
    app.querySelectorAll(".drops-tab").forEach(function (b) {
      var on = b.getAttribute("data-tab") === curTab;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", on ? "true" : "false");
    });
    render();
  }

  initEvents();
  fetch("/static/drops_data.json", { cache: "force-cache" })
    .then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.json();
    })
    .then(hydrate)
    .catch(function (err) {
      document.getElementById("drops-count").textContent = "载入失败";
      document.getElementById("drops-content").innerHTML =
        '<div class="alert alert-err"><span>掉落与图鉴数据加载失败（' + esc(err && err.message || err) + "），请刷新重试。</span></div>";
    });
})();
