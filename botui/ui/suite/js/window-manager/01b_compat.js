(function (window) {
  "use strict";
  if (!window.__GBWindowManager) return;
  var WM = window.__GBWindowManager;
  if (WM.resolveAppId) return;

  // #3555 — one reconciliation table for every id a stored session, a saved
  // pin, a deep link, the launcher, search or the App Store can carry.
  //
  // Compatibility links (APP_ALIASES in 01_registry.js) name an app id that
  // was retired into a surviving app: templates/templates-app -> Campaigns,
  // clock-widget -> Clock, crm/sales -> XRM, admin -> Settings.
  //
  // The routes below are HOST-ONLY: the suite host serves them, but the
  // catalog never classified them as applications. `app` names the permitted
  // registry destination (with optional params); `url` is the page the host
  // actually serves. A host-only route carries exactly one of the two, so a
  // stale link can never open the blank `/suite/partials/<id>.html` shell.
  var HOST_ONLY_ROUTES = {
    auth: { app: "settings", params: { section: "account" } },
    assistant: { app: "chat" },
    dashboards: { url: "/suite/dashboards/dashboards.html" },
    biometry: { url: "/suite/biometry/biometry.html" },
    brazil: { url: "/suite/brazil/brazil.html" },
    snapshot: { url: "/suite/snapshot/snapshot.html" },
    widgets: { app: "clock" },
  };

  var unmatchedAppIds = [];

  function registryEntry(id) {
    var registry = WM.APPS_REGISTRY || [];
    for (var i = 0; i < registry.length; i++) {
      if (registry[i] && registry[i].id === id) return registry[i];
    }
    return null;
  }

  /** Records an id no surface could resolve so it is never silently dropped. */
  function reportUnmatchedAppId(appId, surface) {
    var id = String(appId == null ? "" : appId);
    var key = surface ? surface + ":" + id : id;
    if (unmatchedAppIds.indexOf(key) === -1) {
      unmatchedAppIds.push(key);
      if (typeof window.dispatchEvent === "function" && window.CustomEvent) {
        window.dispatchEvent(new CustomEvent("gb:unmatched-app", {
          detail: { id: id, surface: surface || "" },
        }));
      }
      var error = new Error("unmatched app id: " + id);
      if (window.gbLogError) window.gbLogError(error, surface || "apps");
      else console.warn("[gb] " + error.message + (surface ? " (" + surface + ")" : ""));
    }
    return { id: id, surface: surface || "" };
  }

  /**
   * Resolves any stored/navigated id to the surface that owns it.
   * Status: registered | alias | host-only | removed | unknown.
   * An unknown id is reported, never silently ignored.
   */
  function resolveAppId(appId, params, surface) {
    var raw = String(appId == null ? "" : appId).trim();
    var next = Object.assign({}, params || {});
    if (!raw) {
      reportUnmatchedAppId("", surface);
      return { id: "", params: next, status: "unknown", from: raw };
    }
    var aliases = WM.APP_ALIASES || {};
    if (Object.prototype.hasOwnProperty.call(aliases, raw)) {
      var aliasParams = (WM.APP_ALIAS_PARAMS || {})[raw];
      return {
        id: aliases[raw],
        params: Object.assign({}, aliasParams || {}, next),
        status: "alias",
        from: raw,
      };
    }
    var hostOnly = HOST_ONLY_ROUTES[raw];
    if (hostOnly) {
      var merged = Object.assign({}, hostOnly.params || {}, next);
      if (hostOnly.app) {
        return { id: hostOnly.app, params: merged, status: "host-only", from: raw };
      }
      return {
        id: raw,
        params: merged,
        status: "host-only",
        from: raw,
        url: hostOnly.url,
      };
    }
    if ((WM.REMOVED_APPS || {})[raw]) {
      return { id: raw, params: next, status: "removed", from: raw };
    }
    if (registryEntry(raw) || (WM.isCoreAppId && WM.isCoreAppId(raw))) {
      return { id: raw, params: next, status: "registered", from: raw };
    }
    reportUnmatchedAppId(raw, surface);
    return { id: raw, params: next, status: "unknown", from: raw };
  }

  /**
   * One discoverability verdict for launcher, search, restored sessions and
   * the App Store. Internal and admin-only surfaces stay reachable by deep
   * link but are never advertised as installable applications.
   */
  function isDiscoverableApp(entry, opts) {
    if (!entry || !entry.id) return false;
    if (entry.internal === true || entry.launcher_visibility === "internal") return false;
    if (entry.hidden === true || entry.compiled === false) return false;
    if (entry.admin === true || entry.launcher_visibility === "admin") {
      return !!(opts && opts.admin === true && WM.canSeeAdminApps && WM.canSeeAdminApps());
    }
    return true;
  }

  /** Migrates one stored pin; drops ids with no surviving surface. */
  WM.migratePinnedItem = function (item) {
    if (!item || typeof item !== "object") return null;
    if (item.kind === "app") {
      var id = String(item.appId || "");
      if (!id || id === "vibe" || id.indexOf("vibe-") === 0) return null;
      var pinAliases = WM.PIN_ALIASES || {};
      if (pinAliases[id] && pinAliases[id] !== id) {
        return { kind: "app", appId: pinAliases[id], title: null };
      }
      // Preview is a contextual viewer (#3378), never a stored pin.
      if (id === "preview") return null;
      var resolved = resolveAppId(id, {}, "pin");
      if (resolved.status === "removed" || resolved.status === "unknown" || resolved.url) return null;
      if (resolved.id !== id) return { kind: "app", appId: resolved.id, title: null };
      return item;
    }
    if (item.kind === "widget" && item.appId === "clock-widget") {
      item.appId = "clock";
      if (item.id === "app-clock-widget") item.id = "app-clock";
    }
    return item;
  };

  WM.HOST_ONLY_ROUTES = HOST_ONLY_ROUTES;
  WM.resolveAppId = resolveAppId;
  WM.reportUnmatchedAppId = reportUnmatchedAppId;
  WM.unmatchedAppIds = function () { return unmatchedAppIds.slice(); };
  WM.isDiscoverableApp = isDiscoverableApp;
  WM.migratePinnedItem = WM.migratePinnedItem;
})(window);
