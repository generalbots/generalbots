"use strict";
/*
 * #3490 — Ask about a message without losing the conversation.
 *
 * The quote chip above the composer anchors one message. Jump back scrolls to
 * it inside the same conversation. The question stays in the normal composer,
 * so an existing draft is never replaced, nothing is sent automatically, and
 * removing the chip leaves the typed question untouched. Cross-app handoffs
 * arrive through the shared botui/ui/suite/js/entity-chat.js draft.
 */
(function (window, document) {
  var HANDOFF_KEY = "gb-entity-chat-handoff";
  var RETURN_KEY = "gb-chat-return-context";
  var DRAFT_PREFIX = "gb-chat-draft:";
  var ANCHOR_PREFIX = "gb-chat-anchor:";
  var HANDOFF_TTL = 10 * 60 * 1000;

  var state = {
    ctx: null,
    seededValue: "",
    bootstrapped: false,
    sessionKey: "",
    draftTimer: 0,
    anchorTimer: 0,
    announcing: false
  };

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function escapeText(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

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

  function footer() {
    var input = composer();
    var form = document.getElementById("chatForm");
    return document.querySelector("#chat-app footer") ||
      (form && form.parentNode) || (input && input.parentNode) || null;
  }

  function chip() {
    return document.getElementById("gbChatAskAbout");
  }

  function ensureChip() {
    if (chip()) return chip();
    var host = footer();
    if (!host) return null;
    var form = document.getElementById("chatForm");
    var el = document.createElement("div");
    el.id = "gbChatAskAbout";
    el.className = "gb-chat-ask";
    el.hidden = true;
    el.setAttribute("role", "group");
    el.setAttribute("aria-label", t("chat-ask-about", "Ask about this"));
    el.innerHTML =
      '<span class="gb-chat-ask-mark" aria-hidden="true">\u201c</span>' +
      '<span class="gb-chat-ask-text"></span>' +
      '<span class="gb-chat-ask-audience"></span>' +
      '<button type="button" class="gb-chat-ask-jump"></button>' +
      '<button type="button" class="gb-chat-ask-insert" hidden></button>' +
      '<button type="button" class="gb-chat-ask-remove"></button>' +
      '<span class="gb-chat-ask-status sr-only" role="status" aria-live="polite"></span>';
    var jump = el.querySelector(".gb-chat-ask-jump");
    var insert = el.querySelector(".gb-chat-ask-insert");
    var remove = el.querySelector(".gb-chat-ask-remove");
    jump.addEventListener("click", jumpBack);
    insert.addEventListener("click", insertQuestion);
    remove.addEventListener("click", removeChip);
    if (form && form.parentNode === host) host.insertBefore(el, form);
    else host.appendChild(el);
    return el;
  }

  function announce(message, kind) {
    var el = ensureChip();
    if (!el) return;
    var region = el.querySelector(".gb-chat-ask-status");
    if (region) region.textContent = message || "";
    if (kind === "error") el.classList.add("is-error");
    else el.classList.remove("is-error");
  }

  function setQuestionButton(visible) {
    var el = ensureChip();
    if (!el) return;
    var button = el.querySelector(".gb-chat-ask-insert");
    if (!button) return;
    button.hidden = !visible;
    button.textContent = t("chat-ask-about-insert", "Insert question");
  }

  function render() {
    var el = ensureChip();
    if (!el) return;
    var ctx = state.ctx;
    el.hidden = !ctx;
    if (!ctx) return;
    el.querySelector(".gb-chat-ask-text").textContent = ctx.excerpt
      ? t("chat-ask-about-context", "About {author}: \u201c{excerpt}\u201d", {
          author: ctx.author || t("chat-message", "message"),
          excerpt: ctx.excerpt
        })
      : t("chat-ask-about-unavailable", "This message is no longer available.");
    el.querySelector(".gb-chat-ask-audience").textContent = ctx.audience
      ? t("chat-ask-about-audience", "Audience: {audience}", { audience: ctx.audience })
      : "";
    el.querySelector(".gb-chat-ask-jump").textContent = t("chat-ask-about-jump", "Jump back");
    el.querySelector(".gb-chat-ask-remove").textContent = "\u00d7";
    var removeLabel = t("chat-ask-about-remove", "Remove quote");
    el.querySelector(".gb-chat-ask-remove").setAttribute("aria-label", removeLabel);
    el.querySelector(".gb-chat-ask-remove").setAttribute("title", removeLabel);
    setQuestionButton(Boolean(ctx.question && composer() && composer().value.trim()));
  }

  function dispatchInput(input) {
    try { input.dispatchEvent(new window.Event("input", { bubbles: true })); } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "GBChatAskAbout.input");
    }
  }

  function seedQuestion(question) {
    var input = composer();
    if (!input || !question) return false;
    if (String(input.value || "").trim()) {
      setQuestionButton(true);
      return false;
    }
    input.value = question;
    state.seededValue = question;
    dispatchInput(input);
    return true;
  }

  function insertQuestion() {
    var input = composer();
    if (!input || !state.ctx || !state.ctx.question) return;
    var question = state.ctx.question;
    var current = String(input.value || "");
    if (current.indexOf(question) === -1) {
      input.value = current.trim() ? current.replace(/\s*$/, "") + "\n\n" + question : question;
      state.seededValue = question;
      dispatchInput(input);
    }
    setQuestionButton(false);
    input.focus();
  }

  function removeChip() {
    state.ctx = null;
    storage("sessionStorage").removeItem(RETURN_KEY);
    render();
    announce(t("chat-ask-about-removed", "Quote removed."));
    var input = composer();
    if (input && typeof input.focus === "function") input.focus({ preventScroll: true });
  }

  function rememberReturn() {
    if (!state.ctx || !state.ctx.return) return;
    var store = storage("sessionStorage");
    if (!store) return;
    try { store.setItem(RETURN_KEY, JSON.stringify(state.ctx.return)); } catch (error) { /* ignore */ }
  }

  function jumpBack() {
    var ctx = state.ctx;
    if (!ctx) return;
    var store = storage("sessionStorage");
    var ret = ctx.return || null;
    if (!ret && store) {
      try { ret = JSON.parse(store.getItem(RETURN_KEY) || "null"); } catch (error) { ret = null; }
    }
    if (ret && ret.app && ret.app !== "chat") {
      if (typeof window.openDeepLink === "function") {
        window.openDeepLink(ret.app, ret.params || {});
        return;
      }
    }
    var id = (ret && ret.messageId) || ctx.messageId;
    var safe = String(id || "").replace(/"/g, "");
    var target = id ? (document.querySelector('[data-message-id="' + safe + '"]') ||
      document.querySelector('[data-gb-ask-id="' + safe + '"]')) : null;
    if (!target || target.isConnected === false) {
      state.ctx.excerpt = "";
      state.ctx.messageId = "";
      if (store) store.removeItem(RETURN_KEY);
      render();
      announce(t("chat-ask-about-unavailable", "This message is no longer available."), "error");
      return;
    }
    target.scrollIntoView({ block: "center", behavior: "smooth" });
    target.classList.add("gb-chat-ask-anchor");
    window.setTimeout(function () { target.classList.remove("gb-chat-ask-anchor"); }, 1600);
    var input = composer();
    if (input && typeof input.focus === "function") input.focus({ preventScroll: true });
  }

  function messageText(div) {
    if (!div) return "";
    var textEl = div.querySelector(".gb-message-text");
    var raw = textEl ? (textEl.innerText || textEl.textContent || "") :
      (div.innerText || div.textContent || "");
    return String(raw || "").replace(/\s+/g, " ").trim().slice(0, 180);
  }

  function messageId(div) {
    if (!div) return "";
    if (div.dataset.messageId) return String(div.dataset.messageId);
    if (!div.dataset.gbAskId) div.dataset.gbAskId = "msg-" + Date.now().toString(36) + "-" +
      Math.floor(Math.random() * 1e4).toString(36);
    return div.dataset.gbAskId;
  }

  function authorFor(sender) {
    if (sender === "user") return t("chat-you", "You");
    var cs = window.ChatState || {};
    return cs.currentBotName || t("chat-assistant", "Assistant");
  }

  function audienceFor() {
    var cs = window.ChatState || {};
    return cs.currentSessionId || cs.currentBotName || t("chat-this-conversation", "This conversation");
  }

  function applyContext(ctx, options) {
    var opts = options || {};
    state.ctx = ctx;
    rememberReturn();
    render();
    if (ctx && ctx.question) seedQuestion(ctx.question);
    if (!opts.silent) {
      announce(ctx && ctx.question
        ? t("chat-ask-about-added", "Quote added. Your draft was kept.")
        : t("chat-ask-about-reply", "Reply quote added. Your draft was kept."));
    }
    var input = composer();
    if (input && typeof input.focus === "function") input.focus({ preventScroll: true });
  }

  function contextFromMessage(div, sender, question) {
    return {
      messageId: messageId(div),
      excerpt: messageText(div),
      author: authorFor(sender),
      audience: audienceFor(),
      sessionId: sessionKey(),
      question: question || "",
      return: { app: "chat", messageId: messageId(div), params: {} }
    };
  }

  function checkAccess(ctx) {
    return Boolean(ctx && ctx.sessionId === sessionKey());
  }

  function askAbout(div, sender) {
    var ctx = contextFromMessage(div, sender, t("chat-ask-about-question", "What does this message mean?"));
    if (!GBEntityChat()) {
      applyContext(ctx, {});
      return;
    }
    var result = GBEntityChat().handoff("chat-message:" + ctx.messageId, ctx.excerpt, ctx.question, {
      noNavigate: true,
      checkAccess: function () { return div.isConnected && checkAccess(ctx); }
    });
    if (!result || !result.ok) {
      announce((result && result.reason) || t("chat-ask-about-unavailable", "This message is no longer available."), "error");
      return;
    }
    // The shared helper dispatches gb:entity-chat-handoff synchronously; the
    // listener above already consumed it. Apply only when it did not.
    if (!state.ctx || state.ctx.messageId !== ctx.messageId) {
      consumePayload(result.payload || ctx, { silent: true });
      applyContext(state.ctx, {});
    }
  }

  function replyTo(div, sender) {
    var ctx = contextFromMessage(div, sender, "");
    applyContext(ctx, {});
  }

  function GBEntityChat() {
    return window.GBEntityChat || null;
  }

  function contextFromPayload(payload) {
    var question = String(payload.question || "");
    var context = String(payload.context || "").trim();
    return {
      messageId: "",
      excerpt: context,
      author: "",
      audience: audienceFor(),
      sessionId: sessionKey(),
      question: question,
      return: readReturn(),
      crossApp: true
    };
  }

  function readReturn() {
    var store = storage("sessionStorage");
    if (!store) return null;
    try { return JSON.parse(store.getItem(RETURN_KEY) || "null"); } catch (error) { return null; }
  }

  function consumePayload(payload, options) {
    if (!payload || state.announcing) return;
    state.announcing = true;
    try {
      applyContext(contextFromPayload(payload), options);
    } finally {
      state.announcing = false;
    }
  }

  function consumeStoredHandoff() {
    var store = storage("localStorage");
    if (!store) return false;
    var raw = null;
    try { raw = store.getItem(HANDOFF_KEY); } catch (error) { raw = null; }
    if (!raw) return false;
    var payload = null;
    try { payload = JSON.parse(raw); } catch (error) { payload = null; }
    try { store.removeItem(HANDOFF_KEY); } catch (error) { /* ignore */ }
    if (!payload || (payload.createdAt && Date.now() - payload.createdAt > HANDOFF_TTL)) return false;
    consumePayload(payload, {});
    return true;
  }

  function bindComposer() {
    var input = composer();
    if (!input || input.dataset.gbAskBound === "1") return;
    input.dataset.gbAskBound = "1";
    input.addEventListener("input", function () {
      if (state.ctx && state.ctx.question && input.value.indexOf(state.ctx.question) === -1) {
        setQuestionButton(Boolean(input.value.trim()));
      } else if (state.ctx) {
        setQuestionButton(false);
      }
      window.clearTimeout(state.draftTimer);
      state.draftTimer = window.setTimeout(saveDraft, 200);
    });
    input.addEventListener("blur", saveDraft);
  }

  function draftKey(key) { return DRAFT_PREFIX + (key || sessionKey()); }

  function saveDraft() {
    var input = composer();
    var store = storage("localStorage");
    if (!input || !store || !state.bootstrapped) return;
    var key = draftKey(state.sessionKey || sessionKey());
    try {
      if (String(input.value || "").trim()) store.setItem(key, input.value);
      else store.removeItem(key);
    } catch (error) { /* full store must not break typing */ }
  }

  function restoreDraft() {
    var input = composer();
    var store = storage("localStorage");
    if (!input || !store) return;
    var value = "";
    try { value = store.getItem(draftKey(sessionKey())) || ""; } catch (error) { value = ""; }
    if (!value) return;
    if (!String(input.value || "").trim()) {
      input.value = value;
      dispatchInput(input);
    }
  }

  function anchorKey(key) { return ANCHOR_PREFIX + (key || sessionKey()); }

  function saveAnchor() {
    var log = document.getElementById("messages");
    var store = storage("localStorage");
    if (!log || !store) return;
    var messages = log.querySelectorAll(".message");
    var id = "";
    var top = log.scrollTop;
    for (var i = 0; i < messages.length; i++) {
      if (messages[i].offsetTop + messages[i].offsetHeight >= top) {
        id = messages[i].dataset.gbAskId || messages[i].dataset.messageId || "";
        break;
      }
    }
    try { store.setItem(anchorKey(), JSON.stringify({ id: id, top: top })); } catch (error) { /* ignore */ }
  }

  function restoreAnchor() {
    var log = document.getElementById("messages");
    var store = storage("localStorage");
    if (!log || !store) return;
    var anchor = null;
    try { anchor = JSON.parse(store.getItem(anchorKey()) || "null"); } catch (error) { anchor = null; }
    if (!anchor) return;
    var target = anchor.id ? log.querySelector('[data-gb-ask-id="' + anchor.id + '"]') : null;
    if (target) target.scrollIntoView({ block: "start" });
    else if (typeof anchor.top === "number") log.scrollTop = anchor.top;
  }

  function onSessionMaybeChanged() {
    var key = sessionKey();
    if (!state.sessionKey) {
      state.sessionKey = key;
      state.bootstrapped = true;
      restoreDraft();
      restoreAnchor();
      return;
    }
    if (key === state.sessionKey) return;
    saveDraft();
    saveAnchor();
    state.sessionKey = key;
    state.ctx = null;
    render();
    var input = composer();
    if (input) input.value = "";
    window.setTimeout(function () {
      restoreDraft();
      restoreAnchor();
    }, 180);
  }

  function bindQa() {
    var log = document.getElementById("messages");
    if (!log || log.dataset.gbAskLongPress === "1") return;
    log.dataset.gbAskLongPress = "1";
    var timer = 0;
    var startY = 0;
    log.addEventListener("touchstart", function (event) {
      var message = event.target.closest ? event.target.closest(".message") : null;
      if (!message) return;
      startY = event.touches && event.touches[0] ? event.touches[0].clientY : 0;
      window.clearTimeout(timer);
      timer = window.setTimeout(function () { message.classList.add("gb-actions-open"); }, 550);
    }, { passive: true });
    function clear(event) {
      window.clearTimeout(timer);
      var message = event && event.target && event.target.closest ? event.target.closest(".message") : null;
      if (message) window.setTimeout(function () { message.classList.remove("gb-actions-open"); }, 1200);
    }
    log.addEventListener("touchend", clear, { passive: true });
    log.addEventListener("touchcancel", clear, { passive: true });
    log.addEventListener("touchmove", function (event) {
      var y = event.touches && event.touches[0] ? event.touches[0].clientY : startY;
      if (Math.abs(y - startY) > 10) window.clearTimeout(timer);
    }, { passive: true });
    log.addEventListener("contextmenu", function (event) {
      var message = event.target.closest ? event.target.closest(".message") : null;
      if (!message) return;
      message.classList.add("gb-actions-open");
      event.preventDefault();
    });
    log.addEventListener("scroll", function () {
      window.clearTimeout(state.anchorTimer);
      state.anchorTimer = window.setTimeout(saveAnchor, 300);
    }, { passive: true });
  }

  function boot() {
    if (!composer()) return false;
    state.sessionKey = state.sessionKey || sessionKey();
    bindComposer();
    bindQa();
    state.bootstrapped = true;
    restoreDraft();
    restoreAnchor();
    consumeStoredHandoff();
    if (!state.watch) {
      state.watch = window.setInterval(onSessionMaybeChanged, 800);
    }
    return true;
  }

  window.addEventListener("gb:entity-chat-handoff", function (event) {
    if (event && event.detail) consumePayload(event.detail, {});
  });
  window.addEventListener("gb-chat-session-changed", function () { onSessionMaybeChanged(); });
  document.addEventListener("gb:deep-link", function (event) {
    var appId = String((event.detail && event.detail.appId) || "");
    if (appId.indexOf("chat") !== 0) return;
    window.setTimeout(function () { consumeStoredHandoff(); bindComposer(); }, 60);
  });
  document.addEventListener("gb-chat-message-sent", function () {
    state.ctx = null;
    state.seededValue = "";
    render();
  });

  window.GBChatAskAbout = {
    askAbout: askAbout,
    replyTo: replyTo,
    jumpBack: jumpBack,
    removeChip: removeChip,
    insertQuestion: insertQuestion,
    consumeStoredHandoff: consumeStoredHandoff,
    boot: boot
  };

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  var tries = 0;
  var retry = window.setInterval(function () {
    if (boot() || ++tries > 30) window.clearInterval(retry);
  }, 120);
})(window, document);
