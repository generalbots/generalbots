"use strict";

/* Entry point: initialise once, then keep the JS-rendered regions in the
 * active locale. HTML labels are translated by i18n-elements.js; the panels
 * built in inventory/mapping/dry-run are rebuilt on localeChanged. */

(function (namespace) {
  var M = namespace;

  function translateStatic() {
    if (window.__gbI18nShared && typeof window.__gbI18nShared.translatePage === "function") {
      window.__gbI18nShared.translatePage();
    }
  }

  function renderAll() {
    if (M.inventory) M.inventory.render();
    if (M.mapping) M.mapping.render();
    if (M.dryRun) M.dryRun.render();
  }

  function boot() {
    var root = document.querySelector("[data-migration-app]");
    if (!root) return;
    if (M._booted) {
      renderAll();
      return;
    }
    M._booted = true;
    if (window.GBAppLifecycle) {
      window.GBAppLifecycle.begin("migration");
    }
    translateStatic();
    M.events.init();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }

  window.addEventListener("localeChanged", function () {
    if (!M._booted) return;
    translateStatic();
    renderAll();
  });
})(window.GBMigration = window.GBMigration || {});
