/* === Toast Notification === */
function showToast(msg, isError) {
  var region = document.getElementById("toast-region");
  if (!region) {
    region = document.createElement("div");
    region.id = "toast-region";
    region.className = "toast-region";
    region.setAttribute("aria-live", "polite");
    document.body.appendChild(region);
  }
  var el = document.createElement("div");
  el.className = "toast" + (isError ? " err" : "");
  el.textContent = msg;
  region.appendChild(el);
  setTimeout(function () {
    el.remove();
  }, 2600);
}

/* === Copy & Download === */
function copyText(targetId, btn) {
  var el = document.getElementById(targetId);
  if (!el) return;
  var text = el.value !== undefined ? el.value : el.textContent;
  var orig = btn ? btn.textContent : "";
  var done = function () {
    showToast("已复制到剪贴板");
    if (btn) {
      btn.textContent = "已复制";
      setTimeout(function () { btn.textContent = orig; }, 1500);
    }
  };
  if (navigator.clipboard && window.isSecureContext) {
    navigator.clipboard.writeText(text).then(done).catch(function () {
      fallbackCopy(text, done);
    });
  } else {
    fallbackCopy(text, done);
  }
}

function copyLiteral(text) {
  if (navigator.clipboard && window.isSecureContext) {
    navigator.clipboard.writeText(text).then(function () {
      showToast("已复制：" + text);
    }).catch(function () {
      fallbackCopy(text, function () { showToast("已复制：" + text); });
    });
  } else {
    fallbackCopy(text, function () { showToast("已复制：" + text); });
  }
}

function fallbackCopy(text, cb) {
  var temp = document.createElement("textarea");
  temp.value = text;
  document.body.appendChild(temp);
  temp.select();
  try { document.execCommand("copy"); } catch (e) {}
  document.body.removeChild(temp);
  if (cb) cb();
}

function downloadText(targetId, filename) {
  var el = document.getElementById(targetId);
  if (!el) return;
  var text = el.value !== undefined ? el.value : el.textContent;
  var blob = new Blob([text], { type: "text/plain;charset=utf-8" });
  var url = URL.createObjectURL(blob);
  var a = document.createElement("a");
  a.href = url;
  a.download = filename || "redeem-codes.txt";
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
  showToast("已开始下载 " + (filename || "redeem-codes.txt"));
}

/* === Captcha Refresh === */
function refreshCaptcha(imgId, inputId) {
  fetch("/captcha.json", { cache: "no-store" })
    .then(function (r) { return r.json(); })
    .then(function (data) {
      var img = document.getElementById(imgId);
      var hid = document.getElementById(inputId);
      if (img && data.svg_data_uri) img.src = data.svg_data_uri;
      if (hid && data.id) hid.value = data.id;
    })
    .catch(function () {
      showToast("刷新验证码失败，请重试", true);
    });
}

