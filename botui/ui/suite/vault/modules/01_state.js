"use strict";

(function (window) {
  var Vault = (window.Vault = window.Vault || {});

  Vault.apiBase = "/api/vault";
  Vault.state = {
    items: [],
    selectedId: null,
    revealed: null,
    stepUp: null,
    loading: false,
    offset: 0,
    pageSize: 50,
    hasNext: false,
    failed: false,
    healthy: false,
    canImport: false,
    requestId: 0,
    revealId: 0,
    hideTimer: null
  };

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

  Vault.fetchJson = async function (url, options) {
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
    var response = await sender(url, {
      method: method,
      credentials: "same-origin",
      cache: "no-store",
      redirect: "error",
      headers: headers,
      body: config.body === undefined ? undefined : JSON.stringify(config.body)
    });
    var payload = null;
    try { payload = await response.json(); } catch (ignore) { payload = null; }
    if (!response.ok || (!payload && response.status !== 204)) {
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
    if (value === "needs_review") return Vault.t("vault-review", "Needs review");
    if (value === "needs_secret_reentry") return Vault.t("vault-reentry", "Needs secret re-entry");
    return Vault.t("vault-status-" + value, value);
  };

  Vault.environmentLabel = function (value) {
    return Vault.t("vault-environment-" + value, value);
  };

  Vault.statusClass = function (value) {
    if (value === "needs_review" || value === "needs_secret_reentry") return "is-pending";
    return value === "active" ? "is-active" : value === "expired" ? "is-expired" : "is-archived";
  };

  Vault.deniedMessage = function () {
    return Vault.t("vault-error-denied",
      "You do not have access to Vault. Ask an administrator for the Vault role.");
  };

  Vault.notify = function (message, kind) {
    var status = document.getElementById(kind === "error" ? "vault-alert" : "vault-notice");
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
    if (status) status.classList.remove("sr-only");
  };

  Vault.clearReveal = function () {
    // Invalidate pending requests before hiding a revealed value.
    Vault.state.revealId++;
    Vault.state.revealed = null;
    if (Vault.state.hideTimer) {
      clearTimeout(Vault.state.hideTimer);
      Vault.state.hideTimer = null;
    }
    if (typeof Vault.renderDrawer === "function") Vault.renderDrawer();
  };
})(window);
