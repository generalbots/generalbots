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

  var cache = null;
  var pending = null;
  var generation = 0;
  var scope = "";

  function sessionScope() {
    var auth = window.__GB_SESSION__ || {};
    return JSON.stringify([
      auth.user_id, auth.session_id, auth.bot_id, auth.bot_name, auth.organization_id, auth.role,
      auth.is_authenticated === true
    ]);
  }

  function invalidate() {
    scope = sessionScope();
    generation += 1;
    cache = null;
    pending = null;
  }

  function load() {
    if (scope !== sessionScope()) invalidate();
    if (cache) return Promise.resolve(cache);
    if (pending) return pending;
    var requestGeneration = generation;
    pending = fetch("/api/apps/catalog", { credentials: "same-origin", cache: "no-store" })
      .then(function (response) {
        if (!response.ok) throw new Error("catalog");
        return response.json();
      })
      .then(function (data) {
        if (requestGeneration !== generation || scope !== sessionScope()) return null;
        cache = (data && Array.isArray(data.apps)) ? data.apps : [];
        return cache;
      })
      .catch(function () { return requestGeneration === generation ? [] : null; })
      .finally(function () {
        if (requestGeneration === generation) pending = null;
      });
    return pending;
  }

  function canOffer(appId, command) {
    var WM = window.__GBWindowManager || {};
    var canonical = WM.APP_ALIASES && WM.APP_ALIASES[appId] || appId;
    if (WM.appAccessReason && WM.appAccessReason(canonical)) return false;
    var catalogEntry = (cache || []).find(function (entry) { return entry.id === canonical; });
    var registryEntry = (window.APPS_REGISTRY || []).find(function (entry) { return entry.id === canonical; });
    if ((catalogEntry && (catalogEntry.enabled === false || catalogEntry.compiled === false)) ||
        (registryEntry && (registryEntry.enabled === false || registryEntry.compiled === false))) return false;
    return !command || !command.admin_only || !!(WM.canSeeAdminApps && WM.canSeeAdminApps());
  }

  function commandDisposition(command) {
    if (!command || !command.name) return Promise.resolve("context_required");
    var auth = window.__GB_SESSION__ || {};
    if (auth.is_authenticated !== true) {
      var rule = command.access_policy && command.access_policy.default_route_rule;
      var localOwner = window.productConfig && window.productConfig.no_security === true;
      return Promise.resolve(localOwner || (rule && rule.public)
        ? "route_allowed" : "context_required");
    }
    var started = sessionScope();
    var requestGeneration = generation;
    return fetch("/api/apps/command-access?name=" + encodeURIComponent(command.name), {
      credentials: "same-origin",
      cache: "no-store",
    }).then(function (response) {
      return response.ok ? response.json() : null;
    }).then(function (data) {
      if (started !== sessionScope() || requestGeneration !== generation) return "stale";
      return data && data.disposition || "unavailable";
    }).catch(function () { return "unavailable"; });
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
    var id = String(WM.activeWindowId || window.__GBActiveAppId || "");
    return id && typeof WM._windowAppId === "function" ? WM._windowAppId(id) : id;
  }

  function policyRevision() {
    return JSON.stringify([generation, sessionScope()]);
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
    invalidate: invalidate,
    apps: apps,
    canOffer: canOffer,
    commandDisposition: commandDisposition,
    focusedAppId: focusedAppId,
    policyRevision: policyRevision,
    filterOptions: filterOptions,
  };
})(window);