/* === Native <dialog> Confirmation Helper === */
(function () {
  var pendingForm = null;
  var expectedMatch = "";
  var dialog = null;

  function ensureDialog() {
    if (dialog) return dialog;
    dialog = document.getElementById("confirm-dialog");
    if (!dialog) return null;
    var matchInput = document.getElementById("confirm-match-input");
    var okBtn = document.getElementById("confirm-ok-btn");
    if (matchInput && okBtn) {
      matchInput.addEventListener("input", function () {
        okBtn.disabled = expectedMatch !== "" && matchInput.value.trim() !== expectedMatch;
      });
    }
    dialog.addEventListener("close", function () {
      var result = dialog.returnValue;
      dialog.returnValue = "";
      var wrap = document.getElementById("confirm-match-wrap");
      if (wrap) wrap.style.display = "none";
      if (matchInput) matchInput.value = "";
      if (okBtn) okBtn.disabled = false;
      var matched = expectedMatch;
      expectedMatch = "";
      if (result === "confirm" && pendingForm) {
        var f = pendingForm;
        pendingForm = null;
        if (matched !== "") {
          var hid = f.querySelector('input[name="confirm_name"]');
          if (hid) hid.value = matched;
        }
        f.dataset.confirmed = "1";
        f.submit();
      } else {
        pendingForm = null;
      }
    });
    // Light-dismiss fallback for browsers without <dialog closedby>
    if (!("closedBy" in HTMLDialogElement.prototype)) {
      var pressedOutside = false;
      var outside = function (e) {
        var r = dialog.getBoundingClientRect();
        return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
      };
      dialog.addEventListener("pointerdown", function (e) { pressedOutside = outside(e); });
      dialog.addEventListener("pointerup", function (e) {
        if (pressedOutside && outside(e)) dialog.close();
      });
    }
    return dialog;
  }

  document.addEventListener("submit", function (e) {
    if (e.defaultPrevented) return;
    var form = e.target;
    if (!(form instanceof HTMLFormElement)) return;
    if (!form.dataset.confirm || form.dataset.confirmed === "1") return;
    var dlg = ensureDialog();
    if (!dlg) return;
    e.preventDefault();
    pendingForm = form;
    var titleEl = document.getElementById("confirm-title");
    var bodyEl = document.getElementById("confirm-body");
    var okBtn = document.getElementById("confirm-ok-btn");
    var wrap = document.getElementById("confirm-match-wrap");
    var label = document.getElementById("confirm-match-label");
    var input = document.getElementById("confirm-match-input");
    if (titleEl) titleEl.textContent = form.dataset.confirmTitle || "请确认操作";
    if (bodyEl) bodyEl.textContent = form.dataset.confirm;
    if (okBtn) okBtn.textContent = form.dataset.confirmLabel || "确认执行";
    expectedMatch = form.dataset.confirmMatch || "";
    if (expectedMatch && wrap && input && okBtn) {
      wrap.style.display = "block";
      if (label) label.textContent = "请输入「" + expectedMatch + "」以确认此操作";
      input.value = "";
      okBtn.disabled = true;
    } else if (wrap && okBtn) {
      wrap.style.display = "none";
      okBtn.disabled = false;
    }
    dlg.showModal();
    if (expectedMatch && input) {
      setTimeout(function () { input.focus(); }, 30);
    }
  });
})();

/* === Bulk Selection for /admin/codes & /admin/accounts === */
function toggleSelectAllCodes(master) {
  var boxes = document.querySelectorAll(".code-row-check");
  boxes.forEach(function (cb) { cb.checked = master.checked; });
  updateBulkCount();
}

function updateBulkCount() {
  var boxes = document.querySelectorAll(".code-row-check:checked");
  var countEl = document.getElementById("bulk-selected-count");
  if (countEl) countEl.textContent = String(boxes.length);
}

function prepareBulkIds(form, actionInputId) {
  var checked = Array.prototype.slice.call(document.querySelectorAll(".code-row-check:checked"));
  if (checked.length === 0) {
    showToast("请先勾选至少一项", true);
    return false;
  }
  var idsInput = form.querySelector('input[name="ids"]');
  if (idsInput) {
    idsInput.value = checked.map(function (c) { return c.value; }).join(",");
  }
  if (actionInputId) {
    var act = form.querySelector('input[name="action"]');
    if (act) act.value = actionInputId;
  }
  return true;
}

/* === Admin Mobile Sidebar === */
function toggleAdminSidebar() {
  var sb = document.getElementById("admin-sidebar");
  if (sb) sb.classList.toggle("open");
}

