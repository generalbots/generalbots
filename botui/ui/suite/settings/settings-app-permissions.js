"use strict";

/* Settings → App permissions: lists the caller's stored consent grants and
   revokes one. The server scopes every query to the session user, so the page
   never needs to send a user id. */
(function () {
  var API = "/api/user/app-permissions";
  var loading = false;
  var generation = 0;

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function token() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (e) { /* shared session unavailable */ }
    return "";
  }

  function headers(extra) {
    var out = extra ? Object.assign({}, extra) : {};
    var value = token();
    if (value) out.Authorization = "Bearer " + value;
    return out;
  }

  async function request(path, options) {
    var response = await fetch(path, Object.assign({
      credentials: "same-origin",
      cache: "no-store",
      headers: headers(options && options.body ? { "Content-Type": "application/json" } : {}),
    }, options || {}));
    var body = await response.json().catch(function () { return {}; });
    if (!response.ok) {
      var error = new Error(body.error || ("HTTP " + response.status));
      error.status = response.status;
      error.code = body.error || "";
      throw error;
    }
    return body;
  }

  function statusNode() {
    return document.getElementById("app-permissions-status");
  }

  function say(message, isError) {
    var node = statusNode();
    if (!node) return;
    node.setAttribute("role", isError ? "alert" : "status");
    node.setAttribute("aria-live", isError ? "assertive" : "polite");
    node.textContent = message || "";
  }

  function setListAnnouncement(list, isError) {
    list.setAttribute("role", isError ? "alert" : "status");
    list.setAttribute("aria-live", isError ? "assertive" : "polite");
  }

  function scopeLabel(scope) {
    var kind = scope && typeof scope === "object" ? String(scope.kind || "") : "";
    if (!kind || kind === "always") return t("settings-app-permissions-scope-always", "Always");
    if (kind === "run") return t("settings-app-permissions-scope-run", "This run");
    if (kind === "workspace") return t("settings-app-permissions-scope-workspace", "This workspace");
    if (kind === "conversation") return t("settings-app-permissions-scope-conversation", "This conversation");
    return kind;
  }

  function stateLabel(row) {
    if (row.granted === false) return t("settings-app-permissions-revoked-status", "Revoked");
    if (row.effective) return t("settings-app-permissions-active", "Active");
    return t("settings-app-permissions-expired", "Expired");
  }

  function expiryLabel(row) {
    var value = row.effective_expires_at !== undefined ? row.effective_expires_at : row.expires_at;
    if (!value) return t("settings-app-permissions-no-expiry", "No expiry");
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    try {
      return t("settings-app-permissions-expires", "Expires {date}", { date: date.toLocaleString() });
    } catch (e) {
      return date.toISOString();
    }
  }

  function add(parent, tag, text, className) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    parent.appendChild(node);
    return node;
  }

  function render(rows) {
    var list = document.getElementById("app-permissions-list");
    if (!list) return;
    setListAnnouncement(list, false);
    list.replaceChildren();
    list.setAttribute("aria-busy", "false");
    if (!rows.length) {
      add(list, "p", t("settings-app-permissions-empty", "No app permissions are stored for your account."), "setting-desc");
      return;
    }
    rows.forEach(function (row) {
      var item = add(list, "div", null, "setting-row");
      item.setAttribute("data-app-permission-id", String(row.id));
      var info = add(item, "div", null, "setting-info");
      add(info, "span", String(row.app_id || ""), "setting-title");
      var detail = String(row.action_class || "") + " · " +
        t("settings-app-permissions-scope", "Scope") + ": " + scopeLabel(row.scope) +
        " · " + expiryLabel(row);
      add(info, "span", detail, "setting-desc");
      add(info, "span", stateLabel(row), "badge");
      var button = add(item, "button", t("settings-app-permissions-revoke", "Revoke"), "btn-secondary btn-sm");
      button.type = "button";
      button.setAttribute("data-revoke-permission", String(row.id));
      button.disabled = row.granted === false;
      button.addEventListener("click", function () { revoke(row, button); });
    });
  }

  async function load(force) {
    var list = document.getElementById("app-permissions-list");
    if (!list || (loading && force !== true)) return;
    var requestId = ++generation;
    loading = true;
    list.setAttribute("aria-busy", "true");
    setListAnnouncement(list, false);
    try {
      var body = await request(API);
      if (requestId !== generation) return;
      if (!Array.isArray(body.permissions) || !body.permissions.every(function (row) {
        return row && typeof row.id === "string" && row.id.trim() &&
          typeof row.app_id === "string" && row.app_id.trim() &&
          typeof row.granted === "boolean" && typeof row.effective === "boolean";
      })) throw new Error("Invalid permissions response");
      render(body.permissions);
    } catch (error) {
      if (requestId !== generation) return;
      list.replaceChildren();
      setListAnnouncement(list, true);
      list.setAttribute("aria-busy", "false");
      if (error.status === 403) {
        add(list, "p", t("settings-app-permissions-denied", "You do not have permission to view app permissions."), "setting-desc");
      } else if (error.status === 401) {
        add(list, "p", t("settings-app-permissions-sign-in", "Sign in again to manage app permissions."), "setting-desc");
      } else {
        add(list, "p", t("settings-app-permissions-error", "App permissions are unavailable right now. Try again."), "setting-desc");
      }
    } finally {
      if (requestId === generation) loading = false;
    }
  }

  async function revoke(row, button) {
    if (!row || !row.id || button.disabled) return;
    button.disabled = true;
    say(t("settings-app-permissions-revoking", "Revoking permission…"), false);
    try {
      var body = await request(API + "/" + encodeURIComponent(String(row.id)), { method: "DELETE" });
      if (body.success !== true || body.removed !== 1) throw new Error("Unconfirmed revocation");
      say(t("settings-app-permissions-revoked", "Permission revoked. The next action will ask for consent again."), false);
      await load(true);
    } catch (error) {
      button.disabled = error.status === 403 || error.status === 401;
      if (error.status === 404) {
        say(t("settings-app-permissions-not-found", "That permission is already gone."), true);
        load(true);
      } else if (error.status === 401) {
        say(t("settings-app-permissions-sign-in", "Sign in again to manage app permissions."), true);
      } else if (error.status === 403) {
        say(t("settings-app-permissions-denied", "You do not have permission to view app permissions."), true);
      } else {
        say(t("settings-app-permissions-revoke-failed", "Could not revoke the permission. Try again."), true);
      }
    }
  }

  function bind() {
    var refresh = document.getElementById("app-permissions-refresh");
    if (refresh && refresh.dataset.bound !== "1") {
      refresh.dataset.bound = "1";
      refresh.addEventListener("click", load);
    }
  }

  function activate() {
    if (!document.getElementById("app-permissions-section")) return;
    bind();
    load();
  }

  window.loadAppPermissionsPanel = activate;

  var previousHook = window.GBSettingsOnSection;
  window.GBSettingsOnSection = function (section) {
    if (typeof previousHook === "function") {
      try { previousHook(section); } catch (e) { /* keep the next hook */ }
    }
    if (section === "app-permissions") activate();
  };

  function onMounted(event) {
    var target = event && (
      (event.detail && (event.detail.elt || event.detail.target)) || event.target);
    if (!target || !((target.matches && target.matches("#app-permissions-section")) ||
        (target.querySelector && target.querySelector("#app-permissions-section")))) return;
    bind();
    var section = document.getElementById("app-permissions-section");
    if (section && (section.classList.contains("active") || window.location.hash === "#app-permissions")) {
      activate();
    }
  }

  document.addEventListener("htmx:afterSwap", onMounted);
  document.addEventListener("htmx:load", onMounted);

  if (document.readyState !== "loading" && document.getElementById("app-permissions-section")) {
    bind();
    if (window.location.hash === "#app-permissions") activate();
  }
  if (window.location.hash === "#app-permissions") {
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", activate);
    else activate();
  }
})();
