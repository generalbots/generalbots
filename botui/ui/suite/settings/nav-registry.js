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
    { id: "network", group: "workspace", depth: "advanced", editions: ["os"], scope: "personal", control: "shell" },
    { id: "shared-links", group: "workspace", depth: "essential", editions: ["os"], scope: "personal", control: "shell", requires: "p2p" },
    { id: "integrations", group: "workspace", depth: "essential", editions: ALL, scope: "personal" },
    { id: "ai-accounts", group: "workspace", depth: "advanced", editions: ALL, scope: "personal" },
    { id: "agent-runtime", group: "workspace", depth: "essential", editions: ALL, scope: "personal" },
    { id: "on-device-ai", group: "workspace", depth: "essential", editions: ALL, scope: "admin" },
    { id: "vibe", group: "workspace", depth: "advanced", editions: ["cloud", "desktop", "os"], scope: "personal" },
    { id: "privacy", group: "workspace", depth: "advanced", editions: ALL, scope: "personal" },
    { id: "memory", group: "workspace", depth: "advanced", editions: ALL, scope: "personal" },
    { id: "billing", group: "workspace", depth: "advanced", editions: ["cloud"], scope: "personal" },

    { id: "ledger", group: "admin", depth: "advanced", editions: ALL, scope: "admin" },
    { id: "users", group: "admin", depth: "advanced", editions: ALL, scope: "admin" },
    { id: "groups", group: "admin", depth: "advanced", editions: ALL, scope: "admin" },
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

  function config() {
    return window.productConfig || {};
  }

  function edition() {
    var declared = String(config().edition || "").toLowerCase();
    if (declared === "cloud" || declared === "desktop" || declared === "os") {
      return declared;
    }
    if (config().shell_mode === true || config().no_security === true) {
      return "os";
    }
    if (window.GBTAURI || window.__TAURI_INTERNALS__) {
      return "desktop";
    }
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

  function isAdmin() {
    try {
      var user = gbStoreGet("gb-user", {}) || {};
      if (Array.isArray(user.roles) && user.roles.length) {
        return user.roles.some(function (role) {
          return String(role).toLowerCase().indexOf("admin") !== -1;
        });
      }
      if (user.is_admin === true) { return true; }
      if (localStorage.getItem("management_is_admin") === "true") { return true; }
    } catch (e) {   }
    return false;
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
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", ensurePreviewMode, { once: true });
  }
})(window);
