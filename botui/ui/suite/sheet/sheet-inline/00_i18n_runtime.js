"use strict";

// #4774 — /suite/sheet/sheet.html can be opened directly, outside desktop.html,
// where the shared i18n runtime and element translator are not loaded. Start
// them before the Sheet boot modules when missing; inside the desktop shell the
// runtime already exists, so this is a no-op instead of re-initialising i18n.
(function () {
  function sharedI18n() {
    return window.__gbI18nShared || null;
  }

  function hasRuntime() {
    var shared = sharedI18n();
    return !!(window.i18n && typeof window.i18n.tOr === "function" &&
      typeof window.i18n.translatePage === "function" &&
      typeof window.gbT === "function" &&
      shared && typeof shared.t === "function" &&
      typeof shared.translatePage === "function");
  }

  function appendScript(src, onload) {
    var doc = document;
    if (doc.querySelector && doc.querySelector('script[data-gb-sheet-i18n="' + src + '"]')) {
      return;
    }
    var script = doc.createElement("script");
    script.src = src;
    script.async = false;
    script.setAttribute("data-gb-sheet-i18n", src);
    if (typeof onload === "function") script.onload = onload;
    (doc.head || doc.documentElement).appendChild(script);
  }

  function writeScripts(sources) {
    var doc = document;
    if (typeof doc.write !== "function" || doc.readyState !== "loading" || window.WindowManager) {
      return false;
    }
    var html = sources.map(function (src) {
      return '<script src="' + src + '"><\/script>';
    }).join("");
    doc.write(html);
    return true;
  }

  if (hasRuntime()) return;

  if (!window.i18n) {
    if (writeScripts(["/suite/js/i18n.js?v=9", "/suite/js/i18n-elements.js?v=1"])) return;
    appendScript("/suite/js/i18n.js?v=9", function () {
      var shared = sharedI18n();
      if (!shared || typeof shared.translatePage !== "function" ||
          !window.i18n || typeof window.i18n.translatePage !== "function") {
        appendScript("/suite/js/i18n-elements.js?v=1");
      }
    });
    return;
  }

  var shared = sharedI18n();
  if (!shared || typeof shared.translatePage !== "function" ||
      typeof window.i18n.translatePage !== "function") {
    if (writeScripts(["/suite/js/i18n-elements.js?v=1"])) return;
    appendScript("/suite/js/i18n-elements.js?v=1");
  }
})();
