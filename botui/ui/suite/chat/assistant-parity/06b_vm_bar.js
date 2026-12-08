"use strict";
/* Chat / assistant parity — the two Virtual Machine consent bars, merged so the
   chat boot graph carries one script instead of two (#3296):

   1. `P.vmWait`   — confirm sheet over the composer when a send would cancel an
                     open permission request, plus the awaiting-permission turn
                     progress line (was 06b_vm_wait.js).
   2. `P.vmAllBar` — the "Full permission (only inside the Virtual Machine)"
                     bar with its Revoke action, fed by /api/consent/permissions
                     (was 06c_vm_all_bar.js).

   Both reuse chat's WebSocket, session id and consent API; neither opens its own
   socket. Each part keeps its own IIFE so the two mount() functions stay
   independent — 99_init mounts `vmWait` then `vmAllBar`, as before. */
(function () {
  var P = (window.GBChatAssistantParity = window.GBChatAssistantParity || {});
  var mounted = false;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }
  function composer() {
    return document.getElementById("chatForm") || document.getElementById("messageInput");
  }
  function focusComposer() {
    var input = document.getElementById("messageInput");
    if (!input) return;
    try { input.focus({ preventScroll: true }); } catch (error) { input.focus(); }
  }
  function waitingCard() {
    return P.consentVm && typeof P.consentVm.waitingCard === "function"
      ? P.consentVm.waitingCard() : null;
  }
  function closeConfirm() {
    var box = document.querySelector(".gb-parity-vm-confirm-send");
    if (!box) return false;
    var hadFocus = box.contains(document.activeElement);
    if (box.parentNode) box.parentNode.removeChild(box);
    if (hadFocus) focusComposer();
    return true;
  }
  function toCard(card) {
    if (!card || !card.isConnected || card.classList.contains("resolved")) {
      focusComposer();
      return;
    }
    (card.lastElementChild || card).scrollIntoView({ block: "nearest" });
    var first = card.querySelector(".gb-parity-vm-btn:not(:disabled)");
    (first || card).focus();
  }
  function stopTurn() {
    var state = window.ChatState;
    if (state && state.isStreaming && typeof window.finalizeStreaming === "function") {
      window.finalizeStreaming();
    }
    if (window.GBTurn && typeof window.GBTurn.cancel === "function") window.GBTurn.cancel();
    if (state) {
      state.isStreaming = false;
      state.pendingResponseAt = null;
      state.streamingMessageId = null;
    }
    if (typeof window.clearChatPending === "function") window.clearChatPending();
  }
  function ask(card, send) {
    closeConfirm();
    var box = document.createElement("div");
    box.className = "gb-parity-vm-confirm-send";
    box.setAttribute("role", "alertdialog");
    box.setAttribute("aria-labelledby", "gbParityVmSendHead");
    box.setAttribute("aria-describedby", "gbParityVmSendText");
    box.innerHTML =
      '<div class="gb-parity-vm-confirm-head" id="gbParityVmSendHead"></div>' +
      '<p class="gb-parity-vm-confirm-text" id="gbParityVmSendText"></p>' +
      '<div class="gb-parity-vm-confirm-actions">' +
        '<button type="button" class="gb-parity-vm-btn" data-act="back"></button>' +
        '<button type="button" class="gb-parity-vm-btn gb-parity-vm-btn--primary" data-act="send"></button>' +
      "</div>";
    box.querySelector("#gbParityVmSendHead").textContent = t("chat-vm-send-head", "Confirmation");
    box.querySelector("#gbParityVmSendText").textContent = t("chat-vm-send-text",
      "Sending now cancels the open permission request. Send anyway?");
    var back = box.querySelector('[data-act="back"]');
    var go = box.querySelector('[data-act="send"]');
    back.textContent = t("chat-vm-send-back", "Back to the request");
    go.textContent = t("chat-vm-send-go", "Send");
    function done() {
      if (box.parentNode) box.parentNode.removeChild(box);
      document.removeEventListener("keydown", onKey, true);
    }
    function onKey(event) {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      done();
      focusComposer();
    }
    back.addEventListener("click", function () { done(); toCard(card); });
    go.addEventListener("click", function () { done(); focusComposer(); stopTurn(); send(); });
    box.addEventListener("keydown", onKey);
    var host = composer();
    if (host && host.parentNode) host.parentNode.insertBefore(box, host);
    else document.body.appendChild(box);
    document.addEventListener("keydown", onKey, true);
    back.focus();
    if (P.consentVm && P.consentVm.announce) {
      P.consentVm.announce(box.querySelector("#gbParityVmSendText").textContent);
    }
  }
  function markTurn() {
    var card = waitingCard();
    if (!card) return;
    var turn = window.GBTurn;
    if (turn && typeof turn.active === "function" && turn.active() &&
        typeof turn.progress === "function") {
      try { turn.progress(t("chat-vm-consent-waiting", "Waiting for your permission")); }
      catch (error) {   }
    }
    if (P.consentVm && P.consentVm.typing() === false && P.consentVm.announce &&
        card.dataset.announced !== "1") {
      card.dataset.announced = "1";
      P.consentVm.announce(t("chat-vm-consent-announce", "Permission request opened. Press Alt+P to answer."));
    }
  }
  function onDecision(event) {
    var detail = (event && event.detail) || {};
    if (detail.blocking) closeConfirm();
    window.setTimeout(markTurn, 60);
  }

  P.vmWait = {
    mount: function () {
      if (mounted) return P;
      mounted = true;
      document.addEventListener("gb-ws-frame", function () { window.setTimeout(markTurn, 100); });
      window.addEventListener("gb-vm-consent-decision", onDecision);

      var original = window.sendMessage;
      if (typeof original === "function" && !original.__gbVmSendGuard) {
        var guarded = function () {
          var card = waitingCard();
          if (!card) return original.apply(this, arguments);
          var self = this, args = arguments;
          ask(card, function () { return original.apply(self, args); });
        };
        guarded.__gbVmSendGuard = true;
        window.sendMessage = guarded;
      }
      markTurn();
      return P;
    },
    markTurn: markTurn,
    closeConfirm: closeConfirm
  };
})();

