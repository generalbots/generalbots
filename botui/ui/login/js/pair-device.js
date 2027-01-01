"use strict";

/*
 * #4638 — Login device pairing: redeem the QR/device code generated from an
 * already signed-in General Bots page. The claim only sets the HttpOnly
 * session cookie; no token is written to localStorage or the URL.
 */
(function () {
  var TIMEOUT_MS = 20000;
  var ERROR_KEYS = {
    "pairing-invalid-code": ["login-pair-error-invalid", "This pairing code is invalid or already used."],
    "pairing-code-expired": ["login-pair-error-expired", "This pairing code expired. Generate a new one from your signed-in device."],
    "pairing-unavailable": ["login-pair-error-unavailable", "Pairing is unavailable right now."],
    "pairing-code-used": ["login-pair-error-invalid", "This pairing code is invalid or already used."],
    "pairing-request-denied": ["login-pair-error-denied", "This pairing request was denied. Generate a new code on your signed-in device."],
    "pairing-request-cancelled": ["login-pair-error-cancelled", "This pairing request was cancelled. Generate a new code on your signed-in device."],
    "pairing-not-approved": ["login-pair-error-not-approved", "This pairing request is still waiting for approval on your signed-in device."],
    "pairing-invalid-state": ["login-pair-error-invalid-state", "This pairing request is no longer active."],
    "pairing-cross-origin": ["login-pair-error-cross-origin", "Confirm this pairing from the General Bots login page."],
  };
  var state = { busy: false, status: null, purpose: "login" };

  function t(key, fallback, params) {
    return typeof window.gbT === "function"
      ? window.gbT(key, fallback, params)
      : String(fallback || "");
  }

  function fill(text, params) {
    return String(text).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (match, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match;
    });
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function normalizeCode(value) {
    return String(value == null ? "" : value)
      .replace(/[^A-Za-z0-9]/g, "")
      .toUpperCase();
  }

  function formatCode(value) {
    var normalized = normalizeCode(value);
    var parts = [];
    for (var i = 0; i < normalized.length; i += 4) {
      parts.push(normalized.slice(i, i + 4));
    }
    return parts.join("-");
  }

  function deviceLabel() {
    try {
      var ua = String((typeof navigator !== "undefined" && navigator.userAgent) || "");
      var platform = String(
        (typeof navigator !== "undefined" &&
          ((navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform)) ||
        ""
      ).trim();
      var browser = /Edg\//.test(ua)
        ? "Edge"
        : /Firefox\//.test(ua)
          ? "Firefox"
          : /Chrome\//.test(ua)
            ? "Chrome"
            : /Safari\//.test(ua)
              ? "Safari"
              : "";
      var label = [platform, browser].filter(Boolean).join(" ").slice(0, 120);
      return label || "Browser";
    } catch (_) {
      return "Browser";
    }
  }

  function deviceMetadata() {
    var platform = "";
    var name = "";
    try {
      if (window.navigator) {
        platform = String(window.navigator.platform || "");
        name = String(
          (window.navigator.userAgentData && window.navigator.userAgentData.platform) ||
            platform
        );
      }
    } catch (_) {
      /* navigator unavailable */
    }
    return {
      device_name: name.slice(0, 120),
      platform: platform.slice(0, 120),
    };
  }

  function localized(key, fallback, params) {
    var values = params || {};
    return fill(t(key, fallback, values), values);
  }

  function setStatus(kind, text, source) {
    var node = byId("pair-device-status");
    if (node) {
      node.hidden = !text;
      node.setAttribute("data-kind", kind || "info");
      node.textContent = text || "";
    }
    state.status = text ? { kind: kind || "info", text: text, source: source || null } : null;
  }

  function setLocalizedStatus(kind, key, fallback, params) {
    var values = params || {};
    var text = localized(key, fallback, values);
    setStatus(kind, text, { key: key, fallback: fallback, params: values });
    return text;
  }

  function refreshLocale() {
    var submit = byId("pair-device-submit");
    if (submit) {
      submit.textContent = state.busy
        ? t("login-pair-signing-in", "Pairing this device…")
        : t("login-pair-submit", "Pair this device");
    }
    if (!state.status || !state.status.source) return;
    var node = byId("pair-device-status");
    if (!node) return;
    if (node.textContent !== state.status.text) return;
    var source = state.status.source;
    var text = localized(source.key, source.fallback, source.params);
    node.hidden = false;
    node.setAttribute("data-kind", state.status.kind);
    node.textContent = text;
    state.status.text = text;
  }

  function openPanel(open) {
    var panel = byId("pair-device-panel");
    var toggle = byId("pair-device-toggle");
    if (panel) panel.hidden = !open;
    if (toggle) toggle.setAttribute("aria-expanded", open ? "true" : "false");
    if (open) {
      var input = byId("pair-device-code");
      if (input && !input.disabled) input.focus();
    }
  }

  function errorDescriptor(error) {
    if (!error) {
      return {
        key: "login-pair-error-failed",
        fallback: "Could not pair this device. Try again.",
        params: {},
      };
    }
    if (error.name === "AbortError") {
      return {
        key: "login-error-timeout",
        fallback: "The sign-in request timed out. Try again.",
        params: {},
      };
    }
    if (error.code && Object.prototype.hasOwnProperty.call(ERROR_KEYS, error.code)) {
      var entry = ERROR_KEYS[error.code];
      return { key: entry[0], fallback: entry[1], params: {} };
    }
    if (error.network) {
      return {
        key: "login-error-network",
        fallback: "Network error: {error}",
        params: { error: error.message || "" },
      };
    }
    if (error.status >= 500) {
      return {
        key: "login-pair-error-unavailable",
        fallback: "Pairing is unavailable right now.",
        params: {},
      };
    }
    return {
      key: "login-pair-error-failed",
      fallback: "Could not pair this device. Try again.",
      params: {},
    };
  }

  function claimCode(rawCode) {
    var code = normalizeCode(rawCode);
    var submit = byId("pair-device-submit");
    if (!code) {
      setLocalizedStatus(
        "error",
        "login-pair-error-empty",
        "Enter the pairing code shown on your signed-in device."
      );
      return Promise.resolve(false);
    }
    if (!/^[A-Z0-9]{12}$/.test(code)) {
      setLocalizedStatus(
        "error",
        "login-pair-error-invalid",
        "This pairing code is invalid or already used."
      );
      var invalidInput = byId("pair-device-code");
      if (invalidInput && typeof invalidInput.focus === "function") invalidInput.focus();
      return Promise.resolve(false);
    }
    if (state.busy) return Promise.resolve(false);
    state.busy = true;
    setLocalizedStatus("info", "login-pair-signing-in", "Pairing this device…");
    if (submit) {
      submit.disabled = true;
      submit.classList.add("is-busy");
      submit.textContent = t("login-pair-signing-in", "Pairing this device…");
    }
    var cancel = byId("pair-device-cancel");
    if (cancel) cancel.disabled = true;
    var controller = typeof AbortController === "function" ? new AbortController() : null;
    var timer = controller ? setTimeout(function () {
      try { controller.abort(); } catch (e) { /* already aborted */ }
    }, TIMEOUT_MS) : 0;
    var metadata = deviceMetadata();
    var options = {
      method: "POST",
      credentials: "same-origin",
      cache: "no-store",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        code: code,
        device_label: deviceLabel(),
        device_name: metadata.device_name,
        platform: metadata.platform,
      }),
    };
    if (controller) options.signal = controller.signal;
    var succeeded = false;
    return fetch("/api/auth/pair/claim", options).then(function (response) {
      return response.text().then(function (text) {
        var body = {};
        try { body = JSON.parse(text); } catch (e) { body = { message: text }; }
        if (!response.ok) {
          var error = new Error(body.message || body.error || ("HTTP " + response.status));
          error.code = body.error || "";
          error.status = response.status;
          throw error;
        }
        return body;
      });
    }).then(function (data) {
      succeeded = true;
      try {
        sessionStorage.removeItem("gb-signed-out");
        localStorage.removeItem("management_token");
        localStorage.removeItem("gb-access-token");
        if (data && data.email) localStorage.setItem("management_email", data.email);
      } catch (e) { /* storage unavailable */ }
      setLocalizedStatus("ok", "login-pair-success", "Device paired. Redirecting…");
      var target = (data && (data.workspace_url || data.redirect)) || "/dashboard";
      var destination;
      try {
        destination = typeof resolveRedirect === "function"
          ? resolveRedirect(target, (data && data.workspace_url) || undefined)
          : new URL(target, window.location.origin);
      } catch (e) {
        destination = new URL("/dashboard", window.location.origin);
      }
      window.location.href = destination && destination.href ? destination.href : String(destination);
      return true;
    }).catch(function (error) {
      var normalized = error || {};
      if (normalized.name === "TypeError" && !normalized.status) normalized.network = true;
      var descriptor = errorDescriptor(normalized);
      setLocalizedStatus("error", descriptor.key, descriptor.fallback, descriptor.params);
      return false;
    }).then(function (result) {
      if (timer) clearTimeout(timer);
      state.busy = false;
      var button = byId("pair-device-submit");
      if (button && !succeeded) {
        button.disabled = false;
        button.classList.remove("is-busy");
        button.textContent = t("login-pair-submit", "Pair this device");
      }
      var cancel = byId("pair-device-cancel");
      if (cancel && !succeeded) cancel.disabled = false;
      return result;
    });
  }

  function readQuery() {
    var pair = "";
    var purpose = "login";
    try {
      var url = new URL(window.location.href);
      pair = url.searchParams.get("pair") || "";
      purpose = (url.searchParams.get("purpose") || "login").toLowerCase();
      if (url.searchParams.has("pair") || url.searchParams.has("purpose")) {
        url.searchParams.delete("pair");
        url.searchParams.delete("purpose");
        window.history.replaceState(null, "", url.pathname + url.search + url.hash);
      }
    } catch (e) { /* malformed URL */ }
    return { code: normalizeCode(pair), purpose: purpose };
  }

  function showFreeAiCode(code) {
    var form = byId("pair-device-form");
    if (form) form.hidden = true;
    openPanel(true);
    var params = { code: formatCode(code) };
    setLocalizedStatus(
      "info",
      "login-pair-free-ai-code",
      "Free AI pairing code: {code} — open the General Bots browser extension → Free AI Router and enter it.",
      params
    );
  }

  function boot() {
    var toggle = byId("pair-device-toggle");
    if (toggle) {
      toggle.addEventListener("click", function () {
        var panel = byId("pair-device-panel");
        openPanel(!panel || panel.hidden);
      });
    }
    var codeInput = byId("pair-device-code");
    if (codeInput) {
      codeInput.addEventListener("input", function () {
        var cleaned = codeInput.value;
        if (normalizeCode(cleaned) !== cleaned.toUpperCase().replace(/[^A-Za-z0-9]/g, "")) return;
        if (state.status && state.status.kind === "error") setStatus("info", "");
      });
    }
    var cancel = byId("pair-device-cancel");
    if (cancel) {
      cancel.addEventListener("click", function () {
        if (state.busy) return;
        var input = byId("pair-device-code");
        var code = normalizeCode(input ? input.value : "");
        if (code) {
          try {
            fetch("/api/auth/pair/deny", {
              method: "POST",
              credentials: "same-origin",
              cache: "no-store",
              keepalive: true,
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ code: code, purpose: state.purpose === "free-ai" ? "free-ai" : "login" }),
            }).catch(function () { /* cancellation stays local if offline */ });
          } catch (_) { /* fetch unavailable */ }
        }
        if (input) input.value = "";
        setLocalizedStatus("info", "login-pair-cancelled", "Pairing cancelled. No sign-in was completed.");
        if (input && typeof input.focus === "function") input.focus();
      });
    }
    window.onPairDeviceSubmit = function (event) {
      if (event && typeof event.preventDefault === "function") event.preventDefault();
      var input = byId("pair-device-code");
      claimCode(input ? input.value : "");
      return false;
    };
    var query = readQuery();
    if (!query.code) return;
    var freeAi = query.purpose === "free-ai" || query.purpose === "free_ai" || query.purpose === "freeai";
    state.purpose = freeAi ? "free-ai" : "login";
    openPanel(true);
    if (freeAi) {
      showFreeAiCode(query.code);
      return;
    }
    var input = byId("pair-device-code");
    if (input) input.value = formatCode(query.code);
    // Opening a QR link is not consent to create a session. Prefill the
    // one-time code and require the user to activate the existing submit
    // button before the claim endpoint can set an authentication cookie.
  }

  window.GBPairDevice = {
    normalizeCode: normalizeCode,
    formatCode: formatCode,
    readQuery: readQuery,
    claimCode: claimCode,
    openPanel: openPanel,
    refreshLocale: refreshLocale,
  };

  if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
    window.addEventListener("localeChanged", refreshLocale);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})();
