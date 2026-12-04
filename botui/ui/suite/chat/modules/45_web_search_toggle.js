"use strict";
(function () {
  var STORAGE_PREFIX = "gb-web-search:v2:";
  var enabled = false;

  function botName() {
    if (window.__INITIAL_BOT_NAME__) return String(window.__INITIAL_BOT_NAME__);
    if (window.ChatState && window.ChatState.currentBotName) return String(window.ChatState.currentBotName);
    return "bot";
  }

  function userId() {
    if (window.ChatState && window.ChatState.currentUserId) return String(window.ChatState.currentUserId);
    return "anon";
  }

  function storageKey() {
    return STORAGE_PREFIX + botName() + ":" + userId();
  }

  function read() {
    try {
      var raw = window.localStorage.getItem(storageKey());
      if (raw === null) return false;
      return raw === "true";
    } catch (e) {
      return false;
    }
  }

  function persist(value) {
    try {
      window.localStorage.setItem(storageKey(), value ? "true" : "false");
    } catch (e) {
    }
  }

  function tr(key, fallback) {
    if (window.i18n && typeof window.i18n.t === "function") {
      var value = window.i18n.t(key);
      return value === key ? fallback : value;
    }
    return fallback;
  }

  function copy() {
    return enabled
      ? tr("chat-web-on", "Web search: on — answers can use live sources. Click to turn off.")
      : tr("chat-web-off", "Web search: off — answers use no live sources. Click to turn on.");
  }

  function paint() {
    var button = document.getElementById("webSearchBtn");
    if (!button) return;
    button.setAttribute("aria-pressed", enabled ? "true" : "false");
    button.classList.toggle("is-off", !enabled);
    button.title = copy();
    button.setAttribute("aria-label", copy());
    var label = button.querySelector(".web-search-label");
    if (label) label.textContent = enabled ? tr("chat-web-on-short", "Web on") : tr("chat-web-off-short", "Web off");
  }

  function confirmState() {
    if (window.GBToasts && typeof GBToasts.show === "function") {
      GBToasts.show(
        tr("chat-web-title", "Web search"),
        enabled
          ? tr("chat-web-on", "Web search: on — answers can use live sources.")
          : tr("chat-web-off", "Web search: off — answers use no live sources."),
        "info"
      );
    }
  }

  function setEnabled(next, quiet) {
    enabled = next === true;
    persist(enabled);
    paint();
    if (quiet !== true) confirmState();
    window.dispatchEvent(new CustomEvent("gb-web-search-changed", {
      detail: { enabled: enabled },
    }));
  }

  function toggle() {
    setEnabled(!enabled);
  }

  function onDocumentClick(event) {
    var target = event.target;
    if (!target || typeof target.closest !== "function") return;
    if (!target.closest("#webSearchBtn")) return;
    event.preventDefault();
    toggle();
  }

  function bind() {
    if (!document.documentElement.dataset.gbWebSearchBound) {
      document.documentElement.dataset.gbWebSearchBound = "1";
      document.addEventListener("click", onDocumentClick, false);
    }
    paint();
  }

  window.addEventListener("gb-chat-ready", bind);

  enabled = read();
  window.ChatWebSearch = {
    isEnabled: function () { return enabled; },
    setEnabled: function (next) { setEnabled(next, true); },
    toggle: toggle,
    storageKey: storageKey,
    refresh: function () { enabled = read(); paint(); },
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }
})();