/* === Post-interaction ARIA Validation Sync (Modern Web Guidance) === */
(function () {
  var linkError = function (el, shown) {
    var errorId = el.dataset && el.dataset.error;
    if (!errorId) return;
    var ids = (el.getAttribute("aria-describedby") || "").split(/\s+/).filter(function (id) {
      return id && id !== errorId;
    });
    if (shown) ids.push(errorId);
    if (ids.length) el.setAttribute("aria-describedby", ids.join(" "));
    else el.removeAttribute("aria-describedby");
  };

  var announcer = null;
  var announceTimer = null;
  var flagged = new WeakSet();
  var dirty = new WeakMap();
  var supportsUserInvalid = typeof CSS !== "undefined" && CSS.supports && CSS.supports("selector(:user-invalid)");

  function ensureAnnouncer() {
    if (announcer) return announcer;
    announcer = document.createElement("div");
    announcer.setAttribute("aria-live", "polite");
    announcer.className = "visually-hidden";
    document.body.appendChild(announcer);
    return announcer;
  }

  function announceError(el) {
    var err = el.dataset && document.getElementById(el.dataset.error);
    if (!err) return;
    var live = ensureAnnouncer();
    clearTimeout(announceTimer);
    live.textContent = "";
    announceTimer = setTimeout(function () {
      live.textContent = err.textContent.replace(/\s+/g, " ").trim();
    }, 350);
  }

  function syncAria(el, announce) {
    if (!el || !el.matches || !el.matches("input, select, textarea")) return;
    var invalid = supportsUserInvalid
      ? el.matches(":user-invalid")
      : (dirty.get(el) && dirty.get(el).blurred && !el.validity.valid);
    if (!supportsUserInvalid && dirty.get(el) && dirty.get(el).blurred) {
      el.classList.toggle("user-invalid-fallback", !el.validity.valid);
      el.classList.toggle("user-valid-fallback", el.validity.valid);
    }
    if (invalid) {
      if (announce && !flagged.has(el)) announceError(el);
      el.setAttribute("aria-invalid", "true");
      linkError(el, true);
      flagged.add(el);
    } else if (flagged.has(el) || el.getAttribute("aria-invalid") !== "true") {
      el.setAttribute("aria-invalid", "false");
      linkError(el, false);
      flagged.delete(el);
    }
  }

  document.addEventListener("DOMContentLoaded", function () {
    document.querySelectorAll("input, select, textarea").forEach(function (el) {
      if (el.type !== "hidden" && !el.hasAttribute("aria-invalid")) {
        el.setAttribute("aria-invalid", "false");
      }
    });
  });

  document.addEventListener("input", function (e) {
    if (!supportsUserInvalid && e.target.checkValidity) {
      var st = dirty.get(e.target) || { interacted: false, blurred: false };
      st.interacted = true;
      dirty.set(e.target, st);
    }
    syncAria(e.target, false);
  });

  document.addEventListener("blur", function (e) {
    if (!supportsUserInvalid && e.target.checkValidity) {
      var st = dirty.get(e.target) || { interacted: false, blurred: false };
      st.blurred = true;
      dirty.set(e.target, st);
    }
    syncAria(e.target, true);
  }, true);

  document.addEventListener("change", function (e) {
    syncAria(e.target, true);
  }, true);

  document.addEventListener("invalid", function (e) {
    if (!supportsUserInvalid) {
      dirty.set(e.target, { interacted: true, blurred: true });
    }
    syncAria(e.target, false);
  }, true);
})();


/* === Live Event Countdown Ticker === */
(function () {
  function fmtCountdown(sec) {
    if (sec <= 0) return "即将开始";
    var d = Math.floor(sec / 86400);
    var h = Math.floor((sec % 86400) / 3600);
    var m = Math.floor((sec % 3600) / 60);
    var s = sec % 60;
    if (d > 0) return d + "天 " + h + "时 " + m + "分";
    if (h > 0) return h + "时 " + m + "分 " + s + "秒";
    return m + "分 " + s + "秒";
  }

  function tickCountdowns() {
    if (document.hidden) return;
    var nodes = document.querySelectorAll("[data-countdown-utc]");
    if (!nodes.length) return;
    var nowMs = Date.now();
    nodes.forEach(function (el) {
      var ts = Date.parse(el.getAttribute("data-countdown-utc") || "");
      if (isNaN(ts)) return;
      var sec = Math.floor((ts - nowMs) / 1000);
      el.textContent = fmtCountdown(sec);
    });
  }

  document.addEventListener("DOMContentLoaded", function () {
    if (document.querySelector("[data-countdown-utc]")) {
      tickCountdowns();
      setInterval(tickCountdowns, 1000);
    }
  });
})();

