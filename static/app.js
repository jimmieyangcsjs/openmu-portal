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
