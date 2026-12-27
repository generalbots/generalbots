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
  };
  var state = { busy: false };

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

  function setStatus(kind, text) {
    var node = byId("pair-device-status");
    if (!node) return;
    node.hidden = !text;
    node.setAttribute("data-kind", kind || "info");
    node.textContent = text || "";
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

  function errorMessage(error) {
    if (!error) return t("login-pair-error-failed", "Could not pair this device. Try again.");
    if (error.name === "AbortError") {
      return t("login-error-timeout", "The sign-in request timed out. Try again.");
    }
    if (error.code && Object.prototype.hasOwnProperty.call(ERROR_KEYS, error.code)) {
      var entry = ERROR_KEYS[error.code];
      return t(entry[0], entry[1]);
    }
    if (error.network) {
      return fill(t("login-error-network", "Network error: {error}", { error: error.message || "" }), {
        error: error.message || "",
      });
    }
    if (error.status >= 500) {
      return t("login-pair-error-unavailable", "Pairing is unavailable right now.");
    }
    return t("login-pair-error-failed", "Could not pair this device. Try again.");
  }

  function claimCode(rawCode) {
    var code = normalizeCode(rawCode);
    var submit = byId("pair-device-submit");
    var submitLabel = t("login-pair-submit", "Pair this device");
    if (!code) {
      setStatus("error", t("login-pair-error-empty", "Enter the pairing code shown on your signed-in device."));
      return Promise.resolve(false);
    }
    if (state.busy) return Promise.resolve(false);
    state.busy = true;
    setStatus("info", t("login-pair-signing-in", "Pairing this device…"));
    if (submit) {
      submit.disabled = true;
      submit.classList.add("is-busy");
      submit.textContent = t("login-pair-signing-in", "Pairing this device…");
    }
    var controller = typeof AbortController === "function" ? new AbortController() : null;
    var timer = controller ? setTimeout(function () {
      try { controller.abort(); } catch (e) { /* already aborted */ }
    }, TIMEOUT_MS) : 0;
    var options = {
      method: "POST",
      credentials: "same-origin",
      cache: "no-store",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code: code }),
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
      setStatus("ok", t("login-pair-success", "Device paired. Redirecting…"));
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
      setStatus("error", errorMessage(normalized));
      return false;
    }).then(function (result) {
      if (timer) clearTimeout(timer);
      state.busy = false;
      var button = byId("pair-device-submit");
      if (button && !succeeded) {
        button.disabled = false;
        button.classList.remove("is-busy");
        button.textContent = submitLabel;
      }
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
    setStatus("info", fill(
      t("login-pair-free-ai-code",
        "Free AI pairing code: {code} — open the General Bots browser extension → Free AI Router and enter it.",
        params), params));
  }

  function boot() {
    var toggle = byId("pair-device-toggle");
    if (toggle) {
      toggle.addEventListener("click", function () {
        var panel = byId("pair-device-panel");
        openPanel(!panel || panel.hidden);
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
    openPanel(true);
    if (query.purpose === "free-ai" || query.purpose === "free_ai" || query.purpose === "freeai") {
      showFreeAiCode(query.code);
      return;
    }
    var input = byId("pair-device-code");
    if (input) input.value = formatCode(query.code);
    claimCode(query.code);
  }

  window.GBPairDevice = {
    normalizeCode: normalizeCode,
    formatCode: formatCode,
    readQuery: readQuery,
    claimCode: claimCode,
    openPanel: openPanel,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})();
