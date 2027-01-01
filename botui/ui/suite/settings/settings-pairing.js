"use strict";
/*
 * #4638 — Settings → Security: generate a QR/device pairing code from an
 * already signed-in General Bots page. The other device redeems it on the
 * login page. Polling only watches the caller's own code; no token is written
 * to JavaScript storage.
 */
(function () {
  var POLL_MS = 3000;
  var state = {
    active: false,
    generation: 0,
    code: "",
    requestId: "",
    expiresAt: 0,
    pollTimer: null,
    tickTimer: null,
    busy: false,
    status: ""
  };
  function t(key, fallback, params) {
    if (typeof window.gbT === "function") {
      return window.gbT(key, fallback, params);
    }
    return String(fallback || "");
  }
  function fill(text, params) {
    return String(text).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (match, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match;
    });
  }
  function token() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (e) {
      /* shared session unavailable */
    }
    return "";
  }
  function csrfToken() {
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (e) {
      return "";
    }
  }
  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }
  function safeSvg(value) {
    var text = String(value || "");
    return text.indexOf("<svg") === 0 && text.indexOf("<script") === -1 ? text : "";
  }
  function api(path, options) {
    var headers = { "Content-Type": "application/json" };
    var bearer = token();
    if (bearer) headers.Authorization = "Bearer " + bearer;
    var csrf = csrfToken();
    if (csrf) headers["X-CSRF-Token"] = csrf;
    return fetch(path, Object.assign({
      method: "GET",
      credentials: "same-origin",
      headers: headers,
    }, options || {}));
  }
  function json(path, options) {
    return api(path, options).then(function (response) {
      return response.json().catch(function () {
        return {};
      }).then(function (body) {
        if (!response.ok) {
          var error = new Error(body.message || body.error || ("HTTP " + response.status));
          error.code = body.error || "";
          error.status = response.status;
          throw error;
        }
        return body;
      });
    });
  }
  function byId(id) {
    return document.getElementById(id);
  }
  function say(kind, text) {
    var node = byId("settings-pair-device-status");
    if (!node) return;
    if (node.textContent === text && node.getAttribute("data-kind") === kind) return;
    node.setAttribute("data-kind", kind || "info");
    node.setAttribute("role", kind === "error" ? "alert" : "status");
    node.setAttribute("aria-live", kind === "error" ? "assertive" : "polite");
    node.setAttribute("aria-atomic", "true");
    node.textContent = text || "";
    node.style.color = kind === "error" ? "var(--id-danger-text)" : kind === "ok" ? "var(--id-success-text)" : "";
  }
  function minutesLeft(expiresAt) {
    var remaining = Math.max(0, expiresAt - Date.now());
    return Math.max(1, Math.ceil(remaining / 60000));
  }
  function expiresText(expiresAt) {
    var params = { minutes: minutesLeft(expiresAt) };
    return fill(t("settings-pair-device-expires", "Code expires in {minutes} minutes.", params), params);
  }
  function render(pairing) {
    var result = byId("settings-pair-device-result");
    if (!result) return;
    var code = String(pairing.code || "");
    if (!code) {
      result.hidden = true;
      result.innerHTML = "";
      return;
    }
    var link = pairing.verification_uri_complete || pairing.verification_uri || "";
    var qr = safeSvg(pairing.qr_svg);
    var device = String(pairing.device_name || pairing.device_label || "");
    result.hidden = false;
    result.innerHTML =
      (qr
        ? '<div class="ai-pairing-qr" role="img" aria-label="' +
            escapeHtml(t("settings-pair-device-qr-alt", "QR code to pair a device")) + '">' + qr + "</div>"
        : "") +
      '<div class="settings-pair-device-code"><span class="form-label">' +
        escapeHtml(t("settings-pair-device-code-label", "Pairing code")) +
        '</span><strong data-pair-device-code>' + escapeHtml(code) + "</strong></div>" +
      (device
        ? '<p class="form-help">' +
            escapeHtml(fill(t("settings-pair-device-request-device", "Requesting device: {device}"), { device: device })) +
          "</p>"
        : "") +
      (link
        ? '<a class="info-link" href="' + escapeHtml(link) + '" target="_blank" rel="noopener noreferrer">' +
            escapeHtml(t("settings-pair-device-open", "Open pairing page")) + "</a>"
        : "") +
      '<button type="button" class="btn-secondary btn-sm" data-pair-device-refresh>' +
        escapeHtml(t("settings-pair-device-regenerate", "Generate new code")) +
      "</button>" +
      '<button type="button" class="btn-danger-outline btn-sm" data-pair-device-cancel>' +
        escapeHtml(t("settings-pair-device-cancel", "Cancel request")) +
      "</button>";
  }
  function stopTimers() {
    if (state.pollTimer) {
      clearInterval(state.pollTimer);
      state.pollTimer = null;
    }
    if (state.tickTimer) {
      clearInterval(state.tickTimer);
      state.tickTimer = null;
    }
  }
  function expire() {
    stop();
    say("info", t("settings-pair-device-expired", "This code expired. Generate a new one."));
  }
  function tick() {
    if (!state.active) return;
    if (Date.now() >= state.expiresAt) {
      expire();
      return;
    }
    say("info", expiresText(state.expiresAt));
  }
  function handleTerminal(status) {
    var current = status || "";
    if (current === "claimed" || current === "consumed") {
      stop();
      say("ok", t("settings-pair-device-claimed", "Device paired. The other device is now signed in."));
      return true;
    }
    if (current === "denied") {
      stop();
      say("error", t("settings-pair-device-denied", "Pairing request denied."));
      return true;
    }
    if (current === "cancelled") {
      stop();
      say("info", t("settings-pair-device-cancelled", "Pairing request cancelled."));
      return true;
    }
    if (current === "expired") {
      expire();
      return true;
    }
    return false;
  }
  function poll() {
    if (!state.active) return;
    var generation = state.generation;
    var requestId = state.requestId;
    var query = requestId
      ? "?request_id=" + encodeURIComponent(requestId) + "&purpose=login"
      : "";
    json("/api/auth/pair/status" + query, { cache: "no-store" }).then(function (data) {
      if (!state.active || generation !== state.generation) return;
      var status = data && data.status ? String(data.status) : "";
      if (status && handleTerminal(status)) return;
      if (data && data.active && data.pairing) {
        // Status describes the most recent request for this account. Another
        // tab can generate one without consent to display it in this tab.
        var remoteId = String(data.request_id || data.pairing.request_id || "");
        var replaced = state.requestId
          ? (remoteId ? remoteId !== state.requestId : false)
          : (data.pairing.code ? data.pairing.code !== state.code : false);
        if (replaced) {
          stop();
          say("info", t("settings-pair-device-inactive", "This code is no longer active. Check the other device."));
          return;
        }
        var source = data.request || data.pairing;
        var parsed = Date.parse(source.expires_at || data.pairing.expires_at || "");
        state.expiresAt = isFinite(parsed) ? parsed : state.expiresAt;
        state.status = status || "approved";
        if (state.status === "pending") {
          say("info", t("settings-pair-device-approved", "Request approved. Waiting for the other device."));
        }
        tick();
        return;
      }
      if (!data || data.active !== false) return;
      if (status && handleTerminal(status)) return;
      if (Date.now() >= state.expiresAt) return expire();
      // The status API only reports availability. Disappearance alone does
      // not establish that another browser obtained a session.
      stop();
      say("info", t("settings-pair-device-inactive", "This code is no longer active. Check the other device."));
    }).catch(function () {
      /* transient network errors keep the current countdown and retry */
    });
  }
  function stop() {
    state.generation += 1;
    state.code = "";
    state.requestId = "";
    state.status = "";
    state.active = false;
    state.busy = false;
    stopTimers();
    render({});
    var button = byId("settings-pair-device-start");
    if (button) button.disabled = false;
  }
  function cancel() {
    if (!state.requestId || state.busy) {
      stop();
      say("info", t("settings-pair-device-cancelled", "Pairing request cancelled."));
      return Promise.resolve(false);
    }
    var requestId = state.requestId;
    var generation = state.generation;
    state.busy = true;
    return json("/api/auth/pair/cancel", {
      method: "POST",
      body: JSON.stringify({ request_id: requestId }),
    }).then(function () {
      if (generation !== state.generation) return false;
      stop();
      say("info", t("settings-pair-device-cancelled", "Pairing request cancelled."));
      return true;
    }).catch(function (error) {
      if (generation !== state.generation) return false;
      state.busy = false;
      if (error && (error.code === "pairing-invalid-code" || error.code === "pairing-code-expired")) {
        stop();
        say("info", t("settings-pair-device-inactive", "This code is no longer active. Check the other device."));
      } else if (error && error.code === "pairing-request-cancelled") {
        stop();
        say("info", t("settings-pair-device-cancelled", "Pairing request cancelled."));
      } else if (error && error.code === "pairing-request-denied") {
        stop();
        say("error", t("settings-pair-device-denied", "Pairing request denied."));
      } else {
        say("error", fill(t("settings-pair-device-error", "Could not generate a pairing code: {error}"), {
          error: error && error.message ? error.message : "",
        }));
      }
      return false;
    });
  }
  function start() {
    if (state.busy) return;
    stop();
    var generation = state.generation;
    state.busy = true;
    var button = byId("settings-pair-device-start");
    if (button) button.disabled = true;
    json("/api/auth/pair/start", { method: "POST", body: "{}" }).then(function (data) {
      if (generation !== state.generation) return;
      var pairing = data && data.pairing ? data.pairing : data;
      if (!pairing || !pairing.code) throw new Error("invalid pairing response");
      var parsed = Date.parse(pairing.expires_at || "");
      var expiresIn = Number(pairing.expires_in || 0);
      state.expiresAt = isFinite(parsed) ? parsed : Date.now() + Math.max(0, expiresIn) * 1000;
      if (!isFinite(state.expiresAt) || state.expiresAt <= Date.now()) return expire();
      state.code = pairing.code;
      state.requestId = String(
        data.request_id ||
          (data.request && data.request.request_id) ||
          pairing.request_id ||
          ""
      );
      state.status = String(
        data.status ||
          (data.request && data.request.status) ||
          "approved"
      );
      render(pairing);
      state.active = true;
      if (state.status === "pending") {
        say("info", t("settings-pair-device-approved", "Request approved. Waiting for the other device."));
      } else {
        say("info", expiresText(state.expiresAt));
      }
      state.pollTimer = setInterval(poll, POLL_MS);
      state.tickTimer = setInterval(tick, 1000);
      if (button) {
        button.textContent = t("settings-pair-device-regenerate", "Generate new code");
      }
    }).catch(function (error) {
      if (generation !== state.generation) return;
      render({});
      if (error && error.code === "pairing-unavailable") {
        say("error", t("settings-pair-device-unavailable", "Pairing is unavailable right now."));
      } else {
        var params = { error: error && error.message ? error.message : "" };
        say("error", fill(t("settings-pair-device-error", "Could not generate a pairing code: {error}"), params));
      }
    }).then(function () {
      if (generation !== state.generation) return;
      state.busy = false;
      var current = byId("settings-pair-device-start");
      if (current) current.disabled = false;
    });
  }
  function renderDevices(devices) {
    var list = byId("settings-pair-devices");
    if (!list) return;
    var items = Array.isArray(devices) ? devices.filter(function (item) { return !item.revoked; }) : [];
    if (!items.length) {
      list.innerHTML = '<p class="setting-desc">' +
        escapeHtml(t("settings-pair-device-list-empty", "No paired devices.")) + "</p>";
      return;
    }
    list.innerHTML = '<h3 class="form-label">' +
      escapeHtml(t("settings-pair-device-list-title", "Paired devices")) + "</h3>" +
      '<ul class="settings-pair-device-list">' +
      items.map(function (item) {
        var label = String(item.device_label || "").trim() ||
          t("settings-pair-device-unknown", "Unknown device");
        var purpose = item.purpose === "free-ai"
          ? t("settings-pair-device-purpose-free-ai", "Free AI Router")
          : t("settings-pair-device-purpose-login", "Browser sign-in");
        var seen = String(item.last_seen_at || item.created_at || "").slice(0, 16).replace("T", " ");
        var params = { time: seen };
        return '<li class="settings-pair-device-item" data-pair-device-id="' +
          escapeHtml(item.id) + '"><span class="settings-pair-device-meta"><strong>' +
          escapeHtml(label) + "</strong> · " + escapeHtml(purpose) +
          (seen ? " · " + escapeHtml(fill(t("settings-pair-device-last-seen", "Last seen: {time}"), params)) : "") +
          '</span><button type="button" class="btn-secondary btn-sm" data-pair-device-revoke="' +
          escapeHtml(item.id) + '">' +
          escapeHtml(t("settings-pair-device-revoke", "Revoke")) + "</button></li>";
      }).join("") + "</ul>";
  }
  function loadDevices() {
    if (!byId("settings-pair-devices")) return;
    json("/api/auth/pair/devices", { cache: "no-store" }).then(function (data) {
      renderDevices(data && data.devices);
    }).catch(function () {
      var list = byId("settings-pair-devices");
      if (list) {
        list.innerHTML = '<p class="setting-desc" role="alert">' +
          escapeHtml(t("settings-pair-device-load-failed", "Could not load paired devices.")) + "</p>";
      }
    });
  }
  function revokeDevice(grantId) {
    if (!grantId) return;
    json("/api/auth/pair/devices/" + encodeURIComponent(grantId) + "/revoke", {
      method: "POST",
      body: "{}",
    }).then(function () {
      say("info", t("settings-pair-device-revoked", "Device revoked."));
      loadDevices();
    }).catch(function () {
      say("error", t("settings-pair-device-load-failed", "Could not load paired devices."));
    });
  }
  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    var revoke = target.closest("[data-pair-device-revoke]");
    if (revoke) {
      event.preventDefault();
      revokeDevice(revoke.getAttribute("data-pair-device-revoke"));
      return;
    }
  });
  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    if (target.closest("#settings-pair-device-start")) {
      event.preventDefault();
      start();
      return;
    }
    if (target.closest("[data-pair-device-refresh]")) {
      event.preventDefault();
      start();
      return;
    }
    if (target.closest("[data-pair-device-cancel]")) {
      event.preventDefault();
      cancel();
    }
  });
  var previousHook = window.GBSettingsOnSection;
  window.GBSettingsOnSection = function (section) {
    if (typeof previousHook === "function") {
      try { previousHook(section); } catch (e) { /* previous hook failed */ }
    }
    if (section === "security") loadDevices();
    else stop();
  };
  window.GBSettingsPairing = {
    start: start,
    poll: poll,
    cancel: cancel,
    expiresText: expiresText,
    render: render,
    stop: stop,
    loadDevices: loadDevices,
    revokeDevice: revokeDevice,
  };
})();