/* === HTML Escape Helper === */
function escHtml(str) {
  return String(str == null ? "" : str)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#x27;");
}

/* === Player Batch Preview & Confirm Redeem Workbench === */
(function () {
  var lastPreview = null;

  function statusBadge(status, label) {
    var cls = "badge-gray";
    if (status === "valid" || status === "succeeded") cls = "badge-green";
    else if (status === "already_used_by_me" || status === "exhausted" || status === "uncertain") cls = "badge-amber";
    else if (status === "not_found" || status === "disabled" || status === "expired" || status === "failed" || status === "error") cls = "badge-red";
    return '<span class="badge ' + cls + '">' + escHtml(label || status) + "</span>";
  }

  function renderPreview(data) {
    lastPreview = data;
    var panel = document.getElementById("redeem-preview-panel");
    var tgtPanel = document.getElementById("redeem-target-panel");
    var confirmBar = document.getElementById("redeem-confirm-bar");
    var confirmBtn = document.getElementById("redeem-confirm-btn");
    var resPanel = document.getElementById("redeem-result-panel");
    if (!panel) return;
    if (resPanel) resPanel.style.display = "none";

    if (!data.ok) {
      panel.style.display = "block";
      panel.innerHTML = '<div class="alert alert-err"><span>' + escHtml(data.message || "校验失败") + "</span></div>";
      if (tgtPanel) tgtPanel.style.display = "none";
      if (confirmBar) confirmBar.style.display = "none";
      return;
    }

    var html = "";
    if (data.duplicate_codes && data.duplicate_codes.length) {
      html += '<div class="alert alert-info"><span>已自动忽略重复输入的兑换码：' + escHtml(data.duplicate_codes.join("、")) + "</span></div>";
    }
    html += '<div class="preview-code-list">';
    (data.items || []).forEach(function (it) {
      var cardCls = it.status === "valid" ? "preview-code-card valid" : "preview-code-card invalid";
      html += '<div class="' + cardCls + '">';
      html += '<div class="preview-code-head"><strong class="mono">' + escHtml(it.code) + "</strong>" + statusBadge(it.status, it.status_label_zh) + "</div>";
      html += '<div class="preview-code-msg">' + escHtml(it.message) + "</div>";
      if (it.note) html += '<div class="hint">批次备注：' + escHtml(it.note) + "</div>";
      if (it.rewards && it.rewards.length) {
        html += '<ul class="preview-reward-list">';
        it.rewards.forEach(function (r) {
          var fp = r.footprint ? ' <span class="badge badge-gray">' + escHtml(r.footprint) + "格</span>" : "";
          html += "<li><strong>" + escHtml(r.label_zh) + "</strong> · " + escHtml(r.detail_zh) + fp + "</li>";
        });
        html += "</ul>";
      }
      html += "</div>";
    });
    html += "</div>";

    panel.style.display = "block";
    panel.innerHTML = html;

    if (data.valid_count <= 0) {
      if (tgtPanel) tgtPanel.style.display = "none";
      if (confirmBar) confirmBar.style.display = "none";
      return;
    }

    if (data.needs_delivery_target && tgtPanel) {
      var th = "<h3>选择游戏内物品 / 金币发放目标</h3>";
      if (!data.pg_available) {
        th += '<div class="alert alert-err"><span>服务器未启用数据库直连，暂无法发放游戏内物品或金币。</span></div>';
      } else {
        if (data.account_online === true) {
          th += '<div class="alert alert-err"><span>检测到您的游戏账号当前在线！请先退出游戏角色后再点击确认兑换（离线前不会扣除任何兑换码）。</span></div>';
        }
        if (!data.vault_allowed && data.vault_block_reason) {
          th += '<div class="alert alert-info"><span>' + escHtml(data.vault_block_reason) + "</span></div>";
        }
        var vaultDisabled = data.vault_allowed ? "" : " disabled";
        var vaultChecked = data.vault_allowed ? " checked" : "";
        var charChecked = data.vault_allowed ? "" : " checked";
        var chars = data.characters || [];
        var charOptions = chars.map(function (c) {
          return '<option value="' + escHtml(c.id) + '" data-name="' + escHtml(c.name) + '">' + escHtml(c.name) + " (" + escHtml(c.class_zh) + " · Lv." + c.level + " · " + c.resets + "转)</option>";
        }).join("");

        th += '<div class="grid grid-2" style="gap:10px;margin-top:8px">';
        th += '<label class="target-option' + (data.vault_allowed ? "" : " disabled") + '"><input type="radio" name="rdm_target" value="vault"' + vaultChecked + vaultDisabled + '><div><strong>公共仓库（全角色共享）</strong><div class="hint">自动 2D 网格碰撞检测，无空位不吞码</div></div></label>';
        th += '<label class="target-option"><input type="radio" name="rdm_target" value="character"' + charChecked + '><div><strong>指定角色背包</strong><div class="hint">发放至选定角色背包（自动忽略装备栏）</div></div></label>';
        th += "</div>";
        th += '<div id="redeem-char-select-wrap" class="field" style="margin-top:10px;' + (data.vault_allowed ? "display:none" : "") + '">';
        th += '<label for="redeem-char-select">选择接收角色</label>';
        if (chars.length === 0) {
          th += '<div class="alert alert-err"><span>当前账号下暂无角色，无法发放到角色背包。</span></div>';
        } else {
          th += '<select id="redeem-char-select">' + charOptions + "</select>";
        }
        th += "</div>";
      }
      tgtPanel.style.display = "block";
      tgtPanel.innerHTML = th;

      tgtPanel.querySelectorAll('input[name="rdm_target"]').forEach(function (radio) {
        radio.addEventListener("change", function () {
          var wrap = document.getElementById("redeem-char-select-wrap");
          if (wrap) wrap.style.display = radio.value === "character" && radio.checked ? "block" : "none";
        });
      });
    } else if (tgtPanel) {
      tgtPanel.style.display = "none";
    }

    if (confirmBar && confirmBtn) {
      confirmBar.style.display = "block";
      confirmBtn.disabled = !!(data.needs_delivery_target && (!data.pg_available || data.account_online === true));
      confirmBtn.textContent = "确认兑换全部 " + data.valid_count + " 个有效兑换码";
    }
  }

  function renderConfirmResult(data) {
    var resPanel = document.getElementById("redeem-result-panel");
    var confirmBar = document.getElementById("redeem-confirm-bar");
    if (!resPanel) return;
    if (confirmBar) confirmBar.style.display = "none";

    var cls = data.ok ? "alert-ok" : (data.succeeded_count > 0 ? "alert-info" : "alert-err");
    var html = '<div class="alert ' + cls + '"><span>' + escHtml(data.message) + "</span></div>";
    if (data.results && data.results.length) {
      html += '<div class="table-wrapper"><table><thead><tr><th>兑换码</th><th>状态</th><th>奖励内容</th><th>发放目标</th><th>说明</th></tr></thead><tbody>';
      data.results.forEach(function (r) {
        html += '<tr><th class="mono">' + escHtml(r.code) + "</th><td>" + statusBadge(r.status, r.ok ? "已发放" : r.status) + "</td><td>" + escHtml(r.summary_zh || "-") + "</td><td>" + escHtml(r.delivery_target || "-") + "</td><td>" + escHtml(r.message) + "</td></tr>";
      });
      html += "</tbody></table></div>";
    }
    resPanel.style.display = "block";
    resPanel.innerHTML = html;
  }

  document.addEventListener("DOMContentLoaded", function () {
    var wb = document.getElementById("redeem-workbench");
    if (!wb) return;
    var csrf = wb.getAttribute("data-csrf") || "";
    var input = document.getElementById("redeem-codes-input");
    var previewBtn = document.getElementById("redeem-preview-btn");
    var clearBtn = document.getElementById("redeem-clear-btn");
    var confirmBtn = document.getElementById("redeem-confirm-btn");

    if (clearBtn) {
      clearBtn.addEventListener("click", function () {
        if (input) input.value = "";
        lastPreview = null;
        ["redeem-preview-panel", "redeem-target-panel", "redeem-confirm-bar", "redeem-result-panel"].forEach(function (id) {
          var el = document.getElementById(id);
          if (el) el.style.display = "none";
        });
      });
    }

    if (previewBtn) {
      previewBtn.addEventListener("click", function () {
        var raw = input ? input.value.trim() : "";
        if (!raw) {
          showToast("请先输入至少 1 个兑换码", true);
          return;
        }
        previewBtn.disabled = true;
        fetch("/api/redeem/preview", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ csrf: csrf, codes_raw: raw })
        })
          .then(function (r) { return r.json(); })
          .then(renderPreview)
          .catch(function () { showToast("校验请求失败，请检查网络后重试", true); })
          .finally(function () { previewBtn.disabled = false; });
      });
    }

    if (confirmBtn) {
      confirmBtn.addEventListener("click", function () {
        if (!lastPreview) return;
        var validCodes = (lastPreview.items || []).filter(function (i) { return i.status === "valid"; }).map(function (i) { return i.code; });
        if (!validCodes.length) {
          showToast("没有可兑换的有效码", true);
          return;
        }
        var targetKind = "";
        var charId = null;
        var charName = null;
        if (lastPreview.needs_delivery_target) {
          var sel = document.querySelector('input[name="rdm_target"]:checked');
          targetKind = sel ? sel.value : "vault";
          if (targetKind === "character") {
            var charSel = document.getElementById("redeem-char-select");
            if (!charSel || !charSel.value) {
              showToast("请选择要接收物品的角色", true);
              return;
            }
            charId = charSel.value;
            charName = charSel.options[charSel.selectedIndex].getAttribute("data-name") || "";
          }
        }
        confirmBtn.disabled = true;
        confirmBtn.textContent = "正在发放，请勿重复点击...";
        fetch("/api/redeem/confirm", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            csrf: csrf,
            codes: validCodes,
            target_kind: targetKind,
            character_id: charId,
            character_name: charName
          })
        })
          .then(function (r) { return r.json(); })
          .then(renderConfirmResult)
          .catch(function () { showToast("兑换确认请求失败，请稍后到个人中心核对记录", true); })
          .finally(function () { confirmBtn.disabled = false; });
      });
    }
  });
})();

