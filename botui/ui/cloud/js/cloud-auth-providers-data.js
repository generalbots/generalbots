/* #4594 — Cloud super-admin identity provider API client and pure rules. */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBAuthProvidersData = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var API_BASE = "/api/cloud/admin/auth-providers";
  var PROVIDER_ORDER = ["google", "microsoft"];
  var PROVIDER_NAMES = { google: "Google", microsoft: "Microsoft" };

  var ERROR_KEYS = {
    stale_version: ["cloud-auth-providers-error-stale", "This provider was modified elsewhere. Reload before saving."],
    version_required: ["cloud-auth-providers-error-stale", "This provider was modified elsewhere. Reload before saving."],
    forbidden: ["cloud-auth-providers-error-forbidden", "Platform superadmin access is required."],
    invalid_client_id: ["cloud-auth-providers-error-client-id", "Enter a valid OAuth client ID."],
    invalid_tenant: ["cloud-auth-providers-error-tenant", "Enter common or a tenant UUID."],
    invalid_domain: ["cloud-auth-providers-error-domains", "Enter valid bare email domains separated by commas."],
    invalid_redirect_uri: ["cloud-auth-providers-error-redirect", "Enter an absolute http(s) redirect URI with no fragment."],
    invalid_client_secret: ["cloud-auth-providers-error-secret", "Enter a client secret without control characters."],
    not_found: ["cloud-auth-providers-error-secret-needs-config", "Save the provider configuration before storing its secret."],
    invalid_provider: ["cloud-auth-providers-error-generic", "The request could not be completed."],
    internal_error: ["cloud-auth-providers-error-generic", "The request could not be completed."]
  };

  var TEST_KEYS = {
    ok: ["cloud-auth-providers-test-ok", "Provider discovery document is reachable and valid."],
    missing_secret: ["cloud-auth-providers-test-missing-secret", "Store a client secret in Vault before testing."],
    missing_client_id: ["cloud-auth-providers-test-missing-client-id", "Configure an OAuth client ID before testing."],
    invalid_configuration: ["cloud-auth-providers-test-invalid", "The provider configuration is invalid."],
    provider_unreachable: ["cloud-auth-providers-test-unreachable", "The provider discovery endpoint could not be reached."],
    provider_timeout: ["cloud-auth-providers-test-timeout", "The provider did not answer within the test timeout."],
    provider_rejected: ["cloud-auth-providers-test-rejected", "The provider rejected the discovery request."],
    invalid_response: ["cloud-auth-providers-test-invalid-response", "The provider discovery response was invalid."],
    client_error: ["cloud-auth-providers-test-failed", "The connection test failed."]
  };

  function isKnownProvider(provider) {
    return PROVIDER_ORDER.indexOf(provider) !== -1;
  }

  function trimString(value) {
    return typeof value === "string" ? value.trim() : "";
  }

  function numberOrZero(value) {
    return typeof value === "number" && isFinite(value) ? value : 0;
  }

  function callbackPath(provider) {
    return "/api/cloud/auth/oauth/" + provider + "/callback";
  }

  function loginPath(provider) {
    return "/api/cloud/auth/oauth/" + provider + "/start";
  }

  function defaultRecord(provider) {
    return {
      provider: provider,
      name: PROVIDER_NAMES[provider],
      exists: false,
      enabled: false,
      configured: false,
      usable: false,
      client_id: "",
      microsoft_tenant: provider === "microsoft" ? "common" : null,
      allowed_email_domains: [],
      redirect_uri: "",
      login_url: loginPath(provider),
      callback_path: callbackPath(provider),
      version: 0,
      secret_version: 0,
      updated_by: "",
      updated_at: ""
    };
  }

  /* Keep only explicit, non-secret fields. Unknown API fields are dropped so
   * a future server field can never leak into the DOM by accident. */
  function normalizeProvider(raw, providerId) {
    var id = providerId;
    if (raw && typeof raw === "object" && typeof raw.provider === "string") {
      id = raw.provider.toLowerCase();
    }
    if (!isKnownProvider(id)) return null;
    if (!raw || typeof raw !== "object") return defaultRecord(id);
    var domains = Array.isArray(raw.allowed_email_domains)
      ? raw.allowed_email_domains
          .map(trimString)
          .filter(function (value) { return value.length > 0; })
          .slice(0, 100)
      : [];
    var exists = typeof raw.version === "number" || typeof raw.id === "string";
    return {
      provider: id,
      name: PROVIDER_NAMES[id],
      exists: exists,
      enabled: raw.enabled === true,
      configured: raw.configured === true,
      usable: raw.usable === true,
      client_id: trimString(raw.client_id),
      microsoft_tenant: id === "microsoft"
        ? (trimString(raw.microsoft_tenant) || "common")
        : null,
      allowed_email_domains: domains,
      redirect_uri: trimString(raw.redirect_uri),
      login_url: loginPath(id),
      callback_path: callbackPath(id),
      version: numberOrZero(raw.version),
      secret_version: numberOrZero(raw.secret_version),
      updated_by: trimString(raw.updated_by),
      updated_at: trimString(raw.updated_at)
    };
  }

  function normalizeProviders(payload) {
    var list = payload && Array.isArray(payload.providers) ? payload.providers : [];
    var byProvider = {};
    list.forEach(function (item) {
      if (!item || typeof item !== "object") return;
      var id = typeof item.provider === "string" ? item.provider.toLowerCase() : "";
      if (!isKnownProvider(id)) return;
      var normalized = normalizeProvider(item, id);
      if (normalized) byProvider[id] = normalized;
    });
    return PROVIDER_ORDER.map(function (id) {
      return byProvider[id] || defaultRecord(id);
    });
  }

  function statusFor(provider) {
    if (!provider || !provider.exists) return "not_configured";
    if (!provider.enabled) return "disabled";
    if (!provider.configured || !provider.usable) return "needs_attention";
    return "enabled";
  }

  function parseDomains(raw) {
    if (Array.isArray(raw)) return raw.map(trimString).filter(Boolean);
    return String(raw == null ? "" : raw)
      .split(/[\s,;]+/)
      .map(function (value) { return value.trim().toLowerCase(); })
      .filter(function (value) { return value.length > 0; });
  }

  function formatDomains(domains) {
    return Array.isArray(domains) ? domains.join(", ") : "";
  }

  function defaultRedirectUri(provider, base) {
    if (!isKnownProvider(provider)) return "";
    var origin = trimString(base).replace(/\/+$/, "");
    if (!/^https?:\/\//i.test(origin)) return "";
    return origin + callbackPath(provider);
  }

  function absoluteLoginUrl(provider, base) {
    if (!isKnownProvider(provider)) return "";
    var origin = trimString(base).replace(/\/+$/, "");
    if (!/^https?:\/\//i.test(origin)) return loginPath(provider);
    return origin + loginPath(provider);
  }

  function buildUpsertBody(provider, form) {
    var source = form || {};
    var body = {
      client_id: trimString(source.client_id),
      microsoft_tenant: provider === "microsoft"
        ? (trimString(source.microsoft_tenant) || "common")
        : null,
      allowed_email_domains: parseDomains(source.allowed_email_domains),
      redirect_uri: trimString(source.redirect_uri),
      enabled: source.enabled === true
    };
    if (typeof source.expected_version === "number" && source.expected_version > 0) {
      body.expected_version = source.expected_version;
    }
    return body;
  }

  function buildSecretBody(secret, expectedVersion) {
    var body = { client_secret: String(secret == null ? "" : secret) };
    if (typeof expectedVersion === "number" && expectedVersion > 0) {
      body.expected_version = expectedVersion;
    }
    return body;
  }

  function errorEntry(code) {
    var key = trimString(code).toLowerCase();
    if (Object.prototype.hasOwnProperty.call(ERROR_KEYS, key)) return ERROR_KEYS[key];
    return null;
  }

  function testStatusEntry(status, ok) {
    var key = trimString(status).toLowerCase();
    if (ok === true && key === "ok") return TEST_KEYS.ok;
    if (Object.prototype.hasOwnProperty.call(TEST_KEYS, key)) return TEST_KEYS[key];
    return ok === true ? TEST_KEYS.ok : ["cloud-auth-providers-test-failed", "The connection test failed."];
  }

  function csrfToken() {
    try {
      if (typeof window !== "undefined" && window.GBSecurity &&
          typeof window.GBSecurity.csrfToken === "function") {
        var live = window.GBSecurity.csrfToken();
        if (live) return live;
      }
    } catch (_) { /* security helper unavailable */ }
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (_) {
      return "";
    }
  }

  function authToken() {
    try {
      if (typeof window !== "undefined" && window.GBShared && window.GBShared.auth &&
          typeof window.GBShared.auth.token === "function") {
        var shared = window.GBShared.auth.token({ management: true });
        if (shared) return shared;
      }
    } catch (_) { /* shared auth unavailable */ }
    return "";
  }

  function createClient(fetchImpl) {
    var runFetch = typeof fetchImpl === "function"
      ? fetchImpl
      : (typeof fetch === "function" ? fetch : null);
    function request(path, options) {
      var opts = options || {};
      var method = String(opts.method || "GET").toUpperCase();
      var headers = { Accept: "application/json" };
      var token = authToken();
      if (token) headers.Authorization = "Bearer " + token;
      if (opts.body !== undefined) headers["Content-Type"] = "application/json";
      if (method !== "GET" && method !== "HEAD" && method !== "OPTIONS") {
        var csrf = csrfToken();
        if (csrf) headers["X-CSRF-Token"] = csrf;
      }
      if (!runFetch) {
        return Promise.resolve({ ok: false, status: 0, data: { error: "fetch_unavailable" } });
      }
      var init = { method: method, credentials: "same-origin", headers: headers, cache: "no-store" };
      if (opts.body !== undefined) init.body = JSON.stringify(opts.body);
      if (opts.signal) init.signal = opts.signal;
      return runFetch(API_BASE + path, init).then(function (response) {
        return response.text().then(function (text) {
          var data = {};
          if (text) {
            try { data = JSON.parse(text); }
            catch (_) { data = { message: text }; }
          }
          return { ok: response.ok, status: response.status, data: data || {} };
        });
      }).catch(function () {
        return { ok: false, status: 0, data: { error: "network_error" } };
      });
    }
    return { request: request };
  }

  return {
    API_BASE: API_BASE,
    PROVIDER_ORDER: PROVIDER_ORDER,
    PROVIDER_NAMES: PROVIDER_NAMES,
    ERROR_KEYS: ERROR_KEYS,
    TEST_KEYS: TEST_KEYS,
    isKnownProvider: isKnownProvider,
    callbackPath: callbackPath,
    loginPath: loginPath,
    defaultRecord: defaultRecord,
    normalizeProvider: normalizeProvider,
    normalizeProviders: normalizeProviders,
    statusFor: statusFor,
    parseDomains: parseDomains,
    formatDomains: formatDomains,
    defaultRedirectUri: defaultRedirectUri,
    absoluteLoginUrl: absoluteLoginUrl,
    buildUpsertBody: buildUpsertBody,
    buildSecretBody: buildSecretBody,
    errorEntry: errorEntry,
    testStatusEntry: testStatusEntry,
    createClient: createClient
  };
});
