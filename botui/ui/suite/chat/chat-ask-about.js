"use strict";
/*
 * #3490 — nothing is sent automatically by the quote chip: it anchors one
 * message, keeps the normal composer and the typed question, and leaves both
 * intact when the chip is removed. Cross-app handoffs use js/entity-chat.js.
 */
(function (window, document) {
  var HANDOFF_KEY = "gb-entity-chat-handoff";
  var RETURN_KEY = "gb-chat-return-context";
  var SOURCE_KEY = "gb-work-item-source";
  var HANDOFF_TTL = 10 * 60 * 1000;
  var STATE = { ctx: null, announcing: false, applying: false, bound: false };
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
  function storage(kind) {
    try { return window[kind]; } catch (error) { return null; }
  }
  function sessionKey() {
    if (window.GBChatDrafts && typeof window.GBChatDrafts.sessionKey === "function") {
      return window.GBChatDrafts.sessionKey();
    }
    var cs = window.ChatState || {};
    return String(cs.currentSessionId || ("bot:" + (cs.currentBotId || "default")));
  }
  function isClosingNode(node) {
    var current = node;
    while (current) {
      if (current.classList && typeof current.classList.contains === "function" &&
          current.classList.contains("closing")) return true;
      if (current.dataset && current.dataset.gbChatClosing === "1") return true;
      current = current.parentNode || null;
    }
    return false;
  }
  function chatRoot() {
    if (typeof document.querySelectorAll === "function") {
      var roots = document.querySelectorAll("#window-body-chat");
      var live = null;
      for (var i = 0; i < roots.length; i += 1) {
        if (!isClosingNode(roots[i])) live = roots[i];
      }
      if (live) return live;
    }
    var root = document.getElementById("window-body-chat") ||
      document.getElementById("chat-app") || null;
    return root && !isClosingNode(root) ? root : null;
  }
  function composer() {
    var root = chatRoot();
    if (root && typeof root.querySelector === "function") {
      var inRoot = root.querySelector("#messageInput");
      if (inRoot && inRoot.id === "messageInput") return inRoot;
    }
    var input = document.getElementById("messageInput");
    return input && !isClosingNode(input) ? input : null;
  }
  function handoffReady() {
    var root = chatRoot();
    var input = composer();
    return !!(STATE.bound && input && input.isConnected !== false &&
      !isClosingNode(input) &&
      root && root.dataset && root.dataset.gbChatAskReady === "1" &&
      root.dataset.gbChatSessionReady === "1");
  }
  function sourceChip() {
    return document.getElementById("gbChatSourceChip");
  }
  function workItemApi() {
    return window.GBEntityChat && window.GBEntityChat.workItem || null;
  }
  function ensureSourceChip() {
    if (sourceChip()) return sourceChip();
    var host = footer();
    if (!host || typeof document.createElement !== "function") return null;
    var form = document.getElementById("chatForm");
    var el = document.createElement("div");
    el.id = "gbChatSourceChip";
    el.className = "gb-chat-source-chip";
    el.hidden = true;
    el.setAttribute("role", "group");
    el.setAttribute("aria-label", t("work-item-source-chip-label", "Work item source"));
    el.innerHTML =
      '<span class="gb-chat-source-kind"></span>' +
      '<span class="gb-chat-source-title"></span>' +
      '<button type="button" class="gb-chat-source-return"></button>' +
      '<button type="button" class="gb-chat-source-remove"></button>' +
      '<span class="gb-chat-source-status sr-only" role="status" aria-live="polite"></span>';
    var returnButton = el.querySelector(".gb-chat-source-return");
    var removeButton = el.querySelector(".gb-chat-source-remove");
    if (returnButton) returnButton.addEventListener("click", returnToSource);
    if (removeButton) removeButton.addEventListener("click", removeSourceChip);
    if (form && form.parentNode === host) host.insertBefore(el, form);
    else host.appendChild(el);
    return el;
  }
  function announceSource(message, kind) {
    var el = ensureSourceChip();
    if (!el) return;
    var region = el.querySelector(".gb-chat-source-status");
    if (region) region.textContent = message || "";
    if (kind === "error") el.classList.add("is-error");
    else el.classList.remove("is-error");
  }
  function renderSourceChip(item) {
    var el = ensureSourceChip();
    if (!el) return;
    var api = workItemApi();
    var source = item === null ? null : (item || (api && api.read ? api.read() : null));
    el.hidden = !source;
    if (!source) return;
    var kindLabel = t("work-item-source-" + source.kind, source.kind === "mail" ? "Mail" : "Calendar");
    var kindEl = el.querySelector(".gb-chat-source-kind");
    var titleEl = el.querySelector(".gb-chat-source-title");
    var returnButton = el.querySelector(".gb-chat-source-return");
    var removeButton = el.querySelector(".gb-chat-source-remove");
    if (kindEl) kindEl.textContent = kindLabel;
    if (titleEl) titleEl.textContent = source.label || source.id || "";
    if (returnButton) returnButton.textContent = t("work-item-return", "Back to source");
    if (removeButton) {
      var removeLabel = t("work-item-remove", "Remove source");
      removeButton.textContent = "\u00d7";
      removeButton.setAttribute("aria-label", removeLabel);
      removeButton.setAttribute("title", removeLabel);
    }
    el.setAttribute("data-work-item-kind", source.kind);
    return el;
  }
  function closeSourceChip() {
    var el = sourceChip();
    if (el) el.hidden = true;
    var store = storage("sessionStorage");
    if (store) { try { store.removeItem(SOURCE_KEY); } catch (error) { /* ignore */ } }
  }
  function removeSourceChip() {
    var api = workItemApi();
    if (api && typeof api.clear === "function") api.clear();
    closeSourceChip();
    announceSource(t("work-item-removed", "Source removed. Your draft is unchanged."));
    var input = composer();
    if (input && typeof input.focus === "function") input.focus({ preventScroll: true });
  }
  function returnToSource() {
    var api = workItemApi();
    var source = api && typeof api.read === "function" ? api.read() : null;
    if (!source) {
      closeSourceChip();
      announceSource(t("work-item-return-unavailable", "The source is no longer available."), "error");
      return false;
    }
    if (typeof api.returnTo === "function") {
      var moved = api.returnTo(source);
      if (!moved) {
        announceSource(t("work-item-return-unavailable", "The source is no longer available."), "error");
        return false;
      }
      announceSource(t("work-item-returned", "Returned to the source."));
      return true;
    }
    return false;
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
    el.querySelector(".gb-chat-ask-jump").addEventListener("click", jumpBack);
    el.querySelector(".gb-chat-ask-insert").addEventListener("click", insertQuestion);
    el.querySelector(".gb-chat-ask-remove").addEventListener("click", removeChip);
    if (window.GBChatAskNotes) window.GBChatAskNotes.mount(el, removeNotes);
    if (form && form.parentNode === host) host.insertBefore(el, form);
    else host.appendChild(el);
    ensureSourceChip();
    renderSourceChip();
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
    var ctx = STATE.ctx;
    el.hidden = !ctx;
    if (!ctx) return;
    el.querySelector(".gb-chat-ask-text").textContent = ctx.excerpt
      ? t("chat-ask-about-context", "About {author}: \u201c{excerpt}\u201d",
        { author: ctx.author || t("chat-message", "message"), excerpt: ctx.excerpt })
      : t("chat-ask-about-unavailable", "This message is no longer available.");
    el.querySelector(".gb-chat-ask-audience").textContent = ctx.audience
      ? t("chat-ask-about-audience", "Audience: {audience}", { audience: ctx.audience }) : "";
    if (window.GBChatAskNotes) window.GBChatAskNotes.render(el, ctx);
    el.querySelector(".gb-chat-ask-jump").textContent = t("chat-ask-about-jump", "Jump back");
    el.querySelector(".gb-chat-ask-remove").textContent = "\u00d7";
    var removeLabel = t("chat-ask-about-remove", "Remove quote");
    el.querySelector(".gb-chat-ask-remove").setAttribute("aria-label", removeLabel);
    el.querySelector(".gb-chat-ask-remove").setAttribute("title", removeLabel);
    setQuestionButton(Boolean(ctx.question && composer() && composer().value.trim()));
  }
  function removeNotes() {
    if (!STATE.ctx || !STATE.ctx.notes) return;
    if (window.GBChatAskNotes) window.GBChatAskNotes.remove(STATE.ctx.notes);
    STATE.ctx.notes = "";
    STATE.ctx.notesKey = "";
    render();
    announce(t("chat-ask-about-notes-removed", "Speaker notes removed."));
    var input = composer();
    if (input && typeof input.focus === "function") input.focus({ preventScroll: true });
  }
  function dispatchInput(input) {
    try { input.dispatchEvent(new window.Event("input", { bubbles: true })); } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "GBChatAskAbout.input");
    }
  }
  function seedQuestion(question) {
    var input = composer();
    if (!input || !question) return;
    if (String(input.value || "").trim()) {
      setQuestionButton(true);
      return;
    }
    input.value = question;
    dispatchInput(input);
  }
  function insertQuestion() {
    var input = composer();
    if (!input || !STATE.ctx || !STATE.ctx.question) return;
    var question = STATE.ctx.question;
    var current = String(input.value || "");
    if (current.indexOf(question) === -1) {
      input.value = current.trim() ? current.replace(/\s*$/, "") + "\n\n" + question : question;
      dispatchInput(input);
    }
    setQuestionButton(false);
    input.focus();
  }
  function removeChip() {
    if (STATE.ctx && STATE.ctx.notes && window.GBChatAskNotes) window.GBChatAskNotes.remove(STATE.ctx.notes);
    STATE.ctx = null;
    var store = storage("sessionStorage");
    if (store) store.removeItem(RETURN_KEY);
    render();
    announce(t("chat-ask-about-removed", "Quote removed."));
    var input = composer();
    if (input && typeof input.focus === "function") input.focus({ preventScroll: true });
  }
  function rememberReturn() {
    if (!STATE.ctx || !STATE.ctx.return) return;
    var store = storage("sessionStorage");
    if (!store) return;
    try { store.setItem(RETURN_KEY, JSON.stringify(STATE.ctx.return)); } catch (error) { /* ignore */ }
  }
  function jumpBack() {
    var ctx = STATE.ctx;
    if (!ctx) return;
    var store = storage("sessionStorage");
    var ret = ctx.return || null;
    if (!ret && store) {
      try { ret = JSON.parse(store.getItem(RETURN_KEY) || "null"); } catch (error) { ret = null; }
    }
    if (ret && ret.app && ret.app !== "chat") {
      var sourceApi = workItemApi();
      if (ret.workItem && sourceApi && typeof sourceApi.returnTo === "function") {
        sourceApi.returnTo(ret.workItem);
        return;
      }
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
      // #3680 — no return target must not clear the quote, source or draft.
      // Keep the context reviewable and only report that the anchor moved.
      announce(t("chat-ask-about-unavailable", "This message is no longer available."), "error");
      var inputKeep = composer();
      if (inputKeep && typeof inputKeep.focus === "function") inputKeep.focus({ preventScroll: true });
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
    if (STATE.ctx && STATE.ctx.notes &&
        (!ctx || ctx.notesKey !== STATE.ctx.notesKey || ctx.notes !== STATE.ctx.notes) &&
        window.GBChatAskNotes) {
      window.GBChatAskNotes.remove(STATE.ctx.notes);
    }
    STATE.ctx = ctx;
    rememberReturn();
    render();
    if (ctx && ctx.question) seedQuestion(ctx.question);
    if (ctx && ctx.notes && window.GBChatAskNotes) window.GBChatAskNotes.seed(ctx.notes);
    if (!options || options.silent !== true) {
      if (ctx && ctx.notes) {
        announce(t("chat-ask-about-notes-added",
          "Speaker notes added to the draft. Nothing is sent."));
      } else {
        announce(ctx && ctx.question
          ? t("chat-ask-about-added", "Quote added. Your draft was kept.")
          : t("chat-ask-about-reply", "Reply quote added. Your draft was kept."));
      }
    }
    var input = composer();
    if (input && typeof input.focus === "function") input.focus({ preventScroll: true });
  }
  function contextFromMessage(div, sender, question) {
    var id = messageId(div);
    return {
      messageId: id,
      excerpt: messageText(div),
      author: authorFor(sender),
      audience: audienceFor(),
      sessionId: sessionKey(),
      question: question || "",
      notes: "",
      notesKey: "",
      return: { app: "chat", messageId: id, params: {} }
    };
  }
  function checkAccess(ctx) { return Boolean(ctx && ctx.sessionId === sessionKey()); }
  function entityChat() { return window.GBEntityChat || null; }
  function askAbout(div, sender) {
    var ctx = contextFromMessage(div, sender, t("chat-ask-about-question", "What does this message mean?"));
    var helper = entityChat();
    if (!helper) {
      applyContext(ctx);
      return;
    }
    STATE.applying = true;
    var result;
    try {
      result = helper.handoff("chat-message:" + ctx.messageId, ctx.excerpt, ctx.question, {
        noNavigate: true,
        checkAccess: function () { return div.isConnected && checkAccess(ctx); }
      });
    } finally {
      STATE.applying = false;
    }
    if (!result || !result.ok) {
      announce((result && result.reason) || t("chat-ask-about-unavailable", "This message is no longer available."), "error");
      return;
    }
    var store = storage("sessionStorage");
    if (store) {
      try { store.setItem(RETURN_KEY, JSON.stringify(ctx.return)); } catch (error) { /* ignore */ }
    }
    var local = storage("localStorage");
    if (local) { try { local.removeItem(HANDOFF_KEY); } catch (error) { /* ignore */ } }
    consumePayload(result.payload || { context: ctx.excerpt, question: ctx.question });
  }
  function replyTo(div, sender) {
    applyContext(contextFromMessage(div, sender, ""));
  }
  function readReturn() {
    var store = storage("sessionStorage");
    try { return JSON.parse((store && store.getItem(RETURN_KEY)) || "null"); } catch (error) { return null; }
  }
  function contextFromPayload(payload) {
    // #3834 — notes travel outside the question, bound to their deck/slide.
    var bound = window.GBChatAskNotes ? window.GBChatAskNotes.bind(payload) : { notes: "" };
    var entity = payload.entity || {};
    if (payload.workItem) {
      var workApi = workItemApi();
      if (workApi && typeof workApi.remember === "function") {
        workApi.remember(payload.workItem);
      }
      renderSourceChip();
    }
    return {
      messageId: "",
      excerpt: String(payload.context || "").trim(),
      author: "",
      audience: audienceFor(),
      sessionId: sessionKey(),
      source: bound.source || "",
      question: String(payload.question || ""),
      projectId: String(payload.projectId || entity.projectId || ""),
      projectName: String(payload.projectName || entity.projectName || ""),
      branch: String(payload.branch || entity.branch || ""),
      file: String(payload.file || entity.file || ""),
      recheck: typeof payload.recheck === "function" ? payload.recheck : null,
      notes: bound.notes || "",
      notesKey: bound.notesKey || "",
      return: readReturn(),
      crossApp: true
    };
  }
  function consumePayload(payload, options) {
    if (!payload || STATE.announcing) return;
    STATE.announcing = true;
    try { applyContext(contextFromPayload(payload), options); }
    finally { STATE.announcing = false; }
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
    consumePayload(payload);
    return true;
  }
  function bindComposerQuestion() {
    var input = composer();
    if (!input || input.dataset.gbAskBound === "1") return;
    input.dataset.gbAskBound = "1";
    input.addEventListener("input", function () {
      if (!STATE.ctx) return;
      if (STATE.ctx.question && input.value.indexOf(STATE.ctx.question) === -1) {
        setQuestionButton(Boolean(input.value.trim()));
      } else {
        setQuestionButton(false);
      }
    });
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
  }
  function boot() {
    if (!composer()) return false;
    var root = chatRoot();
    if (root && root.dataset) root.dataset.gbChatAskReady = "1";
    bindComposerQuestion();
    bindQa();
    ensureSourceChip();
    renderSourceChip();
    consumeStoredHandoff();
    if (!STATE.bound) {
      STATE.bound = true;
      window.addEventListener("gb:entity-chat-handoff", function (event) {
        if (window.GBChatAskAbout !== API) return;
        if (event && event.detail && !STATE.applying) consumePayload(event.detail);
      });
      window.addEventListener("gb:work-item-source", function (event) {
        renderSourceChip(event && event.detail ? event.detail.item : undefined);
      });
      document.addEventListener("gb:deep-link", function (event) {
        var appId = String((event.detail && event.detail.appId) || "");
        if (appId.indexOf("chat") !== 0) return;
        window.setTimeout(function () { consumeStoredHandoff(); bindComposerQuestion(); }, 60);
      });
      window.addEventListener("gb-chat-message-sent", function () {
        if (STATE.ctx && STATE.ctx.notes && window.GBChatAskNotes) window.GBChatAskNotes.remove(STATE.ctx.notes);
        STATE.ctx = null;
        var store = storage("sessionStorage");
        if (store) store.removeItem(RETURN_KEY);
        render();
      });
      document.addEventListener("gb-window-close", function (event) {
        if (window.GBChatAskAbout !== API) return;
        if (!event || !event.detail || event.detail.id !== "chat") return;
        if (STATE.ctx && STATE.ctx.notes && window.GBChatAskNotes) window.GBChatAskNotes.remove(STATE.ctx.notes);
        STATE.ctx = null;
        var store = storage("sessionStorage");
        if (store) {
          try { store.removeItem(RETURN_KEY); } catch (error) { /* ignore */ }
        }
        render();
      });
      window.setInterval(function () {
        if (STATE.ctx && STATE.ctx.sessionId && STATE.ctx.sessionId !== sessionKey()) {
          if (STATE.ctx.notes && window.GBChatAskNotes) window.GBChatAskNotes.remove(STATE.ctx.notes);
          STATE.ctx = null;
          var store = storage("sessionStorage");
          if (store) store.removeItem(RETURN_KEY);
          render();
        }
      }, 800);
    }
    return true;
  }

  // #3834 — read-only snapshot of the draft Chat holds for review.
  function review() {
    if (!STATE.ctx) return null;
    if (window.GBChatAskNotes) return window.GBChatAskNotes.review(STATE.ctx);
    var snapshot = { source: STATE.ctx.source || "", context: STATE.ctx.excerpt || "",
      question: STATE.ctx.question || "", crossApp: STATE.ctx.crossApp === true };
    ["projectId", "projectName", "branch", "file"].forEach(function (key) {
      if (STATE.ctx[key]) snapshot[key] = STATE.ctx[key];
    });
    if (typeof STATE.ctx.recheck === "function") snapshot.recheck = STATE.ctx.recheck;
    return snapshot;
  }

  function acceptHandoff(payload, options) {
    // #4343 — Chat can be closed when another app hands off a review draft.
    // EntityChat waits for both the composer boot marker and the verified
    // session marker before calling this, so the draft is applied once to the
    // reopened Chat instead of an old/removed composer.
    if (!handoffReady()) return false;
    consumePayload(payload, options);
    return true;
  }
  var API = {
    askAbout: askAbout,
    replyTo: replyTo,
    jumpBack: jumpBack,
    removeChip: removeChip,
    removeNotes: removeNotes,
    insertQuestion: insertQuestion,
    renderSourceChip: renderSourceChip,
    removeSourceChip: removeSourceChip,
    returnToSource: returnToSource,
    consumeStoredHandoff: consumeStoredHandoff,
    acceptHandoff: acceptHandoff,
    isReady: handoffReady,
    review: review,
    boot: boot
  };
  window.GBChatAskAbout = API;

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  var tries = 0;
  var retry = window.setInterval(function () {
    if (boot() || ++tries > 30) window.clearInterval(retry);
  }, 120);
})(window, document);