/* === Character Workbench: Batch Add-Stats & Interactive Stat Simulator === */
function recalcBatchAdd() {
  var form = document.getElementById("batch-add-form");
  if (!form) return;
  var avail = parseInt(form.getAttribute("data-available") || "0", 10) || 0;
  var inputs = form.querySelectorAll(".batch-add-input");
  var sum = 0;
  inputs.forEach(function (inp) {
    var v = Math.max(0, parseInt(inp.value || "0", 10) || 0);
    sum += v;
  });
  var sumEl = document.getElementById("batch-planned-sum");
  var remEl = document.getElementById("batch-remain-pts");
  var subBtn = document.getElementById("batch-add-submit");
  var rem = avail - sum;
  if (sumEl) sumEl.textContent = String(sum);
  if (remEl) {
    remEl.textContent = String(rem);
    remEl.style.color = rem < 0 ? "var(--red)" : "";
  }
  if (subBtn) subBtn.disabled = sum <= 0 || rem < 0;
}

function bumpBatchStat(inputId, delta) {
  var form = document.getElementById("batch-add-form");
  var inp = document.getElementById(inputId);
  if (!form || !inp) return;
  var avail = parseInt(form.getAttribute("data-available") || "0", 10) || 0;
  var curSum = 0;
  form.querySelectorAll(".batch-add-input").forEach(function (el) {
    curSum += Math.max(0, parseInt(el.value || "0", 10) || 0);
  });
  var canAdd = Math.max(0, avail - curSum);
  var add = Math.min(delta, canAdd);
  var cur = Math.max(0, parseInt(inp.value || "0", 10) || 0);
  inp.value = String(cur + add);
  recalcBatchAdd();
}