/* Part 2 of the merged file: the allow-all bar. */
(function () {
  var P = (window.GBChatAssistantParity = window.GBChatAssistantParity || {});
  var mounted = false;
  var shownFor = null;
  var grants = [];

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }
  function esc(value) {
    return String(value == null ? "" : value).replace(/&/g, "&amp;")
      .replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function headers(extra) {
    var h = extra || {};
    try {
      if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
        var all = window.GBShared.auth.headers();
        Object.keys(all).forEach(function (key) { h[key] = all[key]; });
      }
    } catch (error) {   }
    try {
      var token = (typeof window.getChatAccessToken === "function" && window.getChatAccessToken()) ||
        (window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken()) ||
        sessionStorage.getItem("gb-access-token") || "";
      if (token) h.Authorization = "Bearer " + token;
    } catch (error) {   }
    return h;
  }
  function thread() {
    return String((window.ChatState && ChatState.currentSessionId) || "");
  }
  function liveFor(rows, id) {
    var now = Date.now();
    return (Array.isArray(rows) ? rows : []).filter(function (row) {
      if (!row || row.action_class !== "vm_all" || row.granted === false) return false;
      var app = String(row.app_id || "");
      return app.indexOf("vm:") === 0 && app.slice(-id.length - 1) === ":" + id &&
        (!row.expires_at || Date.parse(row.expires_at) > now);
    });
  }
  function bar() {
    var el = document.getElementById("gbParityVmAllBar");
    var form = document.getElementById("chatForm");
    if (el || !form || !form.parentNode) return el;
    el = document.createElement("div");
    el.id = "gbParityVmAllBar";
    el.className = "gb-parity-vm-allbar";
    el.setAttribute("role", "status");
    el.setAttribute("aria-live", "polite");
    el.hidden = true;
    form.parentNode.insertBefore(el, form);
    el.addEventListener("click", function (event) {
      var btn = event.target && event.target.closest
        ? event.target.closest(".gb-parity-vm-allbar-revoke") : null;
      if (btn) revoke(btn.getAttribute("data-id"), btn);
    });
    return el;
  }
  function agentName(row) {
    var parts = String(row && row.app_id || "").split(":");
    var id = parts[1] || "chat";
    return P.consentVm && typeof P.consentVm.agentName === "function"
      ? P.consentVm.agentName(id) : id;
  }
  function render() {
    var el = bar();
    if (!el) return;
    var id = thread();
    var rows = shownFor === id ? grants : [];
    el.hidden = rows.length === 0;
    el.innerHTML = rows.map(function (row) {
      return '<span class="gb-parity-vm-allbar-item"><span aria-hidden="true">\u{1F6E1}</span>' +
        "<strong>" + esc(t("chat-vm-all-chip", "Full permission") + ": " + agentName(row)) + "</strong>" +
        '<span class="gb-parity-vm-allbar-scope">' +
        esc(t("chat-vm-all-scope", "only inside the Virtual Machine")) + "</span>" +
        '<span aria-hidden="true">\u00B7</span>' +
        '<button type="button" class="gb-parity-vm-allbar-revoke" data-id="' + esc(row.id) + '">' +
        esc(t("chat-vm-all-revoke", "Revoke")) + "</button></span>";
    }).join("");
  }
  function refresh(force) {
    var id = thread();
    try {
      var cfg = window.productConfig;
      if (cfg && Array.isArray(cfg.compiled_features) &&
          cfg.compiled_features.indexOf("consent") === -1) {
        shownFor = id;
        grants = [];
        render();
        return;
      }
    } catch (error) {   }
    if (!force && shownFor === id) { render(); return; }
    fetch("/api/consent/permissions", { cache: "no-store", headers: headers() })
      .then(function (response) { return response.ok ? response.json() : null; })
      .then(function (data) {
        if (thread() !== id) return;
        var rows = data ? (data.permissions || data.items || data.grants || data) : [];
        shownFor = id;
        grants = liveFor(rows, id);
        render();
      })
      .catch(function () {   });
  }
  function revoke(id, button) {
    if (!id || !button || button.disabled) return;
    button.disabled = true;
    fetch("/api/consent/permissions/" + encodeURIComponent(id), {
      method: "DELETE", headers: headers()
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      grants = grants.filter(function (row) { return String(row.id) !== String(id); });
      render();
      var input = document.getElementById("messageInput");
      if (input) input.focus();
      if (P.consentVm && P.consentVm.announce) {
        P.consentVm.announce(t("chat-vm-all-revoked", "Full permission revoked"));
      }
    }).catch(function () {
      button.disabled = false;
      if (P.consentVm && P.consentVm.announce) {
        P.consentVm.announce(t("chat-vm-consent-outcome-failed", "Could not record your decision"));
      }
    });
  }
  function onDecision(event) {
    var detail = (event && event.detail) || {};
    if (detail.decision === "allow_all" && detail.ok !== false) refresh(true);
  }

  P.vmAllBar = {
    mount: function () {
      if (mounted) return P;
      mounted = true;
      window.addEventListener("gb-vm-consent-decision", onDecision);
      window.addEventListener("gb:auth:login", function () { refresh(true); });
      window.addEventListener("gb-tab-focused", function () { refresh(false); });
      if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", function () { refresh(true); }, { once: true });
      } else {
        refresh(true);
      }
      return P;
    },
    refresh: refresh,
    liveFor: liveFor
  };
})();
