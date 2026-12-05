"use strict";
/* Chat / assistant parity — confirm a send that leaves the deployment.
   Allow-list `gb-external-ok` is shared with the assistant shell; a declined
   host is remembered in `gb-external-deny` and asked again (never dropped). */
(function () {
  var P = window.GBChatAssistantParity = window.GBChatAssistantParity || {};
  var ALLOW_KEY = "gb-external-ok";
  var DENY_KEY = "gb-external-deny";
  var bypass = false;
  var mounted = false;
  var openCancel = null;

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function readList(key) {
    try {
      var raw = localStorage.getItem(key);
      var list = raw ? JSON.parse(raw) : [];
      return Array.isArray(list) ? list.filter(function (item) { return typeof item === "string" && item; }) : [];
    } catch (error) { return []; }
  }

  function writeList(key, list) {
    try { localStorage.setItem(key, JSON.stringify(list)); }
    catch (error) {   }
  }

  function allowed(host) {
    return readList(ALLOW_KEY).indexOf(host) >= 0;
  }

  function denied(host) {
    return readList(DENY_KEY).indexOf(host) >= 0;
  }

  function rememberAllow(host) {
    var list = readList(ALLOW_KEY);
    if (list.indexOf(host) < 0) { list.push(host); writeList(ALLOW_KEY, list); }
    var denyList = readList(DENY_KEY).filter(function (item) { return item !== host; });
    writeList(DENY_KEY, denyList);
  }

  function rememberDeny(host) {
    var list = readList(DENY_KEY);
    if (list.indexOf(host) < 0) { list.push(host); writeList(DENY_KEY, list); }
  }

  function targetKey(target) {
    if (!target) return "";
    return String(target.host || target.hostLabel || "").trim();
  }

  function targetDisplay(target) {
    if (!target) return "";
    return String(target.hostLabel || target.host || "").trim();
  }

  function needsDock(target) {
    if (!target || !target.external) return false;
    if (!targetKey(target)) return false;
    return !allowed(targetKey(target));
  }

  function engineReady() {
    var engine = P.engine;
    if (!engine || typeof engine.ready !== "function") return Promise.resolve(null);
    return new Promise(function (resolve) {
      var settled = false;
      function finish(value) {
        if (settled) return;
        settled = true;
        resolve(value);
      }
      var timer = window.setTimeout(function () {
        finish(typeof engine.current === "function" ? engine.current() : null);
      }, 2500);
      engine.ready().then(function () {
        window.clearTimeout(timer);
        finish(typeof engine.current === "function" ? engine.current() : null);
      }, function () {
        window.clearTimeout(timer);
        finish(typeof engine.current === "function" ? engine.current() : null);
      });
    });
  }

  function proceed(inner, self, args) {
    bypass = true;
    try { return inner.apply(self, args); }
    finally { bypass = false; }
  }

  function guardThen(inner, self, args) {
    var done = false;
    function go() {
      if (done) return undefined;
      done = true;
      return proceed(inner, self, args);
    }
    engineReady().then(function (target) {
      if (done) return;
      if (!needsDock(target)) { go(); return; }
      openDock(target, go, function () { done = true; });
    });
    return true;
  }

  var WARN = '<svg class="gb-parity-send-dock-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M12 3l9 16H3z"/><path d="M12 10v4M12 17h.01"/></svg>';

  function closeDock(cancel) {
    var card = document.querySelector(".gb-parity-send-dock");
    var cancelFn = openCancel;
    openCancel = null;
    if (card && card.parentNode) card.parentNode.removeChild(card);
    if (cancel && typeof cancelFn === "function") cancelFn();
  }

  function focusComposer() {
    var input = document.getElementById("messageInput");
    if (input) input.focus({ preventScroll: true });
  }

  function openDock(target, onContinue, onCancel) {
    closeDock(true);
    var key = targetKey(target);
    var host = targetDisplay(target);
    var card = document.createElement("div");
    card.className = "gb-parity-send-dock";
    card.setAttribute("role", "alertdialog");
    card.setAttribute("aria-label", t("chat-external-confirm-title", "Confirmation"));

    var head = document.createElement("div");
    head.className = "gb-parity-send-dock-head";
    var mark = document.createElement("span");
    mark.className = "gb-parity-send-dock-mark";
    mark.innerHTML = WARN;
    mark.setAttribute("aria-hidden", "true");
    var title = document.createElement("span");
    title.textContent = t("chat-external-confirm-title", "Confirmation");
    head.append(mark, title);

    var text = document.createElement("p");
    text.className = "gb-parity-send-dock-text";
    text.textContent = t("chat-external-confirm-body",
      "You picked { $model }. What you write and attach will be sent to { $host }, outside this computer. Continue?",
      { model: target.label || target.model || "", host: host });

    card.append(head, text);

    if (target.free && window.GBFreeDisclosure && typeof window.GBFreeDisclosure.notice === "function") {
      var disclosure = document.createElement("p");
      disclosure.className = "gb-parity-send-dock-text gb-parity-send-dock-note";
      disclosure.textContent = window.GBFreeDisclosure.notice();
      card.appendChild(disclosure);
    }

    if (denied(key)) {
      var note = document.createElement("p");
      note.className = "gb-parity-send-dock-text gb-parity-send-dock-note";
      note.textContent = t("chat-external-confirm-denied",
        "You declined this host before. Continue only if you mean it.");
      card.appendChild(note);
    }

    var actions = document.createElement("div");
    actions.className = "gb-parity-send-dock-actions";
    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "gb-parity-send-dock-btn";
    cancel.textContent = target.scope === "machine"
      ? t("chat-external-confirm-stay-local", "Stay on the local model")
      : t("chat-external-confirm-cancel", "Cancel");
    var go = document.createElement("button");
    go.type = "button";
    go.className = "gb-parity-send-dock-btn gb-parity-send-dock-btn--primary";
    go.textContent = t("chat-external-confirm-continue", "Continue");
    actions.append(cancel, go);
    card.appendChild(actions);

    openCancel = onCancel;
    cancel.addEventListener("click", function () {
      rememberDeny(key);
      closeDock(true);
      focusComposer();
    });
    go.addEventListener("click", function () {
      rememberAllow(key);
      openCancel = null;
      closeDock(false);
      onContinue();
    });
    card.addEventListener("keydown", function (event) {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      rememberDeny(key);
      closeDock(true);
      focusComposer();
    });

    var form = document.getElementById("chatForm");
    if (form && form.parentNode) form.parentNode.insertBefore(card, form);
    else document.body.appendChild(card);
    go.focus();
  }

  function install() {
    var real = window.sendMessage;
    if (typeof real !== "function" || real.__gbExternalGuard) return false;
    var wrapped = function () {
      if (bypass) return real.apply(this, arguments);
      return guardThen(real, this, arguments);
    };
    wrapped.__gbExternalGuard = true;
    window.sendMessage = wrapped;
    return true;
  }

  function installTabs() {
    var tabs = window.GBMultiChat;
    if (!tabs || typeof tabs.sendInTab !== "function" || tabs.sendInTab.__gbExternalGuard) return false;
    var real = tabs.sendInTab;
    var wrapped = function () {
      if (bypass) return real.apply(this, arguments);
      return guardThen(real, this, arguments);
    };
    wrapped.__gbExternalGuard = true;
    tabs.sendInTab = wrapped;
    return true;
  }

  function mount() {
    if (mounted) return;
    mounted = true;
    install();
    installTabs();
    window.addEventListener("gb-chat-ready", function () {
      install();
      installTabs();
    });
    window.addEventListener("gb:auth:login", install);
    window.setTimeout(function () {
      install();
      installTabs();
    }, 1200);
  }

  P.sendGuard = {
    mount: mount,
    allowKey: ALLOW_KEY,
    denyKey: DENY_KEY,
    allowed: allowed,
    denied: denied,
    rememberAllow: rememberAllow,
    rememberDeny: rememberDeny,
    needsDock: needsDock,
    openDock: openDock,
    close: function () { closeDock(true); }
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", mount, { once: true });
  } else {
    mount();
  }
})();
