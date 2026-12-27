/* === OpenMU Portal — 当前设置与 X 店商品清单 (/settings) === */
(function () {
  var root = document.getElementById("settings-app");
  if (!root) return;

  var dataEl = document.getElementById("settings-data-json");
  if (!dataEl) return;

  var DATA = null;
  try {
    DATA = JSON.parse(dataEl.textContent || "{}");
  } catch (e) {
    return;
  }

  var curCat = "all";
  var searchTimer = null;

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

  function hi(text, q) {
    var safe = esc(text);
    if (!q) return safe;
    var escRe = q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    return safe.replace(new RegExp(escRe, "gi"), function (m) {
      return "<mark>" + m + "</mark>";
    });
  }

  function matchSpec(pkg, specFilter) {
    if (!specFilter || specFilter === "all") return true;
    var opts = pkg.options || [];
    if (specFilter === "7d") return opts.some(function (o) { return o.dur_sec === 604800; });
    if (specFilter === "30d") return opts.some(function (o) { return o.dur_sec === 2592000; });
    if (specFilter === "255") return opts.some(function (o) { return o.qty === 255; });
    if (specFilter === "multi") return opts.length > 1;
    if (specFilter === "qty") return opts.every(function (o) { return !o.dur_sec; });
    return true;
  }

  function renderTable() {
    var box = document.getElementById("xshop-table-wrap");
    var countEl = document.getElementById("xshop-count");
    if (!box) return;
    var q = (document.getElementById("xshop-q").value || "").trim().toLowerCase();
    var qNorm = q.replace(/,/g, "/");
    var specFilter = document.getElementById("xshop-spec").value || "all";
    var sortMode = document.getElementById("xshop-sort").value || "default";
    var curName = (DATA.currency && DATA.currency.name) || "小霸王币";

    var pkgs = ((DATA.xshop && DATA.xshop.packages) || []).filter(function (p) {
      if (curCat !== "all" && String(p.cat_seq) !== curCat) return false;
      if (!matchSpec(p, specFilter)) return false;
      if (!q) return true;
      var idStr = p.g + "/" + p.n + (p.lv > 0 ? "+" + p.lv : "");
      var hay = [
        p.zh, p.en, p.desc, p.cat_name, idStr,
        p.g + "," + p.n,
        (p.options || []).map(function (o) { return o.spec_label + " " + o.price; }).join(" ")
      ].join(" ").toLowerCase();
      return hay.indexOf(q) >= 0 || hay.indexOf(qNorm) >= 0;
    });

    if (sortMode === "price_asc") {
      pkgs = pkgs.slice().sort(function (a, b) { return (a.min_price || 0) - (b.min_price || 0) || a.seq - b.seq; });
    } else if (sortMode === "price_desc") {
      pkgs = pkgs.slice().sort(function (a, b) { return (b.max_price || 0) - (a.max_price || 0) || a.seq - b.seq; });
    }

    if (countEl) {
      var total = ((DATA.xshop && DATA.xshop.packages) || []).length;
      countEl.textContent = "显示 " + pkgs.length + " / " + total + " 款礼包";
    }

    if (!pkgs.length) {
      box.innerHTML =
        '<div class="empty">没有匹配的 X 店商品。<br><button type="button" class="btn btn-sm" id="xshop-reset-empty" style="margin-top:10px">清空筛选条件</button></div>';
      var resetBtn = document.getElementById("xshop-reset-empty");
      if (resetBtn) resetBtn.addEventListener("click", resetFilters);
      return;
    }

    var html =
      '<div tabindex="0" role="region" aria-labelledby="xshop-cap" class="table-wrapper"><table>' +
      '<caption id="xshop-cap">当前 X 店在售商品清单（统一使用「' + esc(curName) + '」结算，按 X 键打开游戏商城）</caption>' +
      '<thead><tr><th>商品名称 / 编号</th><th>分类</th><th>效果说明</th><th>规格与价格（' + esc(curName) + '）</th><th>备注</th></tr></thead><tbody>';

    pkgs.forEach(function (p) {
      var idStr = p.g + "/" + p.n + (p.lv > 0 ? " +" + p.lv : "");
      var priceHtml = (p.options || []).map(function (o) {
        return '<span class="xshop-tier"><span class="xshop-spec">' + esc(o.spec_label) +
          '</span><strong class="mono">' + fmtNum(o.price) + '</strong></span>';
      }).join("");
      var notes = [];
      if (p.giftable) notes.push('<span class="badge badge-blue">可赠送*</span>');
      if ((p.options || []).some(function (o) { return o.qty === 255; })) notes.push('<span class="badge badge-green">255叠加</span>');
      if ((p.options || []).some(function (o) { return o.dur_sec === 2592000; }) && p.cat_name === "增益Buff") {
        notes.push('<span class="badge badge-gold">直发持久</span>');
      }
      if (p.g === 14 && p.n === 11 && p.lv >= 8 && p.lv <= 10) {
        notes.push('<a class="badge badge-amber" href="/drops#boxes">查掉落池</a>');
      }

      html += "<tr>";
      html += '<th>' + hi(p.zh, q) + '<div class="drops-cell-sub mono">' + esc(idStr) + ' · ' + hi(p.en, q) + "</div></th>";
      html += '<td data-label="分类"><span class="badge badge-gray">' + esc(p.cat_name) + "</span></td>";
      html += '<td data-label="效果说明">' + hi(p.desc || "-", q) + "</td>";
      html += '<td data-label="规格与价格"><div class="xshop-tier-list">' + priceHtml + "</div></td>";
      html += '<td data-label="备注"><div class="actions-cell">' + (notes.join("") || "-") + "</div></td>";
      html += "</tr>";
    });

    html += "</tbody></table></div>";
    box.innerHTML = html;
  }

  function resetFilters() {
    curCat = "all";
    var qEl = document.getElementById("xshop-q");
    var spEl = document.getElementById("xshop-spec");
    var stEl = document.getElementById("xshop-sort");
    if (qEl) qEl.value = "";
    if (spEl) spEl.value = "all";
    if (stEl) stEl.value = "default";
    syncCatTabs();
    renderTable();
  }

  function syncCatTabs() {
    root.querySelectorAll(".xshop-cat-tab").forEach(function (btn) {
      var on = btn.getAttribute("data-cat") === curCat;
      btn.classList.toggle("active", on);
      btn.setAttribute("aria-selected", on ? "true" : "false");
    });
  }

  function init() {
    root.querySelectorAll(".xshop-cat-tab").forEach(function (btn) {
      btn.addEventListener("click", function () {
        curCat = btn.getAttribute("data-cat") || "all";
        syncCatTabs();
        renderTable();
      });
    });

    var qEl = document.getElementById("xshop-q");
    if (qEl) {
      qEl.addEventListener("input", function () {
        clearTimeout(searchTimer);
        searchTimer = setTimeout(renderTable, 100);
      });
    }
    var spEl = document.getElementById("xshop-spec");
    if (spEl) spEl.addEventListener("change", renderTable);
    var stEl = document.getElementById("xshop-sort");
    if (stEl) stEl.addEventListener("change", renderTable);
    var resetBtn = document.getElementById("xshop-reset");
    if (resetBtn) resetBtn.addEventListener("click", resetFilters);

    // Support deep link e.g. /settings?q=昆顿#xshop
    var params = new URLSearchParams(location.search);
    var initQ = params.get("q");
    if (initQ && qEl) qEl.value = initQ;

    renderTable();
  }

  init();
})();
