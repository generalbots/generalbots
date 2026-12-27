/* #4594 — DOM helpers for the Cloud identity providers admin screen. */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBAuthProvidersForm = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  function el(id) {
    return typeof document === "undefined" ? null : document.getElementById(id);
  }

  function loginBase() {
    if (typeof window === "undefined") return "";
    return window.GB_LOGIN_URL || (window.location && window.location.origin) || "";
  }

  function formatDate(value) {
    if (typeof window !== "undefined" && window.GBShared &&
        typeof window.GBShared.formatDateTime === "function") {
      return window.GBShared.formatDateTime(value);
    }
    var raw = String(value || "");
    return raw ? raw.slice(0, 16).replace("T", " ") : "";
  }

  function buildRenderHelpers(t, esc, Data, selected) {
    var base = loginBase();
    return {
      t: t,
      esc: esc,
      statusFor: Data.statusFor,
      loginUrl: function (provider) {
        return Data.absoluteLoginUrl(provider.provider, base);
      },
      formatDate: formatDate,
      selected: selected
    };
  }

  function clearTestResult() {
    var node = el("auth-test-result");
    if (!node) return;
    node.hidden = true;
    node.textContent = "";
    delete node.dataset.tone;
  }

  function renderSecretState(provider, helpers) {
    var Render = typeof window !== "undefined" ? window.GBAuthProvidersRender : null;
    if (provider && provider.exists && Render) {
      return Render.renderSecretState(provider, helpers);
    }
    return helpers.t(
      "cloud-auth-providers-error-secret-needs-config",
      "Save the provider configuration before storing its secret."
    );
  }

  function setSecretState(provider, helpers) {
    var node = el("auth-secret-status");
    if (!node) return;
    node.textContent = renderSecretState(provider, helpers);
  }

  function syncCopyTargets(provider, Data) {
    var loginNode = el("auth-login-url");
    var callbackNode = el("auth-callback-url");
    var loginBtn = el("auth-copy-login");
    var callbackBtn = el("auth-copy-callback");
    var base = loginBase();
    var loginUrl = provider ? Data.absoluteLoginUrl(provider.provider, base) : "";
    var redirectInput = el("auth-redirect-uri");
    var fallback = provider ? Data.defaultRedirectUri(provider.provider, base) : "";
    var callbackUrl = redirectInput && redirectInput.value.trim()
      ? redirectInput.value.trim()
      : (provider && provider.redirect_uri) || fallback;
    if (loginNode) loginNode.textContent = loginUrl;
    if (callbackNode) callbackNode.textContent = callbackUrl;
    if (loginBtn) loginBtn.dataset.copyValue = loginUrl;
    if (callbackBtn) callbackBtn.dataset.copyValue = callbackUrl;
  }

  function fillForm(provider, helpers, Data) {
    if (!provider) return;
    var Render = typeof window !== "undefined" ? window.GBAuthProvidersRender : null;
    clearTestResult();
    var providerId = el("auth-provider-id");
    var version = el("auth-expected-version");
    var title = el("auth-detail-title");
    var badge = el("auth-detail-status");
    var enabled = el("auth-enabled");
    var clientId = el("auth-client-id");
    var secret = el("auth-client-secret");
    var tenantField = el("auth-tenant-field");
    var tenant = el("auth-tenant");
    var domains = el("auth-domains");
    var redirect = el("auth-redirect-uri");
    var toggle = el("auth-toggle-btn");
    if (providerId) providerId.value = provider.provider;
    if (version) version.value = provider.exists && provider.version > 0 ? String(provider.version) : "";
    if (title) title.textContent = helpers.t("cloud-auth-providers-editing", "Editing {provider}", { provider: provider.name });
    if (badge) {
      var status = Data.statusFor(provider);
      badge.textContent = Render ? Render.statusLabel(status, helpers) : status;
      badge.className = "auth-badge auth-badge--" + status;
    }
    if (enabled) enabled.checked = provider.enabled === true;
    if (clientId) clientId.value = provider.client_id || "";
    if (secret) secret.value = "";
    if (tenantField) tenantField.hidden = provider.provider !== "microsoft";
    if (tenant) {
      tenant.value = provider.provider === "microsoft" ? (provider.microsoft_tenant || "common") : "";
      tenant.disabled = provider.provider !== "microsoft";
    }
    if (domains) domains.value = Data.formatDomains(provider.allowed_email_domains);
    if (redirect) setRedirectValue(redirect, provider, Data);
    if (toggle) {
      toggle.dataset.provider = provider.provider;
      toggle.dataset.action = provider.enabled ? "disable" : "enable";
      toggle.textContent = provider.enabled
        ? helpers.t("cloud-auth-providers-disable", "Disable provider")
        : helpers.t("cloud-auth-providers-enable", "Enable provider");
    }
    setSecretState(provider, helpers);
    syncCopyTargets(provider, Data);
  }

  function setRedirectValue(redirect, provider, Data) {
    var fallback = Data.defaultRedirectUri(provider.provider, loginBase());
    redirect.value = provider.redirect_uri || fallback;
  }

  function collectForm(providerId) {
    var versionRaw = (el("auth-expected-version") || {}).value || "";
    var version = parseInt(versionRaw, 10);
    return {
      client_id: (el("auth-client-id") || {}).value || "",
      microsoft_tenant: providerId === "microsoft" ? ((el("auth-tenant") || {}).value || "common") : "",
      allowed_email_domains: (el("auth-domains") || {}).value || "",
      redirect_uri: (el("auth-redirect-uri") || {}).value || "",
      enabled: !!((el("auth-enabled") || {}).checked),
      expected_version: isFinite(version) && version > 0 ? version : null
    };
  }

  function fallbackCopy(value) {
    try {
      var area = document.createElement("textarea");
      area.value = value;
      area.setAttribute("readonly", "readonly");
      area.style.position = "fixed";
      area.style.opacity = "0";
      document.body.appendChild(area);
      area.select();
      var ok = document.execCommand && document.execCommand("copy");
      document.body.removeChild(area);
      return !!ok;
    } catch (_) {
      return false;
    }
  }

  function copyText(text) {
    var value = String(text || "");
    if (!value) return Promise.resolve(false);
    if (typeof navigator !== "undefined" && navigator.clipboard &&
        typeof navigator.clipboard.writeText === "function") {
      return navigator.clipboard.writeText(value).then(function () {
        return true;
      }).catch(function () {
        return fallbackCopy(value);
      });
    }
    return Promise.resolve(fallbackCopy(value));
  }

  return {
    el: el,
    loginBase: loginBase,
    formatDate: formatDate,
    buildRenderHelpers: buildRenderHelpers,
    clearTestResult: clearTestResult,
    renderSecretState: renderSecretState,
    setSecretState: setSecretState,
    syncCopyTargets: syncCopyTargets,
    fillForm: fillForm,
    collectForm: collectForm,
    copyText: copyText,
    fallbackCopy: fallbackCopy
  };
});
