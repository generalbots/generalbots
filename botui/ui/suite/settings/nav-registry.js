(function (window) {
  "use strict";

  var ALL = ["cloud", "desktop", "os"];

  // #3260 — the advanced-section gate below asks `window.GBPreviewMode`, which is
  // defined by the desktop shell's window manager. The settings page does not
  // load that bundle, so the gate always answered "off": an advanced section
  // (AI accounts among them) could never be revealed, and the "Preview: off"
  // chip had nothing to call. The store is the same key the window manager
  // uses, so both sides stay one switch.
  var PREVIEW_KEY = "gb-preview-mode";

  function previewStored() {
    try { return !!(window.localStorage && window.localStorage.getItem(PREVIEW_KEY) === "1"); }
    catch (e) { return false; }
  }

  function ensurePreviewMode() {
    if (window.GBPreviewMode && typeof window.GBPreviewMode.isOn === "function") { return; }
    window.GBPreviewMode = {
      isOn: previewStored,
      set: function (on) {
        try { window.localStorage.setItem(PREVIEW_KEY, on ? "1" : "0"); } catch (e) { }
        if (window.GBNavRegistry && typeof window.GBNavRegistry.applyNavVisibility === "function") {
          window.GBNavRegistry.applyNavVisibility();
        }
        try {
          window.dispatchEvent(new CustomEvent("gb-preview-changed", { detail: { preview: !!on } }));
        } catch (e) { }
      },
    };
  }

  var NODES = [
    { id: "profile", group: "personal", depth: "essential", editions: ALL, scope: "personal" },
    { id: "security", group: "personal", depth: "essential", editions: ALL, scope: "personal" },
    { id: "appearance", group: "personal", depth: "essential", editions: ALL, scope: "personal" },
    { id: "language", group: "personal", depth: "essential", editions: ALL, scope: "personal" },
    { id: "notifications", group: "personal", depth: "advanced", editions: ALL, scope: "personal" },

    { id: "storage", group: "workspace", depth: "advanced", editions: ALL, scope: "personal" },
    { id: "sample", group: "workspace", depth: "essential", editions: ALL, scope: "personal" },
    { id: "file-associations", group: "personal", depth: "essential", editions: ["desktop", "os"], scope: "personal", requires: "desktop-host" },
    { id: "network", group: "workspace", depth: "advanced", editions: ["os"], scope: "personal", control: "shell" },
    { id: "shared-links", group: "workspace", depth: "essential", editions: ["os"], scope: "personal", control: "shell", requires: "p2p" },
    { id: "integrations", group: "workspace", depth: "essential", editions: ALL, scope: "personal" },
    { id: "ai-accounts", group: "workspace", depth: "advanced", editions: ALL, scope: "personal" },
    { id: "agent-runtime", group: "workspace", depth: "essential", editions: ALL, scope: "personal" },
    { id: "on-device-ai", group: "workspace", depth: "essential", editions: ALL, scope: "admin" },
    { id: "vibe", group: "workspace", depth: "advanced", editions: ["cloud", "desktop", "os"], scope: "personal" },
    { id: "privacy", group: "workspace", depth: "advanced", editions: ALL, scope: "personal" },
    { id: "app-permissions", group: "workspace", depth: "essential", editions: ALL, scope: "personal" },
    { id: "memory", group: "workspace", depth: "advanced", editions: ALL, scope: "personal" },
    { id: "billing", group: "workspace", depth: "advanced", editions: ["cloud"], scope: "personal" },

    { id: "ledger", group: "admin", depth: "advanced", editions: ALL, scope: "admin" },
    { id: "users", group: "admin", depth: "advanced", editions: ALL, scope: "admin" },
    { id: "groups", group: "admin", depth: "advanced", editions: ALL, scope: "admin" },
    { id: "directory-policy", group: "admin", depth: "advanced", editions: ALL, scope: "admin" },
    { id: "bots", group: "admin", depth: "advanced", editions: ALL, scope: "admin" },
    { id: "dns", group: "admin", depth: "advanced", editions: ["cloud", "os"], scope: "admin" },
    { id: "audit", group: "admin", depth: "advanced", editions: ALL, scope: "admin" },
    { id: "organizations", group: "admin", depth: "advanced", editions: ALL, scope: "admin" },

    { id: "os-network", group: "system", depth: "advanced", editions: ["os"], scope: "admin", control: "shell" },
    { id: "os-power", group: "system", depth: "advanced", editions: ["os"], scope: "admin", control: "shell" },
    { id: "os-display", group: "system", depth: "advanced", editions: ["os"], scope: "admin", control: "shell" },
    { id: "os-sound", group: "system", depth: "advanced", editions: ["os"], scope: "admin", control: "shell" },
    { id: "os-keyboard", group: "system", depth: "advanced", editions: ["os"], scope: "admin", control: "shell" },
    { id: "os-storage-reset", group: "system", depth: "advanced", editions: ["os"], scope: "admin", control: "shell" },
    { id: "os-users", group: "system", depth: "advanced", editions: ["os"], scope: "admin", control: "shell" },
    { id: "os-diagnostics", group: "system", depth: "advanced", editions: ["os"], scope: "admin", control: "shell" },

    { id: "os", group: "system", depth: "advanced", editions: ["desktop", "os"], scope: "admin", control: "shell" },
    { id: "updates", group: "system", depth: "essential", editions: ["desktop", "os"], scope: "personal", control: "shell" },
    { id: "system", group: "system", depth: "essential", editions: ALL, scope: "personal" },
    { id: "about", group: "system", depth: "essential", editions: ALL, scope: "personal" },
    { id: "licenses", group: "system", depth: "essential", editions: ALL, scope: "personal" },
    { id: "versions", group: "system", depth: "essential", editions: ALL, scope: "personal" }
  ];

  var BY_ID = {};
  NODES.forEach(function (node) { BY_ID[node.id] = node; });

  // #3314 — the deployment edition is a property of the server, not of the
  // page. `GET /api/product` derives it from the `.product` file (or the
  // desktop-local build) and always answers `cloud`, `desktop` or `os`
  // (botcore/src/product/get_product_name.rs:109-123). The first detector ran
  // the other way round and treated `window.GBTAURI` as proof of a desktop —
  // but `js/tauri-api.js:45` publishes `GBTAURI` on *every* page that loads it,
  // and the settings document does (settings/index.html:9). A cloud deployment
  // that had not resolved a product config was therefore reported as desktop:
  // the eight OS/System items were offered and `dns`/`billing` were gated off.
  var PROFILE_URL = "/api/product";
  var profile = null;          // last `/api/product` body; null = never answered
  var profileAsked = false;

  // A profile answers the edition question when it carries the server's own
  // signal: the resolved `edition` string, or one of the shell flags product
  // files used before #1889.
  function profileAnswers(candidate) {
    if (!candidate || typeof candidate !== "object") { return false; }
    return Object.prototype.hasOwnProperty.call(candidate, "edition") ||
      candidate.shell_mode === true || candidate.no_security === true ||
      candidate.desktop === true || candidate.desktop_local === true ||
      candidate.is_desktop === true;
  }

  // Injected by the desktop shell (desktop-inline/04_auth_fullscreen_a.js:77)
  // or fetched once below; the injected copy wins because it is the same body
  // and the page that set it may refresh it.
  function productProfile() {
    if (profileAnswers(window.productConfig)) { return window.productConfig; }
    return profileAnswers(profile) ? profile : null;
  }

  // `GBTAURI` alone is not evidence of a desktop: tauri-api.js publishes the
  // object on every page. Only a real IPC bridge (or a stub without the
  // `available` flag) counts.
  function tauriPresent() {
    if (window.__TAURI_INTERNALS__) { return true; }
    var api = window.GBTAURI;
    return !!api && api.available !== false;
  }

  function edition() {
    var product = productProfile();
    if (product) {
      var declared = String(product.edition || "").toLowerCase();
      if (declared === "cloud" || declared === "desktop" || declared === "os") {
        return declared;
      }
      if (product.shell_mode === true || product.no_security === true) {
        return "os";
      }
      if (product.desktop === true || product.desktop_local === true ||
        product.is_desktop === true) {
        return "desktop";
      }
      // The server answered and is none of the above: a cloud deployment,
      // whatever the page thinks it is running inside.
      return "cloud";
    }
    if (tauriPresent()) { return "desktop"; }
    return "cloud";
  }

  function peerMode() {
    try {
      return (window.localStorage && window.localStorage.getItem("gb_peer_network_mode")) || "offline";
    } catch (e) {
      return "offline";
    }
  }

  function previewOn() {
    return !!(window.GBPreviewMode && window.GBPreviewMode.isOn());
  }

  // #3087 — `gbStoreGet` is defined by suite/js/gb-shared_b.js:199 and only
  // loaded by the desktop shell (suite/desktop.html:29). The standalone
  // settings document does not load that file, so the old bare call threw
  // `ReferenceError: gbStoreGet is not defined`, the surrounding try/catch
  // swallowed it, and isAdmin() answered false for a real admin — hiding
  // every `scope: "admin"` node. Read the store directly (JSON in
  // localStorage) and only use the shell helper when it exists.
  var USER_KEY = "gb-user";
  var ADMIN_FLAG = "management_is_admin";
  var identityAsked = false;

  function report(where, error) {
    if (typeof window.gbLogError === "function") {
      window.gbLogError(error, where);
      return;
    }
    if (window.console && window.console.error) {
      window.console.error("[settings-nav] " + where, error);
    }
  }

  function storeGet(key, fallback) {
    if (typeof window.gbStoreGet === "function") {
      try {
        return window.gbStoreGet(key, fallback);
      } catch (e) {
        report("gbStoreGet(" + key + ")", e);
      }
    }
    var raw;
    try {
      raw = window.localStorage && window.localStorage.getItem(key);
    } catch (e) {
      report("localStorage.getItem(" + key + ")", e);
      return fallback;
    }
    if (raw === null || raw === "") { return fallback; }
    try {
      var parsed = JSON.parse(raw);
      return parsed === null ? fallback : parsed;
    } catch (e) {
      report("JSON.parse(" + key + ")", e);
      return fallback;
    }
  }

  function isAdminRole(role) {
    var value = String(role).toLowerCase();
    // Same rule as the Settings RBAC adapters (settings/main/04_current_user.js
    // checkAdminAccess and settings/settings-preferences.js
    // currentUserIsAdmin): any role naming "admin" or "super".
    return value.indexOf("admin") !== -1 || value.indexOf("super") !== -1;
  }

  function isAdmin() {
    var user = storeGet(USER_KEY, {}) || {};
    if (Array.isArray(user.roles) && user.roles.length) {
      return user.roles.some(isAdminRole);
    }
    if (user.is_admin === true) { return true; }
    var flag = storeGet(ADMIN_FLAG, false);
    return flag === true || flag === "true";
  }

  function authToken() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (e) {
      report("auth token", e);
    }
    return "";
  }

  function adoptRoles(roles) {
    if (!Array.isArray(roles) || !roles.length) { return false; }
    var user = storeGet(USER_KEY, {}) || {};
    user.roles = roles;
    try {
      window.localStorage.setItem(USER_KEY, JSON.stringify(user));
    } catch (e) {
      report("store roles", e);
    }
    return true;
  }

  // #3087 — the page's RBAC adapters persist roles only after their own
  // `/api/auth/me` resolves, which is later than the first nav pass. Confirm
  // the authenticated identity here (same endpoint, bearer token already on
  // the page) and re-apply the nav as soon as the roles are known, so the
  // result no longer depends on which module's request wins.
  function resolveIdentity() {
    if (identityAsked) { return; }
    identityAsked = true;
    var known = storeGet(USER_KEY, {});
    if (known && Array.isArray(known.roles) && known.roles.length) { return; }
    if (typeof window.fetch !== "function") {
      report("identity", new Error("/api/auth/me unavailable: no fetch"));
      return;
    }
    var token = authToken();
    var headers = token ? { Authorization: "Bearer " + token } : {};
    window.fetch("/api/auth/me", { headers: headers, credentials: "same-origin", cache: "no-store" })
      .then(function (response) {
        if (!response.ok) {
          report("identity", new Error("/api/auth/me answered HTTP " + response.status));
          return null;
        }
        return response.json();
      })
      .then(function (payload) {
        var me = payload && (payload.user || payload);
        if (!me || !adoptRoles(me.roles)) { return; }
        applyNavVisibility();
      })
      .catch(function (error) {
        report("identity", error);
      });
  }

  // #3314 — same shape as the identity pass above: one guarded request, then
  // re-apply the nav with the server's answer. The standalone settings document
  // loads no `js/base/01_product_config.js`, so `window.productConfig` stays
  // null there and the edition has to come from `/api/product`; inside the
  // desktop shell the injected config is already present and no request is
  // made. No polling loop, and no second copy of the request.
  function resolveProductProfile() {
    if (profileAsked) { return; }
    profileAsked = true;
    if (productProfile()) { return; }
    if (typeof window.fetch !== "function") {
      report("product profile", new Error("/api/product unavailable: no fetch"));
      return;
    }
    window.fetch(PROFILE_URL, { credentials: "same-origin", cache: "no-store" })
      .then(function (response) {
        if (!response.ok) {
          throw new Error("/api/product answered HTTP " + response.status);
        }
        return response.json();
      })
      .then(function (payload) {
        if (!profileAnswers(payload)) { return; }
        profile = payload;
        applyNavVisibility();
      })
      .catch(function (error) {
        report("product profile", error);
      });
  }

  function isVisible(id, options) {
    var node = BY_ID[id];
    if (!node) { return true; }
    var opts = options || {};
    var current = opts.edition || edition();
    if (node.editions.indexOf(current) === -1) { return false; }
    if (node.control === "shell" && current !== "os" && current !== "desktop") {
      return false;
    }
    if (node.requires === "p2p" && peerMode() !== "p2p") { return false; }
    if (node.requires === "desktop-host" && !tauriPresent()) { return false; }
    if (node.scope === "admin" && !(opts.isAdmin === undefined ? isAdmin() : opts.isAdmin)) {
      return false;
    }
    if (node.scope === "admin") { return true; }
    if (node.depth === "advanced" && !(opts.preview === undefined ? previewOn() : opts.preview)) {
      return false;
    }
    return true;
  }

  function applyNavVisibility() {
    var current = edition();
    var admin = isAdmin();
    var nav = document.querySelector(".settings-nav");
    if (!nav) { return; }
    if (document.body) {
      document.body.setAttribute("data-gb-edition", current);
    }
    var anyVisibleInGroup = { admin: false };
    nav.querySelectorAll("a.nav-item").forEach(function (item) {
      var id = (item.getAttribute("href") || "").replace("#", "");
      if (!BY_ID[id]) { return; }
      var visible = isVisible(id, { edition: current, isAdmin: admin });
      item.hidden = !visible;
      item.setAttribute("data-gb-visible", visible ? "true" : "false");
      if (visible && BY_ID[id].scope === "admin") { anyVisibleInGroup.admin = true; }
    });
    nav.querySelectorAll(".nav-divider").forEach(function (divider) {
      var label = (divider.textContent || "").trim().toLowerCase();
      if (label.indexOf("administration") !== -1) {
        divider.hidden = !anyVisibleInGroup.admin;
      }
    });
  }

  window.GBNavRegistry = {
    nodes: NODES,
    get: function (id) { return BY_ID[id] || null; },
    edition: edition,
    isAdmin: isAdmin,
    isVisible: isVisible,
    peerMode: peerMode,
    applyNavVisibility: applyNavVisibility
  };

  ensurePreviewMode();
  resolveProductProfile();
  resolveIdentity();
  if (typeof document !== "undefined" && document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", ensurePreviewMode, { once: true });
  }
})(window);
