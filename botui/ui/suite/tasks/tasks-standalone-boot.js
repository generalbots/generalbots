// #4301 — make the direct Tasks route usable without the desktop shell.
// The desktop shell already loads htmx + the window wrapper; when tasks.html is
// opened directly, install those pieces and process the task list once ready.
(function (window, document) {
  "use strict";
  if (window.__gbTasksStandaloneBoot) return;
  window.__gbTasksStandaloneBoot = true;

  function ensureRoot() {
    if (!document.getElementById("window-tasks")) {
      var app = document.querySelector('[data-gb-app="tasks"]');
      if (app) app.id = "window-tasks";
    }
    if (typeof window.gbLog !== "function") {
      window.gbLog = { debug: function () {}, info: function () {}, warn: function () {}, error: function () {} };
    }
    Array.prototype.forEach.call(document.querySelectorAll("body > .gb-state"), function (node) {
      node.style.display = "none";
    });
  }

  function loadScript(src) {
    return new Promise(function (resolve) {
      var existing = document.querySelector('script[src="' + src + '"]');
      if (existing) { resolve(); return; }
      var script = document.createElement("script");
      script.src = src;
      script.onload = function () { resolve(); };
      script.onerror = function () { resolve(); };
      document.head.appendChild(script);
    });
  }

  function processPage() {
    ensureRoot();
    if (window.htmx && typeof window.htmx.process === "function") {
      try { window.htmx.process(document.body); } catch (error) { /* list fallback still runs */ }
    }
    if (typeof window.syncTaskFilters === "function") {
      try { window.syncTaskFilters(); } catch (error) { /* page init will retry */ }
    }
  }

  function boot() {
    ensureRoot();
    if (window.htmx) {
      window.setTimeout(processPage, 0);
      return;
    }
    loadScript("/suite/js/vendor/htmx.min.js")
      .then(function () { return loadScript("/suite/js/htmx-auth.js?v=2"); })
      .then(processPage);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window, document);
