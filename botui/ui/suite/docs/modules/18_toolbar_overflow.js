"use strict";
/*
 * #3659 — Docs adapter for the shared toolbar overflow module.
 * #3938 — the toolbar is measured only after the fragment styles have loaded
 * and the owning window has a real width. A hidden (zero-width) host or a body
 * still in its loading gate is never taken as the final size; the reveal event
 * runs the placement synchronously before the first painted frame. The call is
 * idempotent per app, so the geometry module can request it as well.
 */
(function (window, document) {
  function byId(id) {
    if (typeof document.getElementById === "function") return document.getElementById(id);
    if (typeof document.querySelector === "function") return document.querySelector("#" + id);
    return null;
  }

  function appFrom(windowId) {
    var scope = windowId ? byId("window-body-" + windowId) : null;
    if (!scope) return byId("docs-app");
    return scope.querySelector ? scope.querySelector("#docs-app") : null;
  }

  function appHost(windowId) {
    var app = appFrom(windowId);
    if (!app) return null;
    return (app.closest && app.closest(".gb-window-content")) || app.parentElement || app;
  }

  function hostWidth(windowId) {
    var host = appHost(windowId);
    if (!host) return 0;
    var rect = typeof host.getBoundingClientRect === "function" ? host.getBoundingClientRect() : null;
    var width = Number(host.clientWidth) || (rect && Number(rect.width)) || 0;
    return width > 0 ? width : 0;
  }

  function owningBody(app) {
    return app && app.closest ? app.closest(".window-body-glass, .window-body") : null;
  }

  function stylesReady(app) {
    var body = owningBody(app);
    if (!body) return true;
    if (body.classList && body.classList.contains("gb-window-ready")) return true;
    var state = body.getAttribute ? body.getAttribute("data-gb-window-style") : "";
    return state === "failed" || state === "timed-out";
  }

  function compactPhone() {
    try {
      return !!(window.matchMedia && window.matchMedia("(max-width: 760px)").matches);
    } catch (error) {
      return false;
    }
  }

  function options() {
    // #4282 — a nested .toolbar-center chevron sticks to the right edge of the
    // 96px center strip on a 390px phone and covers #docsRedoBtn. On phones the
    // row owns the single overflow chevron and still lists every hidden center
    // and right-hand command. Desktop and the 716px narrow desktop pane keep
    // the original center root.
    var roots = compactPhone()
      ? ".docs-toolbar-row"
      : ".docs-toolbar-row, .docs-toolbar .toolbar-center";
    return {
      roots: roots,
      commandSelector: "button, select, input, .docs-color, [role='button']",
      moreKey: "docs-overflow-more",
      moreFallback: "More commands",
      emptyKey: "docs-overflow-empty",
      emptyFallback: "No hidden commands"
    };
  }

  function init(windowId) {
    var app = appFrom(windowId);
    // A bare fragment that declares no docs-app keeps the #3659 adapter
    // contract: initialize the roots it ships.
    if (!app) {
      if (!window.GBToolbarOverflow) return false;
      window.GBToolbarOverflow.init(options());
      return true;
    }
    if (app.getAttribute("data-docs-overflow") === "ready") return true;
    if (!window.GBToolbarOverflow) return false;
    if (!stylesReady(app)) return false;
    if (!hostWidth(windowId)) return false;
    window.GBToolbarOverflow.init(options());
    app.setAttribute("data-docs-overflow", "ready");
    return true;
  }
  window.docsInitToolbarOverflow = init;
  window.docsToolbarOverflowReady = function (windowId) {
    var app = appFrom(windowId);
    return !!app && app.getAttribute("data-docs-overflow") === "ready";
  };

  // The window manager adds gb-window-ready, then dispatches this event, then
  // paints. Handling it synchronously places every overflow decision before
  // the toolbar becomes visible.
  document.addEventListener("gb:window-first-frame", function (event) {
    var detail = (event && event.detail) || {};
    var appId = String(detail.appId || "");
    if (appId !== "docs" && appId.indexOf("docs-") !== 0) return;
    init(detail.windowId);
  });

  function sheetOpen(sheet) {
    if (!sheet) return false;
    if (typeof sheet.matches === "function") {
      try { if (sheet.matches(":popover-open")) return true; } catch (error) { /* fallback */ }
    }
    return !!(sheet.hasAttribute && sheet.hasAttribute("open"));
  }

  function bindCommandSheet(toggle, sheet) {
    if (!toggle || !sheet) return;
    toggle.setAttribute("aria-controls", sheet.id || "docsFormatSheet");
    var sync = function () { toggle.setAttribute("aria-expanded", sheetOpen(sheet) ? "true" : "false"); };
    toggle.addEventListener("click", function () { window.setTimeout(sync, 0); });
    sheet.addEventListener("toggle", function () {
      var open = sheetOpen(sheet);
      toggle.setAttribute("aria-expanded", open ? "true" : "false");
      if (!open && !document.querySelector(".docs-modal, dialog[open]") && typeof toggle.focus === "function") {
        try { toggle.focus(); } catch (error) { /* optional */ }
      }
    });
    sync();
  }

  function bindCommandSheets() {
    bindCommandSheet(byId("docsFormatToggle"), byId("docsFormatSheet"));
  }

  function boot() {
    bindCommandSheets();
    var app = appFrom("");
    // Inside a window the reveal event owns the measurement; a bare fragment
    // (shared link, offline page) boots itself once styles and width exist.
    if (app && owningBody(app)) return;
    if (app && init()) return;
    if (!app) {
      init();
      return;
    }
    if (typeof window.addEventListener === "function") {
      window.addEventListener("resize", function () { init(); });
    }
    if (document.fonts && document.fonts.ready && typeof document.fonts.ready.then === "function") {
      document.fonts.ready.then(function () { init(); });
    }
    window.setTimeout(function () { init(); }, 300);
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
})(window, document);
