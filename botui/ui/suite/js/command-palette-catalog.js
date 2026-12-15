"use strict";

/*
 * Authorized catalog access for the command palette (#3599).
 *
 * One place decides what the palette may offer: the app catalog fetch, the
 * registry filtering (internal, admin-gated, disabled, compiled-out, toolwindow
 * and `vibe-` entries) and the tour list. The ranking module never widens this
 * set; the overlay only renders what this returns.
 */
(function (window) {
  if (window.GBPaletteCatalog) return;

  var cache = [];

  function load() {
    if (cache.length) return Promise.resolve(cache);
    return fetch("/api/apps/catalog", { credentials: "same-origin" })
      .then(function (response) {
        if (!response.ok) throw new Error("catalog");
        return response.json();
      })
      .then(function (data) {
        cache = (data && Array.isArray(data.apps)) ? data.apps : [];
        return cache;
      })
      .catch(function () { return cache; });
  }

  function canOffer(appId, command) {
    var WM = window.__GBWindowManager || {};
    if (WM.appAccessReason && WM.appAccessReason(appId)) return false;
    return !command || !command.admin_only || !!(WM.canSeeAdminApps && WM.canSeeAdminApps());
  }

  function apps(catalog) {
    var entries = catalog || [];
    var flags = {};
    entries.forEach(function (entry) { flags[entry.id] = entry; });
    var WM = window.__GBWindowManager || {};
    var list = (window.APPS_REGISTRY || []).filter(function (app) {
      var meta = flags[app.id] || app;
      if (!canOffer(app.id)) return false;
      if (meta.internal === true || meta.hidden === true || meta.launcher_visibility === "internal") return false;
      if (meta.admin === true || meta.launcher_visibility === "admin") {
        return !!(WM.canSeeAdminApps && WM.canSeeAdminApps());
      }
      if (meta.enabled === false || meta.compiled === false || app.compiled === false) return false;
      return !app.toolwindow && String(app.id).indexOf("vibe-") !== 0;
    });
    if (!list.length) {
      list = entries.filter(function (app) {
        if (!canOffer(app.id) || app.internal === true ||
            app.launcher_visibility === "internal" || app.hidden === true) return false;
        if (app.admin === true || app.launcher_visibility === "admin") {
          return !!(WM.canSeeAdminApps && WM.canSeeAdminApps());
        }
        return app.enabled !== false && app.compiled !== false;
      });
    }
    return list;
  }

  function focusedAppId() {
    var WM = window.WindowManager || {};
    return String(WM.activeWindowId || window.__GBActiveAppId || "");
  }

  function filterOptions(results, options) {
    var opts = options || {};
    var tr = opts.tr || function (key, fallback) { return fallback; };
    var compareText = opts.compareText || function (a, b) { return String(a).localeCompare(String(b)); };
    var present = {};
    (results || []).forEach(function (row) { present[row.appId] = true; });
    var list = apps(opts.catalog).filter(function (app) {
      if (opts.appFilter) return app.id === opts.appFilter;
      return present[app.id];
    }).sort(function (a, b) {
      return compareText(a.title || a.id, b.title || b.id);
    });
    var html = '<option value="">' + escapeHtml(tr("palette-filter-all-apps", "All apps")) + "</option>";
    list.forEach(function (app) {
      var selected = opts.appFilter === app.id ? ' selected="selected"' : "";
      html += '<option value="' + escapeHtml(app.id) + '"' + selected + ">" +
        escapeHtml(app.title || app.id) + "</option>";
    });
    return html;
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  window.GBPaletteCatalog = {
    load: load,
    apps: apps,
    canOffer: canOffer,
    focusedAppId: focusedAppId,
    filterOptions: filterOptions,
  };
})(window);
