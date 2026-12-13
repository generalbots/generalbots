"use strict";
/*
 * #3490 — per-conversation draft and scroll anchor for Chat.
 *
 * Switching threads saves the composer text and the visible message, then
 * restores them when the person returns. The Ask-about chip and the normal
 * composer both benefit: the quote flow never needs to clear a draft.
 */
(function (window, document) {
  var DRAFT_PREFIX = "gb-chat-draft:";
  var ANCHOR_PREFIX = "gb-chat-anchor:";
  var STATE = { key: "", bootstrapped: false, timer: 0, anchorTimer: 0, bound: false };

  function storage(kind) {
    try { return window[kind]; } catch (error) { return null; }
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

  function save() {
    var input = composer();
    var store = storage("localStorage");
    if (!input || !store || !STATE.bootstrapped) return;
    var key = DRAFT_PREFIX + (STATE.key || sessionKey());
    try {
      if (String(input.value || "").trim()) store.setItem(key, input.value);
      else store.removeItem(key);
    } catch (error) { /* a full store must not break typing */ }
  }

  function restore() {
    var input = composer();
    var store = storage("localStorage");
    if (!input || !store) return;
    var value = "";
    try { value = store.getItem(DRAFT_PREFIX + sessionKey()) || ""; } catch (error) { value = ""; }
    if (!value || String(input.value || "").trim()) return;
    input.value = value;
    dispatchInput(input);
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
    try { anchor = JSON.parse(store.getItem(ANCHOR_PREFIX + sessionKey()) || "null"); } catch (error) { anchor = null; }
    if (!anchor) return;
    var target = anchor.id ? log.querySelector('[data-message-id="' + anchor.id + '"]') : null;
    if (target) target.scrollIntoView({ block: "start" });
    else if (typeof anchor.top === "number") log.scrollTop = anchor.top;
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
    save();
    saveAnchor();
    STATE.key = key;
    var input = composer();
    if (input) input.value = "";
    window.setTimeout(function () {
      restore();
      restoreAnchor();
    }, 180);
  }

  function bind() {
    var input = composer();
    if (input && input.dataset.gbDraftBound !== "1") {
      input.dataset.gbDraftBound = "1";
      input.addEventListener("input", function () {
        window.clearTimeout(STATE.timer);
        STATE.timer = window.setTimeout(save, 200);
      });
      input.addEventListener("blur", save);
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
    STATE.key = STATE.key || sessionKey();
    STATE.bootstrapped = true;
    bind();
    restore();
    restoreAnchor();
    return true;
  }

  window.GBChatDrafts = { boot: boot, save: save, restore: restore, sessionKey: sessionKey };

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  var tries = 0;
  var retry = window.setInterval(function () {
    if (boot() || ++tries > 30) window.clearInterval(retry);
  }, 120);
})(window, document);
