"use strict";
/*
 * #3490 — per-conversation draft and scroll anchor for Chat.
 *
 * Switching threads saves the composer text and the visible message, then
 * restores them when the person returns. The Ask-about chip and the normal
 * composer both benefit: the quote flow never needs to clear a draft.
 *
 * #3987 — every debounce and delayed restore is bound to the conversation that
 * started it. A switch cancels both timers, saves only a composer that still
 * belongs to the departing key, and restores the destination once. A timer
 * left over from the previous thread can therefore never delete the draft the
 * person is arriving at, and text typed during the restore is kept.
 */
(function (window, document) {
  var DRAFT_PREFIX = "gb-chat-draft:";
  var ANCHOR_PREFIX = "gb-chat-anchor:";
  var SAVE_DELAY = 200;
  var RESTORE_DELAY = 180;
  var STATE = {
    key: "",
    bootstrapped: false,
    timer: 0,
    anchorTimer: 0,
    restoreTimer: 0,
    gen: 0,
    shown: false,
    restoring: false,
    bound: false
  };

  function storage(kind) {
    try { return window[kind]; } catch (error) { return null; }
  }

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    if (!params) return fallback;
    return String(fallback).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }

  function sessionKey() {
    var cs = window.ChatState || {};
    var id = cs.currentSessionId || "";
    var bot = cs.currentBotId || "default";
    return String(id || ("bot:" + bot));
  }

  function composer() {
    return document.getElementById("messageInput");
  }

  function dispatchInput(input) {
    try { input.dispatchEvent(new window.Event("input", { bubbles: true })); } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "GBChatDrafts.input");
    }
  }

  function draftKey(key) {
    return DRAFT_PREFIX + (key || STATE.key || sessionKey());
  }

  // The first Chat mount can receive a Vibe mention before the server
  // assigns a conversation. Never persist that prefill as a bot-wide draft.
  function launchMention(input) {
    if (!input || STATE.gen !== 0 || STATE.key.indexOf("bot:") !== 0) return "";
    var host = document.getElementById("window-body-chat");
    var params = host && host.__gbWindowParams;
    var message = params && params.message;
    return typeof message === "string" && message.charAt(0) === "@" &&
      input.value === message && !input.__gbDraftEdited ? message : "";
  }

  function save(key) {
    var input = composer();
    var store = storage("localStorage");
    if (!input || !store || !STATE.bootstrapped) return;
    if (launchMention(input)) return;
    var target = draftKey(key);
    try {
      if (String(input.value || "").trim()) store.setItem(target, input.value);
      else store.removeItem(target);
    } catch (error) { /* a full store must not break typing */ }
  }

  function clear() {
    if (STATE.timer) {
      window.clearTimeout(STATE.timer);
      STATE.timer = 0;
    }
    var store = storage("localStorage");
    var target = draftKey(sessionKey() || STATE.key);
    try {
      if (store) store.removeItem(target);
    } catch (error) { /* a full store must not break typing */ }
    STATE.shown = true;
  }

  function restore(key, generation) {
    if (generation !== undefined && (generation !== STATE.gen || key !== STATE.key)) return;
    var input = composer();
    var store = storage("localStorage");
    if (!input || !store) return;
    var target = key || STATE.key || sessionKey();
    var value = "";
    try { value = store.getItem(draftKey(target)) || ""; } catch (error) { value = ""; }
    /* A composer the person already typed in — even back to empty — belongs to
       the destination; a delayed restore never overwrites it. */
    if (STATE.shown || String(input.value || "").trim()) {
      STATE.shown = true;
      return;
    }
    if (!value) {
      STATE.shown = true;
      return;
    }
    STATE.restoring = true;
    try {
      input.value = value;
      dispatchInput(input);
    } finally {
      STATE.restoring = false;
    }
    STATE.shown = true;
  }

  function saveAnchor() {
    var log = document.getElementById("messages");
    var store = storage("localStorage");
    if (!log || !store) return;
    var messages = log.querySelectorAll(".message");
    var id = "";
    for (var i = 0; i < messages.length; i++) {
      if (messages[i].offsetTop + messages[i].offsetHeight >= log.scrollTop) {
        id = messages[i].dataset.messageId || messages[i].dataset.gbAskId || "";
        break;
      }
    }
    try { store.setItem(ANCHOR_PREFIX + (STATE.key || sessionKey()), JSON.stringify({ id: id, top: log.scrollTop })); }
    catch (error) { /* ignore */ }
  }

  function restoreAnchor() {
    var log = document.getElementById("messages");
    var store = storage("localStorage");
    if (!log || !store) return;
    var anchor = null;
    try { anchor = JSON.parse(store.getItem(ANCHOR_PREFIX + (STATE.key || sessionKey())) || "null"); } catch (error) { anchor = null; }
    if (!anchor) return;
    var target = anchor.id ? log.querySelector('[data-message-id="' + anchor.id + '"]') : null;
    if (target) target.scrollIntoView({ block: "start" });
    else if (typeof anchor.top === "number") log.scrollTop = anchor.top;
  }

  function conversationTitle(key) {
    var items = document.querySelectorAll ? document.querySelectorAll(".chat-sidebar-conv-item") : [];
    for (var i = 0; i < items.length; i++) {
      var item = items[i];
      if (!item || !item.dataset || String(item.dataset.sessionId || "") !== String(key || "")) continue;
      var name = item.querySelector ? item.querySelector(".chat-sidebar-conv-name") : null;
      var title = name && name.textContent ? String(name.textContent).trim() : "";
      if (title) return title;
    }
    return t("chat-conversation-untitled", "Untitled conversation");
  }

  function liveRegion() {
    var region = document.getElementById("gbChatDraftLive");
    if (region || typeof document.createElement !== "function") return region;
    var host = document.getElementById("chatContentWrapper") || document.body;
    if (!host || typeof host.appendChild !== "function") return null;
    region = document.createElement("div");
    region.id = "gbChatDraftLive";
    region.className = "sr-only";
    if (region.setAttribute) {
      region.setAttribute("role", "status");
      region.setAttribute("aria-live", "polite");
      region.setAttribute("aria-atomic", "true");
    }
    host.appendChild(region);
    return region;
  }

  function announceActive(key) {
    var region = liveRegion();
    if (!region) return;
    region.textContent = t("chat-conversation-active", "Active conversation: {title}", {
      title: conversationTitle(key)
    });
  }

  function focusIfRetained(input, keepFocus) {
    if (!keepFocus || !input || typeof input.focus !== "function") return;
    var active = document.activeElement;
    /* The switch itself does not blur the composer. Only take focus back when
       nothing else claimed it while the destination was loading. */
    if (active === input || active === document.body || !active) input.focus();
  }

  function composerOwned(input) {
    return STATE.shown || !!(input && String(input.value || "").trim());
  }

  function onMaybeChanged() {
    var key = sessionKey();
    if (!STATE.key) {
      STATE.key = key;
      STATE.bootstrapped = true;
      restore();
      restoreAnchor();
      return;
    }
    if (key === STATE.key) return;

    /* The departing thread's debounce and any pending restore are cancelled
       before the key changes, so neither can act on the destination. */
    window.clearTimeout(STATE.timer);
    STATE.timer = 0;
    window.clearTimeout(STATE.restoreTimer);
    STATE.restoreTimer = 0;

    var input = composer();
    var initialMention = key.indexOf("bot:") !== 0 ? launchMention(input) : "";
    var keepFocus = !!input && document.activeElement === input;

    /* Only a composer still showing the departing conversation is its draft.
       After a switch the composer is intentionally blank while the destination
       loads, so a second switch must not save that blank as a deletion of the
       destination's stored draft. */
    if (composerOwned(input)) {
      save(STATE.key);
      saveAnchor();
    }

    STATE.key = key;
    STATE.gen += 1;
    STATE.shown = false;
    if (input) {
      input.value = "";
      /* #4173 — a cleared/switched draft returns to the compact idle height,
         not the previous multiline inline height. */
      if (input.tagName === "TEXTAREA") input.style.height = "";
    }

    var generation = STATE.gen;
    STATE.restoreTimer = window.setTimeout(function () {
      STATE.restoreTimer = 0;
      if (generation !== STATE.gen || STATE.key !== key) return;
      var untouched = !STATE.shown;
      restore(key, generation);
      if (initialMention && untouched && input && !input.value && input === composer()) {
        input.value = initialMention;
        dispatchInput(input);
      }
      restoreAnchor();
      focusIfRetained(input, keepFocus);
      announceActive(key);
    }, RESTORE_DELAY);
  }

  function bind() {
    var input = composer();
    liveRegion();
    if (input && input.dataset.gbDraftBound !== "1") {
      input.dataset.gbDraftBound = "1";
      input.addEventListener("input", function () {
        if (STATE.restoring) return;
        input.__gbDraftEdited = true;
        STATE.shown = true;
        var key = STATE.key || sessionKey();
        window.clearTimeout(STATE.timer);
        STATE.timer = window.setTimeout(function () {
          STATE.timer = 0;
          if (key !== STATE.key || !STATE.shown) return;
          save(key);
        }, SAVE_DELAY);
      });
      input.addEventListener("blur", function () {
        if (composerOwned(input)) save(STATE.key);
      });
    }
    var log = document.getElementById("messages");
    if (log && log.dataset.gbAnchorBound !== "1") {
      log.dataset.gbAnchorBound = "1";
      log.addEventListener("scroll", function () {
        window.clearTimeout(STATE.anchorTimer);
        STATE.anchorTimer = window.setTimeout(saveAnchor, 300);
      }, { passive: true });
    }
    if (STATE.bound) return true;
    STATE.bound = true;
    window.addEventListener("gb-chat-session-changed", onMaybeChanged);
    document.addEventListener("gb:deep-link", function (event) {
      var appId = String((event.detail && event.detail.appId) || "");
      if (appId.indexOf("chat") === 0) window.setTimeout(onMaybeChanged, 80);
    });
    window.setInterval(onMaybeChanged, 800);
    return true;
  }

  function boot() {
    if (!composer()) return false;
    if (!STATE.key) STATE.key = sessionKey();
    STATE.bootstrapped = true;
    bind();
    restore();
    restoreAnchor();
    return true;
  }

  window.GBChatDrafts = { boot: boot, save: save, restore: restore, sessionKey: sessionKey, clear: clear };

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  var tries = 0;
  var retry = window.setInterval(function () {
    if (boot() || ++tries > 30) window.clearInterval(retry);
  }, 120);
})(window, document);