function fillBatchStat(inputId) {
  bumpBatchStat(inputId, 1000000);
}

function loadPresetToSim(s, a, v, e, c) {
  var set = function (id, val) {
    var el = document.getElementById(id);
    if (el) el.value = String(val);
  };
  set("sim_str", s);
  set("sim_agi", a);
  set("sim_vit", v);
  set("sim_ene", e);
  set("sim_cmd", c);
  if (typeof window.__recalcStatSim === "function") window.__recalcStatSim();
  var card = document.getElementById("stat-simulator-card");
  if (card) card.scrollIntoView({ behavior: "smooth", block: "start" });
}

(function () {
  document.addEventListener("DOMContentLoaded", function () {
    var batchForm = document.getElementById("batch-add-form");
    if (batchForm) {
      batchForm.querySelectorAll(".batch-add-input").forEach(function (el) {
        el.addEventListener("input", recalcBatchAdd);
      });
      recalcBatchAdd();
    }

    var dataEl = document.getElementById("stat-sim-data");
    if (!dataEl) return;
    var simData;
    try { simData = JSON.parse(dataEl.textContent || "{}"); } catch (e) { return; }
    var meta = simData.class_meta || {};
    var cur = simData.current || {};
    var reqs = simData.equipped_reqs || [];
    var pool = simData.total_pool || 0;

    function getVal(id, fallback) {
      var el = document.getElementById(id);
      if (!el) return fallback;
      var n = parseInt(el.value || String(fallback), 10);
      return isNaN(n) ? fallback : n;
    }

    function recalcSim() {
      var s = Math.max(meta.base_strength || 0, getVal("sim_str", cur.strength || 0));
      var a = Math.max(meta.base_agility || 0, getVal("sim_agi", cur.agility || 0));
      var v = Math.max(meta.base_vitality || 0, getVal("sim_vit", cur.vitality || 0));
      var e = Math.max(meta.base_energy || 0, getVal("sim_ene", cur.energy || 0));
      var c = meta.leadership_increasable
        ? Math.max(meta.base_leadership || 0, getVal("sim_cmd", cur.leadership || 0))
        : (meta.base_leadership || 0);

      var used = (s - (meta.base_strength || 0))
        + (a - (meta.base_agility || 0))
        + (v - (meta.base_vitality || 0))
        + (e - (meta.base_energy || 0))
        + (meta.leadership_increasable ? (c - (meta.base_leadership || 0)) : 0);
      var rem = pool - used;
      var remEl = document.getElementById("sim-pool-remain");
      if (remEl) {
        remEl.textContent = String(rem);
        remEl.style.color = rem < 0 ? "var(--red)" : "var(--green)";
      }

      var setH = function (id, val) {
        var el = document.getElementById(id);
        if (el) el.value = String(val);
      };
      setH("preset_h_str", s);
      setH("preset_h_agi", a);
      setH("preset_h_vit", v);
      setH("preset_h_ene", e);
      setH("preset_h_cmd", c);

      // Compute derived stats using OpenMU relationships + consts (with MU S6 fallback)
      var inputs = {
        level: cur.level || 1,
        master_level: cur.master_level || 0,
        str: s,
        agi: a,
        vit: v,
        ene: e,
        cmd: c
      };
      var totals = {};
      (meta.base_consts || []).forEach(function (bc) {
        totals[bc.key] = (totals[bc.key] || 0) + bc.value;
      });
      var hasRel = (meta.relationships || []).length > 0;
      (meta.relationships || []).forEach(function (rel) {
        var iv = inputs[rel.input_key];
        if (iv === undefined) return;
        var contrib = rel.operator === "Add" ? (iv + rel.operand) : (iv * rel.operand);
        totals[rel.target_key] = (totals[rel.target_key] || 0) + contrib;
      });

      var hp = Math.round(hasRel && totals.hp ? totals.hp : (100 + (cur.level || 1) * 2 + v * 3));
      var mp = Math.round(hasRel && totals.mp ? totals.mp : (30 + (cur.level || 1) + e * 2));
      var sd = Math.round(hasRel && totals.sd ? totals.sd : ((s + a + v + e + c) * 1.2 + (cur.level || 1) * 2));
      var ag = Math.round(hasRel && totals.ag ? totals.ag : (s * 0.2 + a * 0.3 + v * 0.3 + e * 0.5));
      var minPhys = Math.round(totals.min_dmg || (s / 6));
      var maxPhys = Math.round(totals.max_dmg || (s / 4));
      var maxWiz = Math.round(totals.max_wiz || (e / 4));
      var defBase = Math.round(totals.def || (a / 3));
      var aspd = Math.round(totals.atk_speed || (a / 15));

      var setText = function (id, txt) {
        var el = document.getElementById(id);
        if (el) el.textContent = txt;
      };
      setText("sim-hp", hp.toLocaleString());
      setText("sim-mp", mp.toLocaleString());
      setText("sim-sd", sd.toLocaleString());
      setText("sim-ag", ag.toLocaleString());
      setText("sim-atk", minPhys + "~" + maxPhys + " / 魔 " + maxWiz);
      setText("sim-def", defBase + " / 攻速 " + aspd);

      // A1: Real-time equipped gear requirement check
      var warnBox = document.getElementById("sim-gear-warnings");
      if (warnBox) {
        var conflicts = [];
        reqs.forEach(function (r) {
          var miss = [];
          if (r.req_strength > 0 && s < r.req_strength) miss.push("力量需 " + r.req_strength + "（差 " + (r.req_strength - s) + "）");
          if (r.req_agility > 0 && a < r.req_agility) miss.push("敏捷需 " + r.req_agility + "（差 " + (r.req_agility - a) + "）");
          if (r.req_vitality > 0 && v < r.req_vitality) miss.push("体力需 " + r.req_vitality + "（差 " + (r.req_vitality - v) + "）");
          if (r.req_energy > 0 && e < r.req_energy) miss.push("智力需 " + r.req_energy + "（差 " + (r.req_energy - e) + "）");
          if (r.req_leadership > 0 && c < r.req_leadership) miss.push("统率需 " + r.req_leadership + "（差 " + (r.req_leadership - c) + "）");
          if (miss.length) conflicts.push({ name: r.item_name_zh, miss: miss.join("、") });
        });
        if (conflicts.length) {
          var h = '<div class="alert alert-err"><div><strong>穿戴装备需求预警（' + conflicts.length + ' 件未满足）：</strong><ul class="gear-warn-list">';
          conflicts.forEach(function (cf) {
            h += "<li><strong>" + escHtml(cf.name) + "</strong>：" + escHtml(cf.miss) + "</li>";
          });
          h += "</ul></div></div>";
          warnBox.innerHTML = h;
        } else if (reqs.length) {
          warnBox.innerHTML = '<div class="alert alert-ok"><span>当前穿戴的全部 ' + reqs.length + " 件装备均满足属性需求。</span></div>";
        } else {
          warnBox.innerHTML = "";
        }
      }
    }

    window.__recalcStatSim = recalcSim;
    ["sim_str", "sim_agi", "sim_vit", "sim_ene", "sim_cmd"].forEach(function (id) {
      var el = document.getElementById(id);
      if (el) el.addEventListener("input", recalcSim);
    });
    var btnCur = document.getElementById("sim-load-current");
    if (btnCur) {
      btnCur.addEventListener("click", function () {
        loadPresetToSim(cur.strength || 0, cur.agility || 0, cur.vitality || 0, cur.energy || 0, cur.leadership || 0);
      });
    }
    var btnBase = document.getElementById("sim-reset-base");
    if (btnBase) {
      btnBase.addEventListener("click", function () {
        loadPresetToSim(meta.base_strength || 0, meta.base_agility || 0, meta.base_vitality || 0, meta.base_energy || 0, meta.base_leadership || 0);
      });
    }
    recalcSim();
  });
})();
