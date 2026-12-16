"use strict";
/*
 * #3938 — Docs reserves the ribbon row count and the page origin before the
 * owning window is revealed.
 *
 * docs-startup.css owns the geometry (two fixed rows, 78/104px ribbon, one
 * page origin). This module marks that reservation on the app, creates the
 * page that owns the origin so an early keystroke is not delayed for document
 * data, and measures the toolbar only against a host with a real width after
 * the stylesheet gate opens.
 */
(function (window, document) {
  var PAGE_ORIGIN_FALLBACK = 24;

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

  function hostOf(app) {
    return (app && app.closest && app.closest(".gb-window-content")) ||
      (app && app.parentElement) || app;
  }

  function hostWidth(app) {
    var host = hostOf(app);
    if (!host) return 0;
    var rect = typeof host.getBoundingClientRect === "function" ? host.getBoundingClientRect() : null;
    var width = Number(host.clientWidth) || (rect && Number(rect.width)) || 0;
    return width > 0 ? width : 0;
  }

  function computedPx(node, property) {
    if (!node || typeof window.getComputedStyle !== "function") return NaN;
    try {
      var value = window.getComputedStyle(node).getPropertyValue(property) || "";
      var px = parseFloat(value);
      return isFinite(px) && px >= 0 ? px : NaN;
    } catch (error) {
      window.gbLogError ? window.gbLogError(error, "docsStartupPageOrigin") : console.error("docsStartupPageOrigin", error);
      return NaN;
    }
  }

  function pageOrigin(app, article) {
    // The article margin is the page origin in both the empty startup state
    // and the loaded wrapper; the token is the declared fallback.
    var measured = computedPx(article, "margin-block-start");
    if (isFinite(measured)) return measured;
    var declared = computedPx(app, "--docs-page-origin");
    return isFinite(declared) ? declared : PAGE_ORIGIN_FALLBACK;
  }

  function reserve(app) {
    if (!app) return false;
    if (app.getAttribute("data-docs-startup") === "reserved") return true;
    var rows = app.querySelectorAll ? app.querySelectorAll(".docs-toolbar-row").length : 0;
    app.setAttribute("data-docs-startup", "reserved");
    app.setAttribute("data-docs-ribbon-rows", String(rows || 2));
    app.setAttribute("data-docs-measure", "pending");
    // The page exists before the reveal and before the document request
    // returns. It stays editable, so a click or a keystroke that arrives early
    // is kept instead of waiting for decoration.
    var content = app.querySelector ? app.querySelector("#docs-content") : null;
    var article = content && content.querySelector ? content.querySelector("article") : null;
    if (content && !article && typeof window.ensureDocArticle === "function") {
      window.ensureDocArticle();
      article = content.querySelector ? content.querySelector("article") : null;
    }
    app.setAttribute("data-docs-page-origin", String(pageOrigin(app, article)));
    return true;
  }

  function measure(app, windowId) {
    if (!reserve(app)) return false;
    if (hostWidth(app) <= 0) {
      app.setAttribute("data-docs-measure", "deferred");
      return false;
    }
    var placed = true;
    if (typeof window.docsInitToolbarOverflow === "function") {
      placed = window.docsInitToolbarOverflow(windowId) !== false;
    }
    app.setAttribute("data-docs-measure", placed ? "ready" : "deferred");
    return placed;
  }

  function measureCurrent() {
    return measure(appFrom(""), "");
  }
  window.docsReserveStartupGeometry = measureCurrent;

  // The window manager adds gb-window-ready, then dispatches this event, then
  // paints the first frame. Measuring here gives the shipped CSS a real host
  // width and the toolbar its final overflow state before anything is shown.
  document.addEventListener("gb:window-first-frame", function (event) {
    var detail = (event && event.detail) || {};
    var appId = String(detail.appId || "");
    if (appId !== "docs" && appId.indexOf("docs-") !== 0) return;
    measure(appFrom(detail.windowId), detail.windowId);
  });

  function boot() {
    var app = appFrom("");
    if (!app) return;
    if (measure(app, "")) return;
    if (typeof window.addEventListener === "function") {
      window.addEventListener("resize", function () { measure(app, ""); });
    }
    if (document.fonts && document.fonts.ready && typeof document.fonts.ready.then === "function") {
      document.fonts.ready.then(function () { measure(app, ""); });
    }
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
})(window, document);
