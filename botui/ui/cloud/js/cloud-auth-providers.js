/* #4594 — Cloud super-admin Authentication → Identity providers controller. */
(function () {
  "use strict";

  var Data = window.GBAuthProvidersData;
  var Render = window.GBAuthProvidersRender;
  var Form = window.GBAuthProvidersForm;
  if (!Data || !Render || !Form) return;

  var state = {
    providers: [],
    selected: "google",
    loading: false,
    busy: false,
    testBusy: false,
    testResult: null,
    retriedAuth: false,
    busyFields: null
  };
  var client = Data.createClient();

  function el(id) { return Form.el(id); }

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    if (params && typeof params === "object") {
      text = String(text == null ? "" : text);
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text == null ? fallback : text;
  }

  function esc(value) {
    if (typeof window.escapeHtml === "function") return window.escapeHtml(value);
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  function renderHelpers() {
    return Form.buildRenderHelpers(t, esc, Data, state.selected);
  }

  function announce(message, tone) {
    var node = el("auth-status");
    if (!node) return;
    node.textContent = message || "";
    node.dataset.tone = tone || "info";
  }

  function setBusy(busy) {
    state.busy = busy === true;
    if (state.busy) {
      state.testResult = null;
      Form.clearTestResult();
    }
    ["auth-save-btn", "auth-secret-btn", "auth-test-btn", "auth-toggle-btn", "auth-reload-btn", "auth-reset-btn"].forEach(function (id) {
      var button = el(id);
      if (button && state.busy) button.disabled = true;
    });
    var form = el("provider-form");
    if (form) {
      if (state.busy) {
        form.setAttribute("aria-busy", "true");
        if (!state.busyFields && typeof form.querySelectorAll === "function") {
          state.busyFields = Array.prototype.map.call(
            form.querySelectorAll("input:not([type='hidden']), select, textarea"),
            function (field) {
              var wasDisabled = field.disabled;
              field.disabled = true;
              return { field: field, disabled: wasDisabled };
            }
          );
        }
      } else {
        form.removeAttribute("aria-busy");
        if (state.busyFields) {
          state.busyFields.forEach(function (entry) { entry.field.disabled = entry.disabled; });
          state.busyFields = null;
        }
      }
    }
    if (!state.busy) refreshActionAvailability();
  }

  function refreshActionAvailability() {
    var provider = currentProvider();
    var exists = !!(provider && provider.exists);
    var saveBtn = el("auth-save-btn");
    var secretBtn = el("auth-secret-btn");
    var testBtn = el("auth-test-btn");
    var toggleBtn = el("auth-toggle-btn");
    var reloadBtn = el("auth-reload-btn");
    if (reloadBtn) reloadBtn.disabled = state.busy || state.loading || state.testBusy;
    if (saveBtn) saveBtn.disabled = state.busy;
    if (secretBtn) secretBtn.disabled = state.busy || !exists;
    if (testBtn) testBtn.disabled = state.busy || state.testBusy || !exists;
    if (toggleBtn) {
      toggleBtn.hidden = !exists;
      toggleBtn.disabled = state.busy || !exists;
    }
    var resetBtn = el("auth-reset-btn");
    if (resetBtn) resetBtn.disabled = state.busy;
  }

  function currentProvider() {
    for (var i = 0; i < state.providers.length; i += 1) {
      if (state.providers[i].provider === state.selected) return state.providers[i];
    }
    return null;
  }

  function replaceProvider(raw, fallbackId) {
    if (!raw || typeof raw !== "object") return;
    var normalized = Data.normalizeProvider(raw, fallbackId);
    if (!normalized) return;
    state.providers = state.providers.map(function (item) {
      return item.provider === normalized.provider ? normalized : item;
    });
  }

  function renderList() {
    var list = el("provider-list");
    if (!list) return;
    list.innerHTML = Render.renderList(state.providers, renderHelpers());
  }

  function showDenied() {
    var denied = el("auth-denied");
    var area = el("auth-admin-area");
    state.providers = [];
    state.testResult = null;
    Form.clearTestResult();
    var form = el("provider-form");
    if (form) form.reset();
    var list = el("provider-list");
    if (list) list.replaceChildren();
    var secret = el("auth-client-secret");
    if (secret) secret.value = "";
    if (denied) denied.hidden = false;
    if (area) area.hidden = true;
    announce(t("cloud-auth-providers-superadmin-required", "Platform superadmin access is required to manage sign-in providers."), "error");
  }

  function showAdminArea() {
    var denied = el("auth-denied");
    var area = el("auth-admin-area");
    if (denied) denied.hidden = true;
    if (area) area.hidden = false;
  }

  function errorMessage(result) {
    var data = result && result.data ? result.data : {};
    var status = result && result.status ? result.status : 0;
    if (status === 401 || status === 403) {
      return t("cloud-auth-providers-error-forbidden", "Platform superadmin access is required.");
    }
    var code = typeof data.error === "string" ? data.error : "";
    var entry = Data.errorEntry(code);
    if (entry) return t(entry[0], entry[1]);
    if (status === 0) {
      return t("cloud-auth-providers-error-network", "The service could not be reached. Check your connection and try again.");
    }
    return t("cloud-auth-providers-error-generic", "The request could not be completed.");
  }

  function handleFailure(result) {
    if (result && (result.status === 401 || result.status === 403)) {
      showDenied();
      return;
    }
    announce(errorMessage(result), "error");
  }

  function fillForm(provider) {
    Form.fillForm(provider, renderHelpers(), Data);
    refreshActionAvailability();
  }

  function renderTestOutcome(outcome) {
    var node = el("auth-test-result");
    if (!node) return;
    node.hidden = false;
    node.textContent = outcome.text;
    node.dataset.tone = outcome.tone;
  }

  function selectProvider(providerId, focusDetail) {
    if (!Data.isKnownProvider(providerId)) return;
    if (state.busy || state.loading) return;
    state.selected = providerId;
    state.testResult = null;
    Form.clearTestResult();
    renderList();
    fillForm(currentProvider());
    if (focusDetail) {
      var title = el("auth-detail-title");
      if (title && typeof title.focus === "function") title.focus();
    }
  }

  function load() {
    if (state.loading || state.busy || state.testBusy) return Promise.resolve();
    state.loading = true;
    setBusy(true);
    return client.request("", { method: "GET" }).then(function (result) {
      state.loading = false;
      setBusy(false);
      if (!result.ok) {
        if (result.status === 401 && !state.retriedAuth &&
            (window.location.hostname === "localhost" || window.location.hostname === "127.0.0.1")) {
          state.retriedAuth = true;
          window.setTimeout(load, 500);
          return;
        }
        if (result.status === 401 || result.status === 403) showDenied();
        else announce(errorMessage(result), "error");
        return;
      }
      showAdminArea();
      state.providers = Data.normalizeProviders(result.data);
      if (!Data.isKnownProvider(state.selected)) state.selected = "google";
      renderList();
      fillForm(currentProvider());
      announce(t("cloud-auth-providers-loaded", "Identity providers loaded."), "info");
    }).catch(function () {
      state.loading = false;
      setBusy(false);
      announce(t("cloud-auth-providers-error-load", "Could not load identity providers."), "error");
    });
  }

  function handleSave(event) {
    if (event) event.preventDefault();
    if (state.busy) return;
    var providerId = (el("auth-provider-id") || {}).value || state.selected;
    if (!Data.isKnownProvider(providerId)) return;
    var body = Data.buildUpsertBody(providerId, Form.collectForm(providerId));
    setBusy(true);
    client.request("/" + encodeURIComponent(providerId), { method: "PUT", body: body }).then(function (result) {
      setBusy(false);
      if (!result.ok) {
        handleFailure(result);
        return;
      }
      replaceProvider(result.data && result.data.provider || body, providerId);
      renderList();
      fillForm(currentProvider());
      announce(t("cloud-auth-providers-saved", "Provider configuration saved."), "ok");
    }).catch(function () {
      setBusy(false);
      announce(t("cloud-auth-providers-error-save", "Could not save the provider."), "error");
    });
  }

  function handleSecret() {
    if (state.busy) return;
    var provider = currentProvider();
    var input = el("auth-client-secret");
    if (!provider || !provider.exists) {
      announce(t("cloud-auth-providers-error-secret-needs-config", "Save the provider configuration before storing its secret."), "error");
      return;
    }
    var secret = input ? input.value : "";
    if (!secret || !secret.trim()) {
      announce(t("cloud-auth-providers-error-secret-required", "Enter a client secret before saving."), "error");
      if (input && typeof input.focus === "function") input.focus();
      return;
    }
    if (input) input.value = "";
    var body = Data.buildSecretBody(secret, provider.version);
    setBusy(true);
    client.request("/" + encodeURIComponent(provider.provider) + "/secret", { method: "POST", body: body }).then(function (result) {
      setBusy(false);
      if (!result.ok) {
        handleFailure(result);
        return;
      }
      replaceProvider(result.data && result.data.provider, provider.provider);
      renderList();
      fillForm(currentProvider());
      announce(t("cloud-auth-providers-saved-secret", "Client secret saved in Vault."), "ok");
    }).catch(function () {
      setBusy(false);
      announce(t("cloud-auth-providers-error-save", "Could not save the provider."), "error");
    });
  }

  function handleTest() {
    if (state.busy || state.testBusy) return;
    var provider = currentProvider();
    if (!provider || !provider.exists) {
      announce(t("cloud-auth-providers-error-test", "Could not test the provider."), "error");
      return;
    }
    state.testBusy = true;
    state.testResult = null;
    Form.clearTestResult();
    refreshActionAvailability();
    var button = el("auth-test-btn");
    if (button) button.textContent = t("cloud-auth-providers-testing", "Testing provider discovery…");
    client.request("/" + encodeURIComponent(provider.provider) + "/test", { method: "POST" }).then(function (result) {
      state.testBusy = false;
      if (button) button.textContent = t("cloud-auth-providers-test", "Test connection");
      refreshActionAvailability();
      if (result.status === 401 || result.status === 403) return showDenied();
      if (currentProvider() !== provider) return;
      if (!result.ok) return handleFailure(result);
      state.testResult = result.data || {};
      var outcome = Render.renderTestResult(provider.name, state.testResult, renderHelpers());
      renderTestOutcome(outcome);
      announce(outcome.text, outcome.tone);
      refreshActionAvailability();
    }).catch(function () {
      state.testBusy = false;
      if (button) button.textContent = t("cloud-auth-providers-test", "Test connection");
      refreshActionAvailability();
      if (currentProvider() === provider) announce(t("cloud-auth-providers-error-test", "Could not test the provider."), "error");
    });
  }

  function handleToggle() {
    if (state.busy) return;
    var provider = currentProvider();
    if (!provider || !provider.exists) return;
    var action = provider.enabled ? "disable" : "enable";
    setBusy(true);
    client.request("/" + encodeURIComponent(provider.provider) + "/" + action, {
      method: "POST",
      body: { expected_version: provider.version }
    }).then(function (result) {
      setBusy(false);
      if (!result.ok) {
        handleFailure(result);
        return;
      }
      replaceProvider(result.data && result.data.provider, provider.provider);
      renderList();
      fillForm(currentProvider());
      announce(
        provider.enabled
          ? t("cloud-auth-providers-disabled", "Provider disabled.")
          : t("cloud-auth-providers-enabled", "Provider enabled."),
        "ok"
      );
    }).catch(function () {
      setBusy(false);
      announce(t("cloud-auth-providers-error-save", "Could not save the provider."), "error");
    });
  }

  function handleCopy(button) {
    if (!button) return;
    Form.copyText(button.dataset.copyValue || "").then(function (ok) {
      announce(
        ok
          ? t("cloud-auth-providers-copied", "Copied to clipboard.")
          : t("cloud-auth-providers-copy-failed", "Could not copy. Select the value and copy it manually."),
        ok ? "ok" : "error"
      );
    });
  }

  function wireEvents() {
    var form = el("provider-form");
    if (form) form.addEventListener("submit", handleSave);
    var secretBtn = el("auth-secret-btn");
    if (secretBtn) secretBtn.addEventListener("click", handleSecret);
    var testBtn = el("auth-test-btn");
    if (testBtn) testBtn.addEventListener("click", handleTest);
    var toggleBtn = el("auth-toggle-btn");
    if (toggleBtn) toggleBtn.addEventListener("click", handleToggle);
    var reloadBtn = el("auth-reload-btn");
    if (reloadBtn) reloadBtn.addEventListener("click", function () { load(); });
    var resetBtn = el("auth-reset-btn");
    if (resetBtn) resetBtn.addEventListener("click", function () { fillForm(currentProvider()); });
    var redirect = el("auth-redirect-uri");
    if (redirect) redirect.addEventListener("input", function () { Form.syncCopyTargets(currentProvider(), Data); });
    var list = el("provider-list");
    if (list) {
      list.addEventListener("click", function (event) {
        var target = event.target && event.target.closest ? event.target.closest("[data-action]") : null;
        if (!target) return;
        var action = target.getAttribute("data-action");
        if (action === "edit") selectProvider(target.getAttribute("data-provider"), true);
        else if (action === "copy") handleCopy(target);
      });
    }
    Array.prototype.forEach.call(document.querySelectorAll("[data-action='copy']"), function (button) {
      if (button.closest("#provider-list")) return;
      button.addEventListener("click", function () { handleCopy(button); });
    });
    window.addEventListener("localeChanged", function () {
      renderList();
      fillForm(currentProvider());
      if (state.testResult && currentProvider()) {
        renderTestOutcome(Render.renderTestResult(currentProvider().name, state.testResult, renderHelpers()));
      }
    });
  }

  function init() {
    if (!el("auth-admin-area")) return;
    wireEvents();
    load();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
