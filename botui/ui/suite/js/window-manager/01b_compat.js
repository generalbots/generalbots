(function (window) {
  "use strict";
  if (!window.__GBWindowManager) return;
  var WM = window.__GBWindowManager;
  if (WM.resolveAppId) return;

  // #3555 — one resolver for every id a stored session, a saved pin, a deep
  // link, the launcher, search or the App Store can carry.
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

  var BANKING_RECORD_PARAMS = ["transaction_id", "account_id", "statement_id", "platform_id", "view", "period"];
  var BANKING_SAFE_PARAMS = ["category", "provider", "transaction_id", "account_id", "statement_id",
    "platform_id", "view", "period", "tab", "job", "file_key"];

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
   * Status: registered | host-only | unknown.
   * An unknown id is reported, never silently ignored.
   */
  function resolveAppId(appId, params, surface) {
    var raw = String(appId == null ? "" : appId).trim();
    var next = Object.assign({}, params || {});
    if (!raw) {
      reportUnmatchedAppId("", surface);
      return { id: "", params: next, status: "unknown", from: raw };
    }
    // #4385 — a general Banking shortcut opens the Banking category in
    // Integrations; only a record-specific Banking link keeps the legacy
    // reconciliation view. Only an allowlist of navigation parameters is kept
    // so credentials, tokens or balances can never enter route state.
    if (raw === "banking") {
      var safeParams = {};
      Object.keys(next).forEach(function (key) {
        var value = next[key];
        if (BANKING_SAFE_PARAMS.indexOf(key) !== -1 &&
            value !== undefined && value !== null && String(value).trim() !== "") {
          safeParams[key] = value;
        }
      });
      var hasRecordTarget = Object.keys(safeParams).some(function (key) {
        return BANKING_RECORD_PARAMS.indexOf(key) !== -1;
      });
      if (!hasRecordTarget) {
        return {
          id: "integrations",
          params: Object.assign({}, safeParams, { category: "banking" }),
          status: "host-only",
          from: raw,
        };
      }
      return { id: "banking", params: safeParams, status: "registered", from: raw };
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
    if (registryEntry(raw) || (WM.isCoreAppId && WM.isCoreAppId(raw))) {
      return { id: raw, params: next, status: "registered", from: raw };
    }
    // Dynamic tenant-scoped catalog rows can still launch through their owning
    // surface when the catalog has not loaded yet (Store/deep link/pin).
    if (raw.indexOf("vibeapp-") === 0) {
      return {
        id: raw,
        params: next,
        status: "host-only",
        from: raw,
        url: "/suite/browser/browser.html",
      };
    }
    if (raw.indexOf("bot-") === 0) {
      return {
        id: raw,
        params: next,
        status: "host-only",
        from: raw,
        url: "/suite/partials/chat.html?v=90",
      };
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

  /** Drops stored pins whose app no longer exists. */
  WM.migratePinnedItem = function (item) {
    if (!item || typeof item !== "object") return null;
    if (item.kind === "app") {
      var id = String(item.appId || "");
      if (!id || id === "vibe" || id.indexOf("vibe-") === 0) return null;
      // Preview is a contextual viewer (#3378), never a stored pin.
      if (id === "preview") return null;
      var resolved = resolveAppId(id, {}, "pin");
      if (resolved.status === "unknown" || resolved.url) return null;
      return item;
    }
    return item;
  };

  WM.HOST_ONLY_ROUTES = HOST_ONLY_ROUTES;
  WM.resolveAppId = resolveAppId;
  WM.reportUnmatchedAppId = reportUnmatchedAppId;
  WM.unmatchedAppIds = function () { return unmatchedAppIds.slice(); };
  WM.isDiscoverableApp = isDiscoverableApp;
})(window);
