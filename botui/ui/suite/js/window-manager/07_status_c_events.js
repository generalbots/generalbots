(function (window) {
  "use strict";
  var _I = window.__GBStatusInternal || {};
  var WM = _I.WM, WindowManager = _I.WindowManager;
  var store = _I.store, helpTexts = _I.helpTexts;
  var translate = _I.translate, escapeHtml = _I.escapeHtml;
  var renderStatus = _I.renderStatus, listenApp = _I.listenApp, disposeApp = _I.disposeApp;
  var setStatus = _I.setStatus, clearStatus = _I.clearStatus, getStatus = _I.getStatus, controller = _I.controller;
  var resolveTarget = _I.resolveTarget;

  var HELP_DELAY_MS = 2000;
  var helpTimer = null;
  var activeHelpTarget = null;
  var helpDwellUnlocked = false;

  function helpBarFor(el) {
    var win = el && el.closest ? el.closest(".window-element, .window-element-glass, .gb-window-sheet, [id^='window-']") : null;
    if (win) {
      var bar = win.querySelector(".window-statusbar");
      if (bar) return bar;
    }
    var activeId = window.WindowManager && window.WindowManager.activeWindowId;
    if (activeId) {
      var activeWin = document.getElementById("window-" + activeId);
      if (activeWin) return activeWin.querySelector(".window-statusbar");
    }
    return null;
  }

  function helpTextFor(el) {
    if (!el) return "";
    var key = el.getAttribute("data-help");
    var text = translate(key, helpTexts[key] || el.getAttribute("data-tooltip") || "");
    return text || el.getAttribute("data-tooltip") || el.getAttribute("title") || "";
  }

  function hideStatusHelp(clearTarget) {
    if (helpTimer) { clearTimeout(helpTimer); helpTimer = null; }
    if (activeHelpTarget) {
      var prevBar = helpBarFor(activeHelpTarget);
      var prevSlot = prevBar ? prevBar.querySelector(".window-statusbar-help") : null;
      if (prevSlot) { prevSlot.textContent = ""; prevSlot.hidden = true; }
    }
    if (clearTarget) activeHelpTarget = null;
  }

  function showStatusHelp(el, immediate) {
    if (!el || !el.getAttribute) return;
    var text = helpTextFor(el);
    if (!text) { hideStatusHelp(true); return; }
    var bar = helpBarFor(el);
    if (!bar) return;
    var slot = bar.querySelector(".window-statusbar-help");
    if (!slot) return;
    activeHelpTarget = el;
    slot.textContent = text;
    slot.hidden = false;
    if (immediate) helpDwellUnlocked = true;
  }

  function queueStatusHelp(el, immediate) {
    if (!el) { hideStatusHelp(true); return; }
    var text = helpTextFor(el);
    if (!text) { hideStatusHelp(true); return; }
    if (immediate || helpDwellUnlocked) {
      hideStatusHelp(false);
      showStatusHelp(el, true);
      return;
    }
    if (activeHelpTarget === el && helpTimer) return;
    hideStatusHelp(false);
    activeHelpTarget = el;
    helpTimer = setTimeout(function () {
      helpTimer = null;
      if (activeHelpTarget !== el) return;
      showStatusHelp(el, true);
    }, HELP_DELAY_MS);
  }

  function registerHelp(target, key, text) {
    var el = resolveTarget(target);
    if (!el) return null;
    var fallback = text != null ? text : helpTexts[key] || "";
    var resolved = translate(key, fallback || key);
    if (key) {
      el.setAttribute("data-help", key);
      helpTexts[key] = fallback || resolved;
    }
    if (resolved) {
      el.setAttribute("data-tooltip", resolved);
      el.setAttribute("title", resolved);
      if (!el.hasAttribute("aria-label") && (el.getAttribute("role") === "button" || el.tagName === "BUTTON")) {
        el.setAttribute("aria-label", resolved);
      }
    }
    return el;
  }

  function refreshHelp(root) {
    var scope = root && root.querySelectorAll ? root : document;
    var nodes = scope.querySelectorAll("[data-help]");
    nodes.forEach(function (el) {
      var key = el.getAttribute("data-help");
      var text = translate(key, helpTexts[key] || "");
      if (text) {
        el.setAttribute("data-tooltip", text);
        el.setAttribute("title", text);
      }
    });
  }

  function boot() {
    var registry = window.APPS_REGISTRY || WM.APPS_REGISTRY || [];
    registry.forEach(function (app) {
      if (app && app.id) listenApp(app.id);
    });
    if (window.WindowManager && window.WindowManager.openWindows) {
      window.WindowManager.openWindows.forEach(function (win) {
        if (win && win.id) {
          listenApp(win.id);
          renderStatus(win.id);
        }
      });
    }
    refreshHelp(document);
  }

  document.addEventListener("gb:status", function (event) {
    var detail = event && event.detail ? event.detail : {};
    if (detail.source === "window-manager") return;
    var id = detail.appId || detail.windowId || detail.id;
    if (id) setStatus(id, detail);
  });

  document.addEventListener("gb:vibe-status", function (event) {
    var detail = event && event.detail ? event.detail : {};
    var patch = {
      state: detail.state || "ready",
      text: detail.status || detail.text || "",
      busy: detail.state === "running" || detail.state === "busy",
    };
    if (detail.progress !== undefined) patch.progress = detail.progress;
    setStatus("vibe", patch);
  });

  document.addEventListener("gb-apps-catalog-loaded", function () {
    var registry = window.APPS_REGISTRY || [];
    registry.forEach(function (app) {
      if (app && app.id) listenApp(app.id);
    });
    if (window.WindowManager && window.WindowManager.openWindows) {
      window.WindowManager.openWindows.forEach(function (win) {
        if (!win || !win.id) return;
        if (store[win.id] && !store[win.id].customDetail) {
          store[win.id].detail = appDescription(win.id);
        }
        renderStatus(win.id);
      });
    }
  });

  document.addEventListener("gb-window-changed", function (event) {
    var detail = event && event.detail ? event.detail : {};
    if (detail.action === "open" && detail.id) {
      listenApp(detail.id, true);
      renderStatus(detail.id);
    }
  });

  /* #3671 — closing one window (or Close all, which runs the same close path)
   * releases the status channel owned by that instance instead of keeping it
   * for the lifetime of the desktop page. */
  document.addEventListener("gb-window-close", function (event) {
    var id = event && event.detail ? event.detail.id : "";
    if (id && typeof disposeApp === "function") disposeApp(id);
  });

  document.addEventListener("localeChanged", function () {
    refreshHelp(document);
    if (activeHelpTarget && activeHelpTarget.getAttribute) {
      var liveHelp = helpTextFor(activeHelpTarget);
      var liveBar = helpBarFor(activeHelpTarget);
      var liveSlot = liveBar ? liveBar.querySelector(".window-statusbar-help") : null;
      if (liveSlot && liveHelp) liveSlot.textContent = liveHelp;
    }
    Object.keys(store).forEach(function (id) {
      if (!store[id].customText) {
        var defaultText = translate("status-" + store[id].state, store[id].text);
        if (defaultText) store[id].text = defaultText;
      }
      renderStatus(id);
    });
  });

  document.addEventListener("mouseover", function (event) {
    var el = event.target && event.target.closest ? event.target.closest("[data-help]") : null;
    if (!el) {
      if (!event.relatedTarget || !event.relatedTarget.closest || !event.relatedTarget.closest("[data-help]")) {
        helpDwellUnlocked = false;
        hideStatusHelp(true);
      }
      return;
    }
    var key = el.getAttribute("data-help");
    var text = translate(key, helpTexts[key] || "");
    if (text) {
      el.setAttribute("data-tooltip", text);
      el.setAttribute("title", text);
    }
    queueStatusHelp(el, helpDwellUnlocked);
  }, true);
  document.addEventListener("mouseout", function (event) {
    var from = event.target && event.target.closest ? event.target.closest("[data-help]") : null;
    if (!from) return;
    var to = event.relatedTarget && event.relatedTarget.closest ? event.relatedTarget.closest("[data-help]") : null;
    if (!to) {
      helpDwellUnlocked = false;
      hideStatusHelp(true);
    }
  }, true);
  document.addEventListener("focusin", function (event) {
    var el = event.target && event.target.closest ? event.target.closest("[data-help]") : null;
    if (!el) { hideStatusHelp(true); return; }
    var key = el.getAttribute("data-help");
    var text = translate(key, helpTexts[key] || "");
    if (text) {
      el.setAttribute("data-tooltip", text);
      el.setAttribute("title", text);
    }
    queueStatusHelp(el, true);
  }, true);
  document.addEventListener("focusout", function (event) {
    var from = event.target && event.target.closest ? event.target.closest("[data-help]") : null;
    if (!from) return;
    var to = event.relatedTarget && event.relatedTarget.closest ? event.relatedTarget.closest("[data-help]") : null;
    if (!to) hideStatusHelp(true);
  }, true);
  document.addEventListener("gb-window-changed", function () {
    helpDwellUnlocked = false;
    hideStatusHelp(true);
  });

  WM.defineMethods(WindowManager.prototype, {
    status(id) {
      return controller(id || this.activeWindowId);
    },
    setWindowStatus(id, patch) {
      return setStatus(id || this.activeWindowId, patch);
    },
    clearWindowStatus(id) {
      return clearStatus(id || this.activeWindowId);
    },
    registerStatusHelp(target, key, text) {
      return registerHelp(target, key, text);
    },
    _statusBarInit(id) {
      listenApp(id, true);
      renderStatus(id);
      return this;
    },
  });

  window.GBStatus = {
    set: setStatus,
    clear: clearStatus,
    get: getStatus,
    render: renderStatus,
    registerHelp: registerHelp,
    help: registerHelp,
    forApp: controller,
    status: controller,
    on: function (appId, callback) {
      if (typeof callback !== "function") return function () {};
      var name = "gb:status-changed:" + String(appId || "");
      document.addEventListener(name, callback);
      return function () { document.removeEventListener(name, callback); };
    },
    escape: escapeHtml,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window);
