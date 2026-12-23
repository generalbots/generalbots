"use strict";
/* Chat / assistant parity bootstrap.

   #3296 — the parity surface was sixteen blocking <script> tags on the chat
   page. Five of them are click-driven (a dialog, a drawer, a row menu, an
   attachment panel): they are only needed after the person opens something, so
   this file loads them right after DOMContentLoaded, in document order, and
   mounts them once they arrive. That keeps every capability while taking them
   out of the chat boot graph (scripts/boot_budget_baseline.json).

   Everything that must exist before the first message renders stays a static
   <script defer> tag in partials/chat.html and is mounted here immediately. */
(function () {
  var P = window.GBChatAssistantParity = window.GBChatAssistantParity || {};
  var BASE = "/suite/chat/assistant-parity/";

  /* Order matters: 03_drive_actions builds the picker's row menu and calls into
     03b_drive_history when the person asks for versions or a share link.
     13_usage mounts itself on load (drawer + composer gauge). */
  var LATE = [
    "01_workshop.js?v=6",
    "01b_workshop_guide.js?v=1",
    "03_drive_actions.js?v=2",
    "03b_drive_history.js?v=3",
    "05_attach_panel.js?v=1",
    "13_usage.js?v=1"
  ];

  function safe(n) {
    try { if (P[n] && P[n].mount) P[n].mount(); }
    catch (e) { window.gbLogError ? gbLogError(e, "parity:" + n) : console.error("parity:" + n, e); }
  }

  function mountEager() {
    safe("blocks");
    safe("modelDock");
    safe("consentVm");
    safe("vmWait");
    safe("vmAllBar");
    safe("agentSubscribe");
    safe("agentGate");
  }

  function mountLate() {
    safe("workshop");
    safe("driveActions");
    safe("attachPanel");
  }

  function loadLate(index) {
    if (index >= LATE.length) { mountLate(); return; }
    var url = BASE + LATE[index];
    var el = document.createElement("script");
    el.src = url;
    el.async = false;
    el.onload = function () { loadLate(index + 1); };
    el.onerror = function () {
      if (window.console && window.console.warn) {
        window.console.warn("[parity] optional module failed to load: " + url);
      }
      loadLate(index + 1);
    };
    (document.head || document.body).appendChild(el);
  }

  function ensureGate() {
    if (P._gateLoading || typeof Promise !== "function") return;
    P._gateLoading = 1;
    var s = document.createElement("script");
    s.src = BASE + "08_agent_gate.js?v=1";
    s.onload = s.onerror = function () { safe("agentGate"); };
    (document.head || document.body).appendChild(s);
  }

  function init() {
    mountEager();
    ensureGate();
    loadLate(0);
    return P;
  }
  P.init = init;
  document.readyState === "loading" ? document.addEventListener("DOMContentLoaded", init, { once: true }) : init();
})();
