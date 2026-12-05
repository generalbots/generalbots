"use strict";
/* Chat / assistant parity — author heading for a multi-party thread only.
   Chat's WS payload has no author field: the trigger is a participants list
   published by the host (`gb-chat-participants`) or `data-author` tags. */
(function () {
  var P = window.GBChatAssistantParity = window.GBChatAssistantParity || {};
  var mounted = false;
  var timer = null;
  var observer = null;
  var observed = null;
  var participants = [];

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function chatRoot() {
    return document.getElementById("chatContentWrapper") || document.body;
  }

  function observe() {
    var root = chatRoot();
    if (observed === root) return;
    observed = root;
    if (!window.MutationObserver) return;
    if (observer) observer.disconnect();
    observer = new window.MutationObserver(schedule);
    observer.observe(root, { childList: true, subtree: true });
  }

  function botLabel() {
    var name = (window.ChatState && window.ChatState.currentBotName) ||
      window.__INITIAL_BOT_NAME__ || "";
    if (!name || name === "default") return t("chat-author-assistant", "Assistant");
    return name.replace(/[-_]+/g, " ").replace(/\b[a-z]/g, function (letter) {
      return letter.toUpperCase();
    });
  }

  function normalize(list) {
    if (!Array.isArray(list)) return [];
    return list.map(function (entry) {
      if (typeof entry === "string") return { id: entry, name: entry };
      if (!entry) return null;
      var name = entry.name || entry.display_name || entry.id || "";
      if (!name) return null;
      return { id: entry.id || name, name: name, color: entry.color || entry.avatar_color || "" };
    }).filter(Boolean);
  }

  function declared() {
    var list = participants;
    if (!list.length && Array.isArray(window.GBThreadParticipants)) list = window.GBThreadParticipants;
    if (!list.length && window.ChatState && Array.isArray(window.ChatState.participants)) {
      list = window.ChatState.participants;
    }
    return normalize(list);
  }

  function authored() {
    var names = {};
    var messages = chatRoot().querySelectorAll(".message");
    for (var i = 0; i < messages.length; i++) {
      var author = messages[i].getAttribute("data-author");
      if (author) names[author] = true;
    }
    return Object.keys(names);
  }

  function isMultiParty() {
    // Chat has no per-message author field of its own: a thread is multi-party
    // only when the host publishes its participants or tags messages with
    // data-author. A plain one-to-one thread keeps the passive layout, so the
    // single default assistant never grows a redundant heading.
    if (declared().length > 1) return true;
    return authored().length > 1;
  }

  function nameFor(message) {
    var author = message.getAttribute("data-author");
    if (author) return author;
    if (message.classList.contains("user")) return t("chat-author-you", "You");
    return botLabel();
  }

  function initials(name) {
    var words = String(name || "").trim().split(/\s+/).filter(Boolean);
    if (!words.length) return "?";
    return words.slice(0, 2).map(function (word) {
      return word.charAt(0).toUpperCase();
    }).join("");
  }

  function colorFor(message) {
    var color = message.getAttribute("data-author-color") || "";
    return /^#[0-9a-f]{6}$/i.test(color) ? color : "";
  }

  function stampFor(message) {
    var raw = message.getAttribute("data-ts") || "";
    if (!raw) return null;
    var value = Number(raw);
    if (!isFinite(value)) return null;
    var date = new Date(value);
    return isNaN(date.getTime()) ? null : date;
  }

  function attach(message) {
    if (message.querySelector(":scope > .gb-parity-msg-heading")) return;
    var name = nameFor(message);
    if (!name) return;
    var head = document.createElement("div");
    head.className = "gb-parity-msg-heading";
    var badge = document.createElement("span");
    badge.className = "gb-parity-msg-avatar";
    badge.setAttribute("aria-hidden", "true");
    badge.textContent = initials(name);
    var color = colorFor(message);
    if (color) badge.style.setProperty("--gb-parity-avatar-color", color);
    var label = document.createElement("strong");
    label.textContent = name;
    head.append(badge, label);
    var date = stampFor(message);
    if (date && typeof window.gbFormatTime === "function") {
      var time = document.createElement("time");
      time.dateTime = date.toISOString();
      time.textContent = window.gbFormatTime(date, { hour: "2-digit", minute: "2-digit" });
      head.appendChild(time);
    }
    message.prepend(head);
  }

  function refresh() {
    timer = null;
    var messages = chatRoot().querySelectorAll(".message");
    var multi = isMultiParty();
    for (var i = 0; i < messages.length; i++) {
      var message = messages[i];
      if (!message.classList.contains("user") && !message.classList.contains("bot")) continue;
      var heading = message.querySelector(":scope > .gb-parity-msg-heading");
      if (multi) attach(message);
      else if (heading) heading.remove();
    }
    observe();
  }

  function schedule() {
    if (timer) return;
    timer = window.setTimeout(refresh, 120);
  }

  function setParticipants(list) {
    participants = normalize(list);
    schedule();
  }

  function mount() {
    if (mounted) return;
    mounted = true;
    observe();
    window.addEventListener("gb-chat-message-sent", schedule);
    window.addEventListener("gb-chat-ready", schedule);
    window.addEventListener("gb-chat-session-changed", schedule);
    window.addEventListener("gb-chat-participants", function (event) {
      var detail = event && event.detail ? event.detail : {};
      setParticipants(detail.participants || detail);
    });
    window.addEventListener("localeChanged", schedule);
    window.setTimeout(schedule, 500);
    window.setTimeout(schedule, 2000);
    schedule();
  }

  P.authors = {
    mount: mount,
    refresh: refresh,
    setParticipants: setParticipants,
    isMultiParty: isMultiParty,
    list: declared
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", mount, { once: true });
  } else {
    mount();
  }
})();
