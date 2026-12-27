"use strict";

/*
 * #4593 — Google/Microsoft OIDC buttons rendered from the public provider
 * discovery endpoint. Password sign-in stays available; no token or secret is
 * ever rendered here, and only enabled sanitized providers are shown.
 */
(function () {
  var PROVIDERS = {
    google: {
      labelKey: "login-oauth-google",
      label: "Continue with Google",
      icon: "google"
    },
    microsoft: {
      labelKey: "login-oauth-microsoft",
      label: "Continue with Microsoft",
      icon: "microsoft"
    }
  };

  var ERROR_KEYS = {
    access_denied: ["login-oauth-cancelled", "Sign-in was cancelled."],
    provider_denied: ["login-oauth-denied", "The provider denied the sign-in request."],
    email_unverified: [
      "login-oauth-email-unverified",
      "Your provider email address is not verified. Verify it with the provider and try again."
    ],
    account_not_linked: [
      "login-oauth-account-not-linked",
      "No active General Bots account matches this verified email. Create an account or sign in with your password."
    ],
    account_disabled: [
      "login-oauth-account-disabled",
      "This account is disabled. Contact your administrator."
    ],
    account_conflict: [
      "login-oauth-account-conflict",
      "This provider identity is already linked to another account."
    ],
    invalid_state: [
      "login-oauth-invalid-state",
      "Your sign-in session expired or could not be verified. Start again."
    ],
    provider_unavailable: [
      "login-oauth-provider-unavailable",
      "This sign-in provider is not available."
    ],
    tenant_not_allowed: [
      "login-oauth-tenant-not-allowed",
      "This organisation is not allowed to use this sign-in provider."
    ],
    invalid_token: [
      "login-oauth-invalid-token",
      "The provider response could not be verified. Try again."
    ],
    signin_failed: [
      "login-oauth-error",
      "Could not complete sign-in. Try again."
    ]
  };

  var ICONS = {
    google:
      '<svg class="auth-provider-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true" focusable="false">' +
      '<path d="M21 12.2A9 9 0 1 1 18.4 5.7"/><path d="M21 12.2h-9"/><path d="M21 12.2a9 9 0 0 1-.6 3.2"/></svg>',
    microsoft:
      '<svg class="auth-provider-icon" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false">' +
      '<rect x="3" y="3" width="8" height="8" rx="1"/><rect x="13" y="3" width="8" height="8" rx="1"/>' +
      '<rect x="3" y="13" width="8" height="8" rx="1"/><rect x="13" y="13" width="8" height="8" rx="1"/></svg>'
  };

  function t(key, fallback) {
    try {
      if (typeof window !== "undefined" && typeof window.gbT === "function") {
        return window.gbT(key, fallback);
      }
    } catch (_) {}
    return fallback;
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function expectedStartUrl(providerId) {
    return "/api/cloud/auth/oauth/" + providerId + "/start";
  }

  function sanitizeStartUrl(providerId, raw) {
    if (!Object.prototype.hasOwnProperty.call(PROVIDERS, providerId)) return "";
    if (typeof raw !== "string") return "";
    var expected = expectedStartUrl(providerId);
    return raw === expected ? raw : "";
  }

  function sanitizeProviders(list) {
    if (!Array.isArray(list)) return [];
    var seen = {};
    var out = [];
    list.forEach(function (item) {
      if (!item || typeof item !== "object") return;
      var id = String(item.id == null ? "" : item.id).trim().toLowerCase();
      if (!Object.prototype.hasOwnProperty.call(PROVIDERS, id) || seen[id]) return;
      var startUrl = sanitizeStartUrl(id, item.start_url);
      if (!startUrl) return;
      seen[id] = true;
      out.push({
        id: id,
        name: PROVIDERS[id].label,
        labelKey: PROVIDERS[id].labelKey,
        fallback: PROVIDERS[id].label,
        start_url: startUrl
      });
    });
    return out;
  }

  function errorEntry(code) {
    var key = typeof code === "string" ? code.trim().toLowerCase() : "";
    if (Object.prototype.hasOwnProperty.call(ERROR_KEYS, key)) return ERROR_KEYS[key];
    if (!key) return null;
    return ERROR_KEYS.signin_failed;
  }

  function errorMessage(code) {
    var entry = errorEntry(code);
    if (!entry) return "";
    return t(entry[0], entry[1]);
  }

  function showError(container, live, text) {
    if (container) {
      container.textContent = text || "";
      container.style.display = text ? "block" : "none";
    }
    if (live) live.textContent = "";
  }

  function consumeErrorFromQuery() {
    try {
      var url = new URL(window.location.href);
      var code = url.searchParams.get("oauth_error");
      if (code === null) return "";
      url.searchParams.delete("oauth_error");
      var next = url.pathname + (url.search ? url.search : "") + (url.hash || "");
      if (window.history && typeof window.history.replaceState === "function") {
        window.history.replaceState(null, "", next);
      }
      return code;
    } catch (_) {
      return "";
    }
  }

  function makeButton(provider) {
    var button = document.createElement("button");
    button.type = "button";
    button.className = "auth-provider-btn";
    button.setAttribute("data-provider", provider.id);
    if (ICONS[provider.id]) {
      button.innerHTML = ICONS[provider.id];
    }
    var label = document.createElement("span");
    label.className = "auth-provider-label";
    label.textContent = t(provider.labelKey, provider.fallback);
    button.appendChild(label);
    return { button: button, label: label };
  }

  function renderProviderButtons(slot, divider, providers) {
    if (!slot) return;
    slot.textContent = "";
    if (!providers.length) {
      slot.hidden = true;
      if (divider) divider.hidden = true;
      return;
    }
    slot.hidden = false;
    if (divider) divider.hidden = false;
    var busy = false;
    var buttons = [];
    providers.forEach(function (provider) {
      var created = makeButton(provider);
      created.button.addEventListener("click", function () {
        if (busy) return;
        busy = true;
        buttons.forEach(function (entry) {
          entry.button.disabled = true;
        });
        created.button.classList.add("is-busy");
        created.button.setAttribute("aria-busy", "true");
        created.label.textContent = t("login-oauth-loading", "Redirecting…");
        var live = byId("login-live");
        if (live) live.textContent = created.label.textContent;
        var suffix = "";
        try {
          var query = new URLSearchParams(window.location.search);
          query.delete("oauth_error");
          suffix = query.toString();
        } catch (_) {
          suffix = "";
        }
        window.location.assign(provider.start_url + (suffix ? "?" + suffix : ""));
      });
      buttons.push(created);
      slot.appendChild(created.button);
    });
    var reset = function () {
      busy = false;
      buttons.forEach(function (entry) {
        entry.button.disabled = false;
        entry.button.classList.remove("is-busy");
        entry.button.removeAttribute("aria-busy");
        entry.label.textContent = t(
          PROVIDERS[entry.button.getAttribute("data-provider")].labelKey,
          PROVIDERS[entry.button.getAttribute("data-provider")].label
        );
      });
    };
    if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
      window.addEventListener("pageshow", reset);
    }
  }

  function loadProviders(slot, divider) {
    if (typeof window.fetch !== "function") return;
    var controller = typeof AbortController === "function" ? new AbortController() : null;
    var options = {
      method: "GET",
      credentials: "same-origin",
      cache: "no-store",
      headers: { Accept: "application/json" }
    };
    var timer = 0;
    if (controller) {
      options.signal = controller.signal;
      timer = setTimeout(function () {
        try { controller.abort(); } catch (_) {}
      }, 10000);
    }
    fetch("/api/cloud/auth/providers", options)
      .then(function (response) {
        if (timer) clearTimeout(timer);
        if (!response.ok) return null;
        return response.json();
      })
      .then(function (payload) {
        var providers = sanitizeProviders(payload && payload.providers);
        renderProviderButtons(slot, divider, providers);
      })
      .catch(function () {
        if (timer) clearTimeout(timer);
        renderProviderButtons(slot, divider, []);
      });
  }

  function init() {
    var errorNode = byId("login-error");
    var live = byId("login-live");
    var code = consumeErrorFromQuery();
    if (code) {
      showError(errorNode, live, errorMessage(code));
    }
    loadProviders(byId("login-provider-slot"), byId("login-or-divider"));
  }

  if (typeof module !== "undefined" && module.exports) {
    module.exports = {
      PROVIDERS: PROVIDERS,
      ERROR_KEYS: ERROR_KEYS,
      sanitizeStartUrl: sanitizeStartUrl,
      sanitizeProviders: sanitizeProviders,
      errorEntry: errorEntry,
      errorMessage: errorMessage
    };
  }
  if (typeof window !== "undefined") {
    window.__gbLoginOidc = {
      sanitizeProviders: sanitizeProviders,
      errorEntry: errorEntry,
      errorMessage: errorMessage
    };
  }
  if (typeof document !== "undefined" && typeof window !== "undefined") {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", init);
    } else {
      init();
    }
  }
})();
