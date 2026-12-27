/* #4594 — Pure render helpers for the Cloud identity providers screen. */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBAuthProvidersRender = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var STATUS_KEYS = {
    enabled: ["cloud-auth-providers-status-enabled", "Enabled"],
    disabled: ["cloud-auth-providers-status-disabled", "Disabled"],
    needs_attention: ["cloud-auth-providers-status-needs-attention", "Needs attention"],
    not_configured: ["cloud-auth-providers-status-not-configured", "Not configured"]
  };

  var ICONS = {
    google:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" aria-hidden="true" focusable="false">' +
      '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>',
    microsoft:
      '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false">' +
      '<rect x="3" y="3" width="8" height="8" rx="1"/><rect x="13" y="3" width="8" height="8" rx="1"/>' +
      '<rect x="3" y="13" width="8" height="8" rx="1"/><rect x="13" y="13" width="8" height="8" rx="1"/></svg>'
  };

  function tr(helpers, key, fallback, params) {
    var text = fallback;
    if (helpers && typeof helpers.t === "function") {
      text = helpers.t(key, fallback, params);
    }
    if (params && typeof params === "object") {
      text = String(text == null ? fallback : text);
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text == null ? fallback : String(text);
  }

  function esc(helpers, value) {
    if (helpers && typeof helpers.esc === "function") return helpers.esc(value);
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  function statusOf(provider, helpers) {
    if (helpers && typeof helpers.statusFor === "function") {
      return helpers.statusFor(provider);
    }
    if (!provider || !provider.exists) return "not_configured";
    if (!provider.enabled) return "disabled";
    if (!provider.configured || !provider.usable) return "needs_attention";
    return "enabled";
  }

  function statusLabel(status, helpers) {
    var entry = STATUS_KEYS[status] || STATUS_KEYS.not_configured;
    return tr(helpers, entry[0], entry[1]);
  }

  function providerIcon(providerId) {
    return ICONS[providerId] || ICONS.google;
  }

  function loginUrlFor(provider, helpers) {
    if (helpers && typeof helpers.loginUrl === "function") {
      return helpers.loginUrl(provider);
    }
    return provider.login_url || "";
  }

  function updatedSummary(provider, helpers) {
    if (!provider || !provider.exists) {
      return tr(helpers, "cloud-auth-providers-updated-unknown", "No audit changes recorded yet");
    }
    var actor = provider.updated_by ||
      tr(helpers, "cloud-auth-providers-updated-unknown-actor", "Unknown actor");
    var when = provider.updated_at;
    if (when && helpers && typeof helpers.formatDate === "function") {
      when = helpers.formatDate(when);
    }
    if (when) {
      return tr(helpers, "cloud-auth-providers-updated-by", "Updated by {actor} · version {version}", {
        actor: actor,
        version: provider.version
      }) + " · " + when;
    }
    return tr(helpers, "cloud-auth-providers-updated-by", "Updated by {actor} · version {version}", {
      actor: actor,
      version: provider.version
    });
  }

  function copyButton(providerId, kind, value, helpers) {
    if (!value) return "";
    var label = tr(helpers, "cloud-auth-providers-copy", "Copy");
    return '<button type="button" class="auth-copy-btn" data-action="copy" data-provider="' +
      esc(helpers, providerId) + '" data-copy-kind="' + esc(helpers, kind) +
      '" data-copy-value="' + esc(helpers, value) + '" aria-label="' + esc(helpers, label) +
      '">' + esc(helpers, label) + "</button>";
  }

  function renderProviderCard(provider, helpers) {
    var status = statusOf(provider, helpers);
    var statusText = statusLabel(status, helpers);
    var id = provider.provider;
    var name = provider.name || id;
    var loginUrl = loginUrlFor(provider, helpers);
    var redirectUri = provider.redirect_uri || "";
    var clientId = provider.client_id ||
      tr(helpers, "cloud-auth-providers-not-set", "Not configured");
    var secretText = provider.configured
      ? tr(helpers, "cloud-auth-providers-secret-configured", "Stored in Vault (version {version})", {
          version: provider.secret_version
        })
      : tr(helpers, "cloud-auth-providers-secret-not-configured", "Not stored in Vault");
    var editLabel = tr(helpers, "cloud-auth-providers-edit", "Edit");
    var selected = helpers && helpers.selected === id ? " is-selected" : "";
    var loginFact = loginUrl
      ? '<code class="auth-code">' + esc(helpers, loginUrl) + "</code>" +
        copyButton(id, "login", loginUrl, helpers)
      : '<span class="auth-muted">' + esc(helpers, tr(helpers, "cloud-auth-providers-not-set", "Not configured")) + "</span>";
    var redirectFact = redirectUri
      ? '<code class="auth-code">' + esc(helpers, redirectUri) + "</code>" +
        copyButton(id, "redirect", redirectUri, helpers)
      : '<span class="auth-muted">' + esc(helpers, tr(helpers, "cloud-auth-providers-not-set", "Not configured")) + "</span>";
    return '<article class="auth-provider-card' + selected + '" data-provider="' + esc(helpers, id) + '" aria-labelledby="provider-title-' + esc(helpers, id) + '">' +
      '<div class="auth-provider-head">' +
        '<span class="auth-provider-icon" aria-hidden="true">' + providerIcon(id) + "</span>" +
        '<div class="auth-provider-heading">' +
          '<h2 id="provider-title-' + esc(helpers, id) + '">' + esc(helpers, name) + "</h2>" +
          '<span class="auth-badge auth-badge--' + esc(helpers, status) + '">' + esc(helpers, statusText) + "</span>" +
          '<p class="auth-provider-meta">' + esc(helpers, updatedSummary(provider, helpers)) + "</p>" +
        "</div>" +
        '<button type="button" class="btn btn-outline btn-sm auth-edit-btn" data-action="edit" data-provider="' +
          esc(helpers, id) + '">' + esc(helpers, editLabel) + "</button>" +
      "</div>" +
      '<dl class="auth-facts">' +
        '<div class="auth-fact"><dt>' + esc(helpers, tr(helpers, "cloud-auth-providers-client-id-label", "Client ID")) + "</dt>" +
          '<dd><code class="auth-code">' + esc(helpers, clientId) + "</code></dd></div>" +
        '<div class="auth-fact"><dt>' + esc(helpers, tr(helpers, "cloud-auth-providers-secret-label", "Client secret")) + "</dt>" +
          '<dd><span class="auth-secret-state" data-secret-state="' + (provider.configured ? "configured" : "missing") + '">' +
          esc(helpers, secretText) + "</span></dd></div>" +
        '<div class="auth-fact"><dt>' + esc(helpers, tr(helpers, "cloud-auth-providers-login-url-label", "Login button target")) + "</dt>" +
          "<dd>" + loginFact + "</dd></div>" +
        '<div class="auth-fact"><dt>' + esc(helpers, tr(helpers, "cloud-auth-providers-redirect-label", "Redirect URI")) + "</dt>" +
          "<dd>" + redirectFact + "</dd></div>" +
      "</dl>" +
    "</article>";
  }

  function renderList(providers, helpers) {
    var list = Array.isArray(providers) ? providers : [];
    if (!list.length) {
      return '<p class="auth-hint">' +
        esc(helpers, tr(helpers, "cloud-auth-providers-empty", "No identity providers are configured yet.")) +
        "</p>";
    }
    return list.map(function (provider) {
      return renderProviderCard(provider, helpers);
    }).join("");
  }

  function renderSecretState(provider, helpers) {
    if (provider && provider.configured) {
      return tr(helpers, "cloud-auth-providers-secret-configured", "Stored in Vault (version {version})", {
        version: provider.secret_version
      });
    }
    return tr(helpers, "cloud-auth-providers-secret-not-configured", "Not stored in Vault");
  }

  function renderTestResult(providerName, result, helpers) {
    if (!result) return "";
    var ok = result.ok === true;
    var key = "cloud-auth-providers-test-failed";
    var fallback = "The connection test failed.";
    var status = String(result.status || "").toLowerCase();
    if (ok && status === "ok") {
      key = "cloud-auth-providers-test-ok";
      fallback = "Provider discovery document is reachable and valid.";
    } else if (status === "missing_secret") {
      key = "cloud-auth-providers-test-missing-secret";
      fallback = "Store a client secret in Vault before testing.";
    } else if (status === "missing_client_id") {
      key = "cloud-auth-providers-test-missing-client-id";
      fallback = "Configure an OAuth client ID before testing.";
    } else if (status === "invalid_configuration") {
      key = "cloud-auth-providers-test-invalid";
      fallback = "The provider configuration is invalid.";
    } else if (status === "provider_unreachable") {
      key = "cloud-auth-providers-test-unreachable";
      fallback = "The provider discovery endpoint could not be reached.";
    } else if (status === "provider_timeout") {
      key = "cloud-auth-providers-test-timeout";
      fallback = "The provider did not answer within the test timeout.";
    } else if (status === "provider_rejected") {
      key = "cloud-auth-providers-test-rejected";
      fallback = "The provider rejected the discovery request.";
    } else if (status === "invalid_response") {
      key = "cloud-auth-providers-test-invalid-response";
      fallback = "The provider discovery response was invalid.";
    }
    var prefix = providerName
      ? tr(helpers, "cloud-auth-providers-test-provider", "{provider}: ", { provider: providerName })
      : "";
    return {
      ok: ok,
      tone: ok ? "ok" : "error",
      text: prefix + tr(helpers, key, fallback)
    };
  }

  return {
    STATUS_KEYS: STATUS_KEYS,
    ICONS: ICONS,
    providerIcon: providerIcon,
    statusOf: statusOf,
    statusLabel: statusLabel,
    updatedSummary: updatedSummary,
    renderProviderCard: renderProviderCard,
    renderList: renderList,
    renderSecretState: renderSecretState,
    renderTestResult: renderTestResult
  };
});
