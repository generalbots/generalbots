"use strict";

(function (window) {
  var Vault = (window.Vault = window.Vault || {});

  Vault.apiBase = "/api/vault";
  Vault.state?.requests?.abort();
  Vault.state?.passwordPrompt?.abort();
  if (Vault.state?.hideTimer) clearTimeout(Vault.state.hideTimer);
  Vault.emptyState = function () {
    return {
      requests: typeof AbortController === "function" ? new AbortController() : null,
      items: [],
      selectedId: null,
      revealed: null,
      stepUp: null,
      loading: false,
      loadError: null,
      hideTimer: null,
      revealGeneration: 0,
      triageFilter: "",
      pendingUpdate: null
    };
  };
  Vault.state = Vault.emptyState();

  Vault.t = function (key, fallback, params) {
    try {
      if (typeof window.gbT === "function") {
        var value = window.gbT(key, fallback, params);
        if (value) return value;
      }
    } catch (ignore) { /* fall back to English */ }
    return fallback || key;
  };

  Vault.esc = function (value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  };

  Vault.csrfToken = function () {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
        var live = window.GBSecurity.getCsrfToken();
        if (live) return live;
      }
    } catch (ignore) { /* cookie fallback below */ }
    var cookies = String(document.cookie || "").split(";");
    for (var i = 0; i < cookies.length; i++) {
      var cookie = cookies[i].trim();
      if (cookie.indexOf("csrf_token=") === 0) {
        return decodeURIComponent(cookie.substring("csrf_token=".length));
      }
    }
    var meta = document.querySelector('meta[name="csrf-token"]');
    return meta && meta.content ? String(meta.content) : "";
  };

  Vault.sessionKey = function () {
    var user = window.__GB_SESSION__;
    return JSON.stringify([window.GBSession?.credentialVersion?.(), user?.user_id, user?.bot_id,
      window.GBSessionIsolation?.currentScope?.()]);
  };

  Vault.fetchJson = async function (url, options) {
    var target = new URL(url, window.location.origin);
    if (target.origin !== window.location.origin || target.username || target.password ||
        !target.pathname.startsWith("/api/vault/")) throw new Error("Invalid Vault request");
    var owner = Vault.sessionKey();
    var state = Vault.state;
    function checkOwner() {
      if (state.locked || state !== Vault.state || owner !== Vault.sessionKey()) {
        throw new DOMException("Session changed", "AbortError");
      }
    }
    checkOwner();
    var config = options || {};
    var method = String(config.method || "GET").toUpperCase();
    var headers = Object.assign({ "Accept": "application/json" }, config.headers || {});
    if (config.body !== undefined) headers["Content-Type"] = "application/json";
    if (["POST", "PUT", "DELETE", "PATCH"].indexOf(method) !== -1) {
      var csrf = Vault.csrfToken();
      if (!csrf) {
        var missing = new Error("CSRF token is missing");
        missing.code = "csrf_missing";
        throw missing;
      }
      headers["X-CSRF-Token"] = csrf;
    }
    var sender = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch.bind(window.GBSession)
      : window.fetch.bind(window);
    var response = await sender(target.href, {
      cache: "no-store", mode: "same-origin", redirect: "error",
      signal: state.requests?.signal,
      method: method,
      credentials: "same-origin",
      headers: headers,
      body: config.body === undefined ? undefined : JSON.stringify(config.body)
    });
    checkOwner();
    var payload = null;
    try { payload = await response.json(); } catch (ignore) { payload = null; }
    checkOwner();
    if (!response.ok) {
      if (response.status === 401 || response.status === 403) state.stepUp = null;
      var failure = new Error("HTTP " + response.status);
      failure.status = response.status;
      failure.code = payload && payload.code ? payload.code : "";
      throw failure;
    }
    return payload || {};
  };

  Vault.loadHealth = function () {
    return Vault.fetchJson(Vault.apiBase + "/health");
  };

  Vault.loadItems = function (filters) {
    var query = [];
    Object.keys(filters || {}).forEach(function (key) {
      var value = filters[key];
      if (value !== undefined && value !== null && String(value).trim() !== "") {
        query.push(encodeURIComponent(key) + "=" + encodeURIComponent(value));
      }
    });
    return Vault.fetchJson(Vault.apiBase + "/items" + (query.length ? "?" + query.join("&") : ""));
  };

  Vault.getItem = function (id) {
    return Vault.fetchJson(Vault.apiBase + "/items/" + encodeURIComponent(id));
  };

  Vault.stepUp = function (password) {
    return Vault.fetchJson(Vault.apiBase + "/step-up", {
      method: "POST",
      body: { password: password }
    });
  };

  Vault.reveal = function (id, token) {
    return Vault.fetchJson(Vault.apiBase + "/items/" + encodeURIComponent(id) + "/reveal", {
      method: "POST",
      headers: { "X-Vault-Step-Up": token },
      body: {}
    });
  };

  Vault.create = function (body) {
    return Vault.fetchJson(Vault.apiBase + "/items", { method: "POST", body: body });
  };

  Vault.update = function (id, body) {
    return Vault.fetchJson(Vault.apiBase + "/items/" + encodeURIComponent(id), {
      method: "PUT",
      body: body
    });
  };

  Vault.rotate = function (id, token, secret) {
    return Vault.fetchJson(Vault.apiBase + "/items/" + encodeURIComponent(id) + "/rotate", {
      method: "POST",
      headers: { "X-Vault-Step-Up": token },
      body: { secret: secret }
    });
  };

  Vault.share = function (id, userId, role) {
    return Vault.fetchJson(Vault.apiBase + "/items/" + encodeURIComponent(id) + "/share", {
      method: "POST",
      body: { user_id: userId, role: role }
    });
  };

  Vault.remove = function (id) {
    return Vault.fetchJson(Vault.apiBase + "/items/" + encodeURIComponent(id), { method: "DELETE" });
  };

  Vault.importItems = function (items) {
    return Vault.fetchJson(Vault.apiBase + "/import", {
      method: "POST",
      body: { items: items }
    });
  };

  Vault.loadItemEvents = function (id, limit) {
    var query = limit ? "?limit=" + encodeURIComponent(limit) : "";
    return Vault.fetchJson(Vault.apiBase + "/items/" + encodeURIComponent(id) + "/events" + query);
  };

  Vault.loadEvents = function (limit) {
    var query = limit ? "?limit=" + encodeURIComponent(limit) : "";
    return Vault.fetchJson(Vault.apiBase + "/events" + query);
  };

  Vault.loadShares = function (id) {
    return Vault.fetchJson(Vault.apiBase + "/items/" + encodeURIComponent(id) + "/shares");
  };

  Vault.revokeShare = function (id, userId) {
    return Vault.fetchJson(Vault.apiBase + "/items/" + encodeURIComponent(id) +
      "/share/" + encodeURIComponent(userId), { method: "DELETE" });
  };

  Vault.seedFixture = function () {
    return Vault.fetchJson(Vault.apiBase + "/fixture", { method: "POST", body: {} });
  };

  Vault.isAdmin = function () {
    var session = window.__GB_SESSION__;
    if (!session || session.is_authenticated !== true) return false;
    return ["admin", "owner", "superadmin"].includes(String(session.role || "").toLowerCase());
  };

  Vault.formatDate = function (value) {
    if (!value) return Vault.t("vault-never", "Never");
    var date = new Date(value);
    if (isNaN(date.getTime())) return Vault.esc(value);
    try {
      return new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(date);
    } catch (ignore) {
      return date.toISOString().slice(0, 10);
    }
  };

  Vault.categoryLabel = function (value) {
    return Vault.t("vault-category-" + value, value);
  };

  Vault.statusLabel = function (value) {
    return Vault.t("vault-status-" + value, value);
  };

  Vault.environmentLabel = function (value) {
    return Vault.t("vault-environment-" + value, value);
  };

  Vault.statusClass = function (value) {
    return value === "active" ? "is-active" : value === "expired" ? "is-expired" : "is-archived";
  };

  Vault.notify = function (message, kind) {
    // #3524 — `vault-status` is the status filter; announcements use their own
    // live region so a toast can never overwrite the select options.
    var status = document.getElementById(kind === "error" ? "vault-alert" : "vault-live");
    if (status) status.textContent = message;
    if (kind === "error") {
      // A denial must be visible, not only announced to a screen reader.
      var banner = document.getElementById("vault-banner");
      if (banner) {
        banner.hidden = false;
        banner.textContent = message;
      }
    }
    try {
      if (window.GBToasts && typeof window.GBToasts.show === "function") {
        window.GBToasts.show(Vault.t("vault-title", "Vault"), message, kind || "info");
        return;
      }
    } catch (ignore) { /* fall back below */ }
    if (kind === "error") console.error("Vault:", message);
    else console.info("Vault:", message);
  };

  Vault.errorMessage = function (error, fallbackKey, fallback) {
    var code = error && error.code ? String(error.code) : "";
    var known = {
      step_up_failed: ["vault-error-stepup-failed", "The password is not correct. Try again."],
      step_up_unavailable: ["vault-error-stepup-unavailable",
        "Step-up confirmation is unavailable for this account. Use an account with a local password or ask an administrator."],
      step_up_required: ["vault-error-stepup-required", "Confirm your password to continue."],
      step_up_password_required: ["vault-stepup-password-required", "Enter your password to confirm."],
      vault_unavailable: ["vault-error-vault-unavailable",
        "Vault is unavailable. Metadata is still readable; secret actions are disabled."],
      forbidden: ["vault-error-forbidden", "Your role does not allow this action."],
      not_found: ["vault-error-not-found", "The credential was not found or is no longer available."],
      user_not_found: ["vault-error-user-not-found", "No active user matches that user ID."],
      invalid_request: ["vault-error-invalid", "Check the values and try again."],
      vault_item_in_use: ["vault-error-in-use",
        "This credential is still referenced by an integration connection. Remove the connection first; its secret stays in Vault."],
      csrf_missing: ["vault-error-csrf", "Your session security token is missing. Reload the page and try again."]
    };
    if (code && known[code]) return Vault.t(known[code][0], known[code][1]);
    if (error && (error.status === 401 || error.status === 403)) {
      return Vault.t("vault-error-denied",
        "You do not have access to Vault. Ask an administrator for the Vault role.");
    }
    return Vault.t(fallbackKey, fallback);
  };

  Vault.clearReveal = function () {
    // Invalidate any reveal request still in flight so a late response cannot
    // re-render the secret after the drawer was closed or minimized.
    Vault.state.revealGeneration = (Vault.state.revealGeneration || 0) + 1;
    Vault.state.passwordPrompt?.abort();
    Vault.state.revealed = null;
    if (Vault.state.hideTimer) {
      clearTimeout(Vault.state.hideTimer);
      Vault.state.hideTimer = null;
    }
    if (typeof Vault.renderDrawer === "function") Vault.renderDrawer();
  };
})(window);
