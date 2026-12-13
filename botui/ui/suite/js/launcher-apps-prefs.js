"use strict";


window.GBLauncherAppsPrefs = window.GBLauncherAppsPrefs || {};

(function (mod) {
  // #3420 — launcher visibility is a per-account, per-organization preference.
  // The old single key leaked the list across every user and tenant on the
  // same browser profile. The scoped key is
  // `<legacy key>:<org>:<account>`; the legacy key is migrated once into the
  // first signed-in scope and then removed.
  var LEGACY_KEY = "gb_launcher_disabled_apps";
  var SCOPED_PREFIX = LEGACY_KEY + ":";
  var EVENT = "gb-launcher-apps-changed";
  var ids = null;
  var cachedKey = null;
  var serverOrg = null;

  function normalize(list) {
    var out = [];
    if (!Array.isArray(list)) return out;
    list.forEach(function (id) {
      if (typeof id === "string" && id && out.indexOf(id) === -1) out.push(id);
    });
    return out;
  }

  function readRaw(key) {
    try {
      return localStorage.getItem(key);
    } catch (e) {
      return null;
    }
  }

  function parseRaw(raw) {
    if (!raw) return [];
    try {
      return normalize(JSON.parse(raw));
    } catch (e) {
      return [];
    }
  }

  function tokenClaims() {
    try {
      var token = window.getGBAccessToken ? window.getGBAccessToken() : null;
      if (!token || token.split(".").length !== 3) return {};
      var payload = JSON.parse(
        decodeURIComponent(
          escape(atob(token.split(".")[1].replace(/-/g, "+").replace(/_/g, "/")))
        )
      );
      return payload && typeof payload === "object" ? payload : {};
    } catch (e) {
      return {};
    }
  }

  function identity() {
    var session = window.__GB_SESSION__ || {};
    var claims = tokenClaims();
    var user = session.user_id || claims.sub || "local";
    var org = serverOrg || session.org_id || claims.org_id ||
      window.__GB_ORG_ID__ || window.__INITIAL_BOT_NAME__ || "local";
    return { user: String(user), org: String(org) };
  }

  function keyFor(who) {
    return SCOPED_PREFIX + who.org + ":" + who.user;
  }

  function currentKey() {
    if (!cachedKey) cachedKey = keyFor(identity());
    return cachedKey;
  }

  // Move the legacy global list into the first real account scope. Role
  // restrictions are unrelated to this key, so nothing is granted by the move.
  function migrateLegacy(key) {
    var legacy = readRaw(LEGACY_KEY);
    if (legacy === null) return;
    try {
      localStorage.setItem(key, legacy);
      localStorage.removeItem(LEGACY_KEY);
    } catch (e) {
      window.gbLogError ? gbLogError(e, "launcher-prefs-migrate") : console.error("launcher-prefs-migrate", e);
    }
  }

  function load() {
    var key = currentKey();
    if (ids && cachedKey === key) return ids;
    var raw = readRaw(key);
    if (raw === null && key.indexOf(SCOPED_PREFIX + "local:local") !== 0) {
      migrateLegacy(key);
      raw = readRaw(key);
    } else if (raw !== null && readRaw(LEGACY_KEY) !== null) {
      // The account already owns a scoped list: a stale global key must not
      // survive and leak into the next identity on this device.
      try { localStorage.removeItem(LEGACY_KEY); } catch (e) {   }
    }
    ids = parseRaw(raw);
    cachedKey = key;
    return ids;
  }

  function persist() {
    var key = currentKey();
    try {
      localStorage.setItem(key, JSON.stringify(load()));
    } catch (e) {
    }
    try {
      window.dispatchEvent(
        new CustomEvent(EVENT, { detail: { disabled: load().slice(), scope: key } })
      );
    } catch (e) {
    }
  }

  function resetScope() {
    ids = null;
    cachedKey = null;
    try {
      window.dispatchEvent(
        new CustomEvent(EVENT, { detail: { disabled: (ids || []).slice(), scope: currentKey() } })
      );
    } catch (e) {
    }
  }

  // `/api/auth/me` is the only source of the organization id for a cloud
  // session; refine the scope once it answers, then reload the list.
  function refreshOrganization() {
    if (typeof fetch !== "function") return;
    fetch("/api/auth/me", { credentials: "same-origin" })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (user) {
        var org = user && (user.organization_id || user.org_id);
        if (org && String(org) !== serverOrg) {
          serverOrg = String(org);
          resetScope();
        }
      })
      .catch(function () {   });
  }

  mod.storageKey = LEGACY_KEY;
  mod.eventName = EVENT;
  mod.scopedStorageKey = currentKey;

  mod.disabled = function () {
    return load().slice();
  };

  mod.isEnabled = function (id) {
    return load().indexOf(id) === -1;
  };

  mod.setEnabled = function (id, on) {
    if (!id) return load().slice();
    var list = load();
    var at = list.indexOf(id);
    if (on && at !== -1) list.splice(at, 1);
    else if (!on && at === -1) list.push(id);
    else return list.slice();
    persist();
    return list.slice();
  };

  mod.toggle = function (id) {
    return mod.setEnabled(id, !mod.isEnabled(id));
  };

  mod.enableAll = function () {
    ids = [];
    persist();
    return [];
  };

  mod.onChange = function (cb) {
    if (typeof cb === "function") window.addEventListener(EVENT, cb);
  };

  window.addEventListener("gb:session:ready", function () {
    resetScope();
    refreshOrganization();
  });
  refreshOrganization();
})(window.GBLauncherAppsPrefs);
