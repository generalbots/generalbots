#!/usr/bin/env node
"use strict";
/* #4734 / #4375 — runtime coverage for the deterministic Chat fixture.
 *
 * Unlike the Rust source-inspection contract (`chat_send_return.rs`), this test
 * executes the shipped browser modules in a VM and drives the same protocol
 * frames the sample fixture emits:
 *   UC1  stock send -> streamed chunks -> settled reply (once)
 *   UC2  localized fixture suggestion chips -> invoke_tool -> TOOL_EXEC,
 *        live attachment payload and seeded attachment history card
 *   UC3  resumed seeded conversations render once, in order, after reopen
 *   #4375 two parallel conversations receive only their own delayed reply and
 *        an unacknowledged send retries with the same message_id (server dedupe)
 *
 * No browser, server, network, Redis or paid model is used.
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const fixture = JSON.parse(read("botui/ui/suite/chat/fixtures/sample-chat.json"));
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function catalogValue(locale, key) {
  const source = read(`botlib/locales/${locale}/ui-chat.ftl`);
  const line = source.split(/\r?\n/).find((entry) => entry.startsWith(key + " = "));
  assert.ok(line, `${locale} catalog defines ${key}`);
  return line.slice((key + " = ").length).trim();
}

function makeDocument() {
  const doc = {
    _elements: [],
    _listeners: {},
    readyState: "complete",
    visibilityState: "visible",
    title: "Chat",
  };
  function allElements() {
    return doc._elements.filter((el) => !el._removed);
  }
  function matches(el, selector) {
    if (!el || !el.className) return false;
    const classes = String(el.className).split(/\s+/).filter(Boolean);
    return selector.split(".").filter(Boolean).every((name) => classes.includes(name));
  }
  function makeElement(tag) {
    const el = {
      tagName: String(tag || "div").toUpperCase(),
      nodeType: 1,
      className: "",
      children: [],
      parentNode: null,
      parentElement: null,
      style: { cssText: "", display: "", height: "" },
      dataset: {},
      _attrs: {},
      _listeners: {},
      _textContent: "",
      _innerHTML: "",
      _removed: false,
      id: "",
      disabled: false,
      value: "",
      files: [],
      isConnected: true,
      scrollHeight: 0,
      scrollTop: 0,
      clientHeight: 0,
      onclick: null,
    };
    Object.defineProperty(el, "textContent", {
      get() { return el._textContent; },
      set(value) {
        el._textContent = value == null ? "" : String(value);
        el._innerHTML = el._textContent;
      },
      enumerable: true,
    });
    Object.defineProperty(el, "innerHTML", {
      get() { return el._innerHTML; },
      set(value) {
        el._innerHTML = value == null ? "" : String(value);
        el.children.forEach((child) => { child._removed = true; child.isConnected = false; });
        el.children = [];
      },
      enumerable: true,
    });
    el.classList = {
      add(...names) {
        const set = new Set(String(el.className || "").split(/\s+/).filter(Boolean));
        names.forEach((name) => set.add(name));
        el.className = Array.from(set).join(" ");
      },
      remove(...names) {
        const remove = new Set(names);
        el.className = String(el.className || "").split(/\s+/).filter((name) => name && !remove.has(name)).join(" ");
      },
      contains(name) {
        return String(el.className || "").split(/\s+/).includes(name);
      },
      toggle(name) {
        if (el.classList.contains(name)) { el.classList.remove(name); return false; }
        el.classList.add(name);
        return true;
      },
    };
    el.setAttribute = (name, value) => {
      el._attrs[name] = String(value);
      if (name === "id") el.id = String(value);
    };
    el.getAttribute = (name) => {
      if (name === "id") return el.id || null;
      return Object.prototype.hasOwnProperty.call(el._attrs, name) ? el._attrs[name] : null;
    };
    el.removeAttribute = (name) => {
      delete el._attrs[name];
      if (name === "id") el.id = "";
    };
    el.hasAttribute = (name) => Object.prototype.hasOwnProperty.call(el._attrs, name) || (name === "id" && !!el.id);
    el.appendChild = (child) => {
      if (!child) return null;
      if (child.parentNode) child.parentNode.removeChild(child);
      child.parentNode = el;
      child.parentElement = el;
      child.isConnected = true;
      child._removed = false;
      el.children.push(child);
      return child;
    };
    el.insertBefore = (child, reference) => {
      if (!child) return null;
      if (child.parentNode) child.parentNode.removeChild(child);
      const index = el.children.indexOf(reference);
      child.parentNode = el;
      child.parentElement = el;
      child.isConnected = true;
      if (index === -1) el.children.push(child);
      else el.children.splice(index, 0, child);
      return child;
    };
    el.removeChild = (child) => {
      const index = el.children.indexOf(child);
      if (index >= 0) el.children.splice(index, 1);
      child.parentNode = null;
      child.parentElement = null;
      return child;
    };
    el.remove = () => {
      if (el.parentNode) el.parentNode.removeChild(el);
      el.isConnected = false;
      el._removed = true;
    };
    el.querySelector = (selector) => {
      if (selector.startsWith(".")) {
        const stack = el.children.slice();
        while (stack.length) {
          const node = stack.shift();
          if (matches(node, selector)) return node;
          stack.push(...node.children);
        }
        return null;
      }
      if (selector.startsWith("#")) {
        const wanted = selector.slice(1);
        const stack = el.children.slice();
        while (stack.length) {
          const node = stack.shift();
          if (node.id === wanted) return node;
          stack.push(...node.children);
        }
      }
      return null;
    };
    el.querySelectorAll = (selector) => {
      const found = [];
      const stack = el.children.slice();
      while (stack.length) {
        const node = stack.shift();
        if (matches(node, selector)) found.push(node);
        stack.push(...node.children);
      }
      return found;
    };
    el.closest = () => null;
    el.addEventListener = (type, fn) => {
      (el._listeners[type] = el._listeners[type] || []).push(fn);
    };
    el.dispatchEvent = (event) => {
      (el._listeners[event && event.type] || []).forEach((fn) => fn(event));
      return true;
    };
    el.focus = () => {};
    el.click = () => {};
    el.scrollTo = () => {};
    el.getBoundingClientRect = () => ({ top: 0, left: 0, width: 0, height: 0 });
    return el;
  }
  doc.createElement = (tag) => {
    const el = makeElement(tag);
    doc._elements.push(el);
    return el;
  };
  doc.getElementById = (id) => allElements().find((el) => el.id === id) || null;
  doc.querySelectorAll = (selector) => {
    if (selector === "#messages .message.bot") {
      const messages = doc.getElementById("messages");
      if (!messages) return [];
      return messages.children.filter((el) => matches(el, ".message.bot"));
    }
    if (selector.startsWith(".")) return allElements().filter((el) => matches(el, selector));
    return [];
  };
  doc.querySelector = (selector) => doc.querySelectorAll(selector)[0] || null;
  doc.addEventListener = (type, fn) => {
    (doc._listeners[type] = doc._listeners[type] || []).push(fn);
  };
  doc.dispatchEvent = () => true;
  doc.body = doc.createElement("body");
  doc.head = doc.createElement("head");
  return doc;
}

function makeBaseWindow(doc, options) {
  const opts = options || {};
  const localStorageData = new Map();
  const events = [];
  let timerId = 0;
  const timers = new Map();
  const win = {
    console,
    document: doc,
    location: opts.location || { protocol: "http:", host: "localhost", search: "", pathname: "/", hash: "" },
    navigator: { language: opts.locale || "en" },
    localStorage: {
      getItem(key) { return localStorageData.has(key) ? localStorageData.get(key) : null; },
      setItem(key, value) { localStorageData.set(String(key), String(value)); },
      removeItem(key) { localStorageData.delete(String(key)); },
    },
    sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
    crypto: { randomUUID: () => "00000000-0000-4000-8000-" + String(++timerId).padStart(12, "0") },
    setTimeout(fn, ms) {
      const id = ++timerId;
      timers.set(id, { fn, ms: ms || 0, active: true });
      return id;
    },
    clearTimeout(id) {
      const timer = timers.get(id);
      if (timer) timer.active = false;
      timers.delete(id);
    },
    setInterval() { return ++timerId; },
    clearInterval() {},
    requestAnimationFrame(fn) { return win.setTimeout(fn, 16); },
    cancelAnimationFrame() {},
    addEventListener(type, fn) { (events[type] = events[type] || []).push(fn); },
    removeEventListener() {},
    dispatchEvent(event) { return true; },
    getComputedStyle() { return { cssText: "" }; },
    history: { replaceState() {}, pushState() {} },
    URLSearchParams,
    CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
  };
  win.window = win;
  win.globalThis = win;
  return { win, timers, events };
}

function loadDefaultChatContext(options) {
  const opts = options || {};
  const doc = makeDocument();
  const base = makeBaseWindow(doc, opts);
  const win = base.win;
  const messages = doc.createElement("section");
  messages.id = "messages";
  doc.body.appendChild(messages);
  const suggestions = doc.createElement("div");
  suggestions.id = "suggestions";
  doc.body.appendChild(suggestions);
  const input = doc.createElement("textarea");
  input.id = "messageInput";
  doc.body.appendChild(input);
  const fileInput = doc.createElement("input");
  fileInput.id = "messageFile";
  doc.body.appendChild(fileInput);
  const fileChip = doc.createElement("div");
  fileChip.id = "fileChip";
  doc.body.appendChild(fileChip);
  const modelPicker = doc.createElement("select");
  modelPicker.id = "modelPicker";
  modelPicker.value = "auto";
  doc.body.appendChild(modelPicker);
  const statusEl = doc.createElement("div");
  statusEl.id = "connectionStatus";
  doc.body.appendChild(statusEl);

  const records = { added: [] };
  const sent = [];
  const ws = {
    readyState: 1,
    sent,
    send(text) { const payload = JSON.parse(text); sent.push(payload); },
    close() { this.readyState = 3; },
  };
  const context = {
    console,
    document: doc,
    window: win,
    globalThis: win,
    localStorage: win.localStorage,
    navigator: win.navigator,
    location: win.location,
    crypto: win.crypto,
    setTimeout: win.setTimeout,
    clearTimeout: win.clearTimeout,
    setInterval: win.setInterval,
    clearInterval: win.clearInterval,
    requestAnimationFrame: win.requestAnimationFrame,
    CustomEvent: win.CustomEvent,
    URLSearchParams,
    Promise,
    Date,
    String,
    Array,
    Object,
    JSON,
    Math,
    WebSocket: { OPEN: 1, CONNECTING: 0, CLOSING: 2, CLOSED: 3 },
    fetch: opts.fetch || (() => Promise.resolve({ ok: false, json: () => Promise.resolve({}) })),
    gbT(key, fallback) { return fallback == null ? key : fallback; },
    notify() {},
    setChatStatus() {},
    updateConnectionStatus() {},
    scrollToBottom() {},
    snapToBottom() {},
    stickToBottom() {},
    updateScrollButton() {},
    showThinkingIndicator() {},
    hideThinkingIndicator() {},
    hideMentionDropdown() {},
    scheduleScrollbarMarkers() {},
    restoreLocalHistory() {},
    hydrateVmAttachments() {},
    enforceNoVmFileLinks() {},
    TTSState: { autoSpeak: false },
    speakText() {},
    stripMarkdownBlocks(text) { return String(text || ""); },
    stripToolCallJson(text) { return String(text || ""); },
    stripClientPlan(text) { return String(text || ""); },
    extractEmbeddedApp() { return null; },
    renderThinkingSection() { return ""; },
    convertNumberedLists(text) { return text; },
    renderInlineMarkdown(text) { return text; },
    normalizeHardBreaks(text) { return text; },
    renderMentionInMessage(text) { return text; },
    renderDeepLinks(text) { return text; },
    renderVmFileLinks(text) { return text; },
    escapeHtml(value) {
      return String(value == null ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    },
    marked: null,
    GBSanitize: { html(text) { return text; } },
    window: win,
  };
  context.window.GBSession = null;
  context.window.GBTabs = { state: { activeTabId: "tab-default", tabs: [] } };
  context.GBTabs = context.window.GBTabs;
  context.GBSession = null;
  context.addMessage = function addMessage(sender, content, msgId, reasoning, timestamp, meta) {
    const el = doc.createElement("div");
    el.className = "message " + sender;
    if (msgId) el.id = msgId;
    el.dataset.role = sender;
    el.dataset.originalContent = content;
    const body = doc.createElement("div");
    body.className = "message-content " + (sender === "user" ? "user-message" : "bot-message");
    body.textContent = content == null ? "" : String(content);
    el.appendChild(body);
    const host = doc.getElementById("messages") || doc.body;
    host.appendChild(el);
    records.added.push({ sender, content: String(content == null ? "" : content), msgId: msgId || null, reasoning: generatingReasoning(reasoning), meta: meta || null, el });
    return el;
  };
  function generatingReasoning(value) { return value == null ? "" : String(value); }
  context.window.gbLogError = () => {};

  vm.createContext(context);
  for (const file of [
    "botui/ui/suite/chat/chat-state.js",
    "botui/ui/suite/chat/chat-suggestions.js",
    "botui/ui/suite/chat/messages/70_stream.js",
    "botui/ui/suite/chat/chat-send_a.js",
    "botui/ui/suite/chat/chat-session.js",
  ]) {
    vm.runInContext(read(file), context, { filename: file });
  }
  context.ChatState.currentBotId = "sample-bot-id";
  context.ChatState.currentBotName = "sample";
  context.ChatState.currentUserId = "user-sample";
  context.ChatState.currentSessionId = "session-status";
  context.ChatState.clientId = "client-test";
  context.ChatState.botAccess = "allowed";
  context.ChatState.isStreaming = false;
  context.ChatState.renderInterval = 60000;
  context.ChatState.lastCompletedTurn = null;
  context.ChatState.ws = ws;
  context.window.ChatState = context.ChatState;
  context.window.MessageType = context.MessageType;
  context.window.gbLocalizeChatError = context.gbLocalizeChatError;
  context.window.processMessage = context.processMessage;
  context.window.renderSuggestions = context.renderSuggestions;
  context.window.sendMessage = context.sendMessage;
  context.records = records;
  context.messages = messages;
  context.suggestions = suggestions;
  context.messageInput = input;
  context.fileInput = fileInput;
  context.modelPicker = modelPicker;
  context.sent = sent;
  context.ws = ws;
  context.FakeFileReader = class FakeFileReader {
    readAsDataURL(file) {
      const bytes = Buffer.from(fixture.attachment.content, "utf8");
      this.result = "data:text/plain;base64," + bytes.toString("base64");
      if (typeof this.onload === "function") this.onload();
      return file;
    }
  };
  return context;
}

function fixtureHistory(sessionId) {
  const locale = "en";
  const conversations = fixture.conversations;
  const status = conversations[0];
  const attachment = conversations[1];
  const isAttachment = sessionId === "session-attachment";
  const conversation = isAttachment ? attachment : status;
  const userMessage = {
    role: "user",
    content: conversation.user[locale],
    message_id: isAttachment ? "msg-attachment-user" : "msg-status-user",
  };
  if (isAttachment) {
    userMessage.attachments = [{
      name: fixture.attachment.name,
      type: fixture.attachment.mime,
      size: Buffer.byteLength(fixture.attachment.content, "utf8"),
      drive_path: "inbox/" + fixture.attachment.name,
    }];
  }
  return {
    session_id: sessionId,
    messages: [
      userMessage,
      {
        role: "assistant",
        content: conversation.assistant[locale],
        message_id: isAttachment ? "msg-attachment-bot" : "msg-status-bot",
      },
    ],
    has_more: false,
    offset: 0,
    limit: 500,
    activities: [],
  };
}

function runtimeHelper(context) {
  return {
    async flush() { await new Promise((resolve) => setImmediate(resolve)); },
    botMessages() {
      return context.records.added.filter((entry) => entry.sender === "bot" &&
        !(entry.msgId && String(entry.msgId).indexOf("streaming-") === 0));
    },
    userMessages() { return context.records.added.filter((entry) => entry.sender === "user"); },
  };
}

async function testUc1AndUc2AndUc3() {
  const historyBySession = {
    "session-status": fixtureHistory("session-status"),
    "session-attachment": fixtureHistory("session-attachment"),
  };
  const fetchStub = (url) => {
    const match = /\/api\/chat\/history\/sessions\/([^/]+)\/messages/.exec(String(url));
    if (match) {
      const sessionId = decodeURIComponent(match[1]);
      return Promise.resolve({ ok: true, json: () => Promise.resolve(historyBySession[sessionId] || { messages: [] }) });
    }
    return Promise.resolve({ ok: false, json: () => Promise.resolve({}) });
  };
  const ctx = loadDefaultChatContext({ fetch: fetchStub });
  const helpers = runtimeHelper(ctx);
  const status = fixture.conversations[0];
  const attachmentConversation = fixture.conversations[1];
  const fixtureReplyPrefix = fixture.reply.prefix;
  const fixtureReplySuffix = fixture.reply.suffix;

  // UC1 — one send, one outbound frame, streamed chunks settle into one reply.
  const uniqueTurn = "uc1 unique runtime 4734";
  ctx.messageInput.value = uniqueTurn;
  ctx.sendMessage();
  assert.equal(ctx.sent.length, 1, "UC1 sends one outbound frame");
  const outbound = ctx.sent[0];
  assert.equal(outbound.message_type, 1, "UC1 uses message_type 1 (USER)");
  assert.equal(outbound.content, uniqueTurn, "UC1 carries the typed text");
  assert.equal(outbound.session_id, "session-status", "UC1 keeps the conversation id");
  assert.ok(outbound.message_id && outbound.message_id.length > 8, "UC1 carries a message id");
  assert.equal(helpers.userMessages().length, 1, "UC1 paints exactly one user bubble");
  assert.equal(helpers.userMessages()[0].content, uniqueTurn);
  assert.equal(ctx.messageInput.value, "", "UC1 clears the composer after sending");

  const deterministicReply = fixtureReplyPrefix + uniqueTurn + fixtureReplySuffix;
  const chunks = deterministicReply.split(/(?<=\s)/).filter(Boolean);
  for (const chunk of chunks) {
    ctx.processMessage({ message_type: 2, is_complete: false, content: chunk });
  }
  ctx.processMessage({ message_type: 2, is_complete: true, content: deterministicReply });
  assert.equal(helpers.botMessages().length, 1, "UC1 stream settles into one bot bubble");
  assert.equal(helpers.botMessages()[0].content, deterministicReply, "UC1 reply is the streamed deterministic fixture text");
  assert.ok(helpers.botMessages()[0].content.includes(uniqueTurn));
  assert.ok(helpers.botMessages()[0].content.includes("no external model was called"));
  assert.equal(ctx.ChatState.isStreaming, false, "UC1 stream finishes");

  // Duplicate completion from a replay/reconnect cannot append the same turn again.
  ctx.processMessage({ message_type: 2, is_complete: true, content: deterministicReply });
  assert.equal(helpers.botMessages().length, 1, "UC1 duplicate completion is ignored");

  // UC2 — localized fixture suggestion chips (plain + invoke_tool) and tool path.
  for (const locale of LOCALES) {
    assert.ok(catalogValue(locale, "chat-fixture-suggestion-notes"));
    assert.ok(catalogValue(locale, "chat-fixture-suggestion-tool"));
    assert.ok(catalogValue(locale, "chat-fixture-tool-description"));
  }
  const ptNotes = catalogValue("pt-BR", "chat-fixture-suggestion-notes");
  const ptTool = catalogValue("pt-BR", "chat-fixture-suggestion-tool");
  const toolAction = JSON.stringify({
    type: "invoke_tool",
    tool: fixture.tool.name,
    description: catalogValue("pt-BR", "chat-fixture-tool-description"),
    icon: "",
    params: [],
  });
  ctx.processMessage({
    message_type: 2,
    is_complete: true,
    content: "",
    suggestions: [
      { text: ptNotes, icon: "\u{1f4dd}" },
      { text: ptTool, action: toolAction, icon: "\u{1f527}" },
    ],
    switchers: [],
  });
  assert.equal(ctx.suggestions.children.length, 2, "UC2 renders both fixture chips");
  assert.equal(ctx.suggestions.children[0].textContent, ptNotes, "UC2 first chip is localized");
  assert.equal(ctx.suggestions.children[1].textContent, ptTool, "UC2 tool chip is localized");
  ctx.sent.length = 0;
  ctx.suggestions.children[1].onclick();
  assert.equal(ctx.sent.length, 1, "UC2 tool chip sends one TOOL_EXEC frame");
  assert.equal(ctx.sent[0].message_type, 6, "UC2 tool chip uses message_type 6 (TOOL_EXEC)");
  assert.equal(ctx.sent[0].content, fixture.tool.name, "UC2 tool chip names the fixture tool");
  assert.equal(ctx.sent[0].session_id, "session-status");
  ctx.processMessage({ message_type: 2, is_complete: true, content: fixture.tool.result });
  const toolReply = helpers.botMessages()[helpers.botMessages().length - 1];
  assert.equal(toolReply.content, fixture.tool.result, "UC2 tool result renders");
  assert.ok(toolReply.meta && toolReply.meta.toolExec && toolReply.meta.toolExec.tool_name === fixture.tool.name,
    "UC2 tool result keeps its tool card metadata");

  // UC2 — live attachment send carries base64 metadata and renders the chip.
  const beforeAttachmentUsers = helpers.userMessages().length;
  const beforeAttachmentSent = ctx.sent.length;
  ctx.fileInput.files = [{ name: fixture.attachment.name, size: Buffer.byteLength(fixture.attachment.content, "utf8") }];
  ctx.FakeFileReader && (ctx.window.FileReader = ctx.FileReader = ctx.FakeFileReader);
  await ctx.sendMessage(attachmentConversation.user.en);
  await helpers.flush();
  const attachmentPayload = ctx.sent[beforeAttachmentSent];
  assert.ok(attachmentPayload, "UC2 attachment send reaches the socket");
  assert.equal(attachmentPayload.files[0].name, fixture.attachment.name, "UC2 attachment carries its file name");
  assert.equal(attachmentPayload.file.content_base64, Buffer.from(fixture.attachment.content, "utf8").toString("base64"),
    "UC2 attachment carries base64 bytes");
  const attachmentBubble = helpers.userMessages()[beforeAttachmentUsers];
  assert.ok(attachmentBubble.content.endsWith("\u{1f4ce} " + fixture.attachment.name),
    "UC2 live user bubble shows the attachment chip");
  const attachmentReply = fixture.reply.prefix + "received attachment " + fixture.attachment.name + fixture.reply.suffix;
  ctx.processMessage({ message_type: 2, is_complete: true, content: attachmentReply });
  assert.equal(helpers.botMessages()[helpers.botMessages().length - 1].content, attachmentReply,
    "UC2 attachment reply renders once");

  // UC3 — reopened seeded conversations render once, in order; attachment card
  // is rebuilt from the history endpoint's `attachments` field.
  ctx.messages.innerHTML = "";
  ctx.ChatState.suppressPersist = false;
  const reopenStart = ctx.records.added.length;
  await ctx.loadSessionHistory("session-status", true);
  let reopened = ctx.records.added.slice(reopenStart);
  assert.deepEqual(reopened.map((entry) => entry.sender), ["user", "bot"], "UC3 order user then assistant");
  assert.equal(reopened[0].content, status.user.en);
  assert.equal(reopened[1].content, status.assistant.en);
  assert.equal(ctx.messages.children.length, 2, "UC3 transcript has two messages");
  assert.equal(ctx.ChatState.suppressPersist, false, "UC3 composer state resumes after replay");
  assert.equal(ctx.messageInput.disabled, false, "UC3 composer is ready for the next message");

  const reopenAgainStart = ctx.records.added.length;
  await ctx.loadSessionHistory("session-status", true);
  const again = ctx.records.added.slice(reopenAgainStart);
  assert.equal(again.length, 2, "UC3 reopening replaces, never duplicates, the transcript");
  assert.equal(ctx.messages.children.length, 2, "UC3 DOM still has exactly one turn pair");

  const attachmentReopenStart = ctx.records.added.length;
  await ctx.loadSessionHistory("session-attachment", true);
  const attachmentReopened = ctx.records.added.slice(attachmentReopenStart);
  assert.equal(attachmentReopened.length, 2, "UC3 seeded attachment conversation renders one turn pair");
  assert.equal(attachmentReopened[0].sender, "user");
  assert.ok(attachmentReopened[0].content.endsWith("\u{1f4ce} " + fixture.attachment.name),
    "UC3 seeded attachment reference is shown after reload");
  assert.equal(attachmentReopened[1].content, attachmentConversation.assistant.en);
}

async function testTwoConversationsDelayedReplyAndRetry() {
  const doc = makeDocument();
  const base = makeBaseWindow(doc);
  const win = base.win;
  const timers = base.timers;
  const events = [];
  const sockets = [];
  const acceptedTurns = new Map();
  let acceptedCount = 0;
  let freed = 0;

  class FakeWebSocket {
    constructor(url) {
      this.url = url;
      this.readyState = FakeWebSocket.CONNECTING;
      this.sent = [];
      this.onmessage = null;
      this.onclose = null;
      this.closed = false;
      sockets.push(this);
    }
    send(text) {
      assert.equal(this.readyState, FakeWebSocket.OPEN, "send requires an open socket");
      this.sent.push(JSON.parse(text));
    }
    close() {
      this.closed = true;
      this.readyState = FakeWebSocket.CLOSED;
      if (typeof this.onclose === "function") this.onclose();
    }
  }
  FakeWebSocket.CONNECTING = 0;
  FakeWebSocket.OPEN = 1;
  FakeWebSocket.CLOSING = 2;
  FakeWebSocket.CLOSED = 3;

  function pane() {
    return { _messages: [], querySelector() { return null; } };
  }
  const tabA = { id: "tab-A", title: "Chat A", sessionId: "session-A", pane: pane(), ws: null, scrollback: [], pending: [], unread: 0, switchers: new Set() };
  const tabB = { id: "tab-B", title: "Chat B", sessionId: "session-B", pane: pane(), ws: null, scrollback: [], pending: [], unread: 0, switchers: new Set() };
  const GBTabs = {
    state: {
      activeTabId: "tab-A",
      tabs: [
        { id: "tab-A", title: "Chat A", sessionId: "session-A" },
        { id: "tab-B", title: "Chat B", sessionId: "session-B" },
      ],
    },
    unread: {},
    currentScope() { return "scope-sample"; },
    focusTab() {},
    renderStrip() {},
    schedulePersist() {},
    token() { return ""; },
  };
  const turnState = {
    starts: [],
    fails: [],
    start(text, opts) { this.starts.push({ text, opts }); },
    active() { return null; },
    fail(message, opts) { this.fails.push({ message, opts }); },
    complete() {},
    visible() {},
    forceHide() {},
  };
  const MC = {
    tabs: { "tab-A": tabA, "tab-B": tabB },
    activeId: "tab-A",
    seq: 2,
    q(id) { return doc.getElementById(id); },
    wrapper() { return null; },
    token() { return ""; },
    schedulePersist() {},
    appendToContainer(p, sender, content) {
      p._messages = p._messages || [];
      p._messages.push({ sender, content });
    },
    syncTabTitles() {},
  };
  const ChatState = {
    currentBotId: "sample-bot-id",
    currentBotName: "sample",
    currentUserId: "user-sample",
    currentSessionId: "session-A",
    clientId: "client-test",
    botAccess: "allowed",
    offlineQueue: [],
    pendingTabId: null,
    pendingResponseAt: null,
  };
  let fetchSession = null;
  function fetchStub(url) {
    const match = /session_id=([^&]+)/.exec(String(url));
    fetchSession = match ? decodeURIComponent(match[1]) : null;
    return Promise.resolve({
      ok: true,
      json: () => Promise.resolve({
        session_id: fetchSession,
        user_id: "user-sample",
        bot_id: "sample",
        is_authenticated: true,
      }),
    });
  }
  const context = {
    console,
    document: doc,
    window: win,
    globalThis: win,
    localStorage: win.localStorage,
    location: win.location,
    setTimeout: win.setTimeout,
    clearTimeout: win.clearTimeout,
    setInterval: win.setInterval,
    clearInterval: win.clearInterval,
    Promise,
    Date,
    String,
    Array,
    Object,
    JSON,
    Math,
    fetch: fetchStub,
    WebSocket: FakeWebSocket,
    GBTabs,
    ChatState,
    GBTurn: turnState,
    crypto: win.crypto,
    CustomEvent: win.CustomEvent,
    gbT(key, fallback) { return fallback == null ? key : fallback; },
    notify(message, type, options) { events.push({ kind: "notify", message, type, options }); },
    showThinkingIndicator() {},
    armChatPending(text, tabId) {
      ChatState.pendingTabId = tabId || "tab-default";
      ChatState.pendingResponseAt = Date.now();
      ChatState.pendingText = text || "";
    },
    clearChatPending(tabId) {
      if (tabId && ChatState.pendingTabId && tabId !== ChatState.pendingTabId) return;
      ChatState.pendingResponseAt = null;
    },
    gbClientCapabilities() { return { surfaces: ["text"] }; },
    FileReader: undefined,
  };
  context.window.GBTabs = GBTabs;
  context.window.ChatState = ChatState;
  context.window.GBTurn = turnState;
  context.window.GBMultiChat = MC;
  context.window.GBSession = { credentialVersion() { return 1; } };
  context.window.__GB_SESSION__ = { user_id: "user-sample" };
  context.window.GBMultiChat.token = () => "";
  vm.createContext(context);
  const load = (file) => vm.runInContext(read(file), context, { filename: file });
  load("botui/ui/suite/chat/modules/multichat/04_socket.js");
  load("botui/ui/suite/chat/modules/multichat/05_send.js");

  async function flush() { await new Promise((resolve) => setImmediate(resolve)); }
  async function connectTab(tab) {
    MC.connectTab(tab);
    await flush();
    const socket = tab.ws;
    assert.ok(socket, `tab ${tab.id} dialed a socket`);
    const index = sockets.lastIndexOf(socket);
    socket.readyState = FakeWebSocket.OPEN;
    socket.onmessage({
      data: JSON.stringify({
        type: "connected",
        session_id: tab.sessionId,
        user_id: "user-sample",
        account_id: "user-sample",
        bot_id: "sample",
      }),
    });
    return socket;
  }
  function recv(tab, socket, frame) {
    assert.equal(tab.ws, socket, "frame arrives on the tab socket");
    socket.readyState = FakeWebSocket.OPEN;
    socket.onmessage({ data: JSON.stringify(frame) });
  }
  function runTimer(id) {
    const timer = timers.get(id);
    assert.ok(timer && timer.active, `timer ${id} is live`);
    timers.delete(id);
    timer.fn();
  }
  function findTabTimer(tab, index) {
    const active = [];
    for (const [id, timer] of timers.entries()) {
      if (!timer.active) continue;
      if (timer.ms === 8000 || timer.ms === 7000) active.push(id);
    }
    return active[index] || active[active.length - 1];
  }
  // Fake server accepts each message_id once; loses the first receipt and
  // returns the stored receipt for a replay with the same id.
  const server = {
    receive(payload) {
      if (acceptedTurns.has(payload.message_id)) {
        return { duplicate: true, frame: { type: "message_received", session_id: payload.session_id, message_id: payload.message_id } };
      }
      acceptedTurns.set(payload.message_id, payload);
      acceptedCount += 1;
      return { duplicate: false, frame: { type: "message_received", session_id: payload.session_id, message_id: payload.message_id } };
    },
  };

  const socketA = await connectTab(tabA);
  const socketB = await connectTab(tabB);
  assert.equal(acceptedCount, 0);

  // Criterion 1/2 — send in A, switch to B while pending, reply belongs to A.
  MC.sendInTab("tab-A", "first conversation unique 4375");
  assert.equal(socketA.sent.length, 1, "A sends exactly one outbound frame");
  const firstPayload = socketA.sent[0];
  assert.equal(firstPayload.session_id, "session-A");
  assert.equal(firstPayload.message_type, 1);
  assert.ok(firstPayload.message_id);
  assert.equal(tabA.pane._messages.length, 1, "A has one user bubble");
  const firstReceipt = server.receive(firstPayload);
  assert.equal(firstReceipt.duplicate, false);
  // Ack is deliberately lost while the user switches conversations.

  MC.activeId = "tab-B";
  GBTabs.state.activeTabId = "tab-B";
  ChatState.currentSessionId = "session-B";
  recv(tabA, socketA, {
    session_id: "session-A",
    user_id: "user-sample",
    bot_id: "sample",
    message_type: 2,
    is_complete: true,
    content: fixture.reply.prefix + "delayed reply for A" + fixture.reply.suffix,
  });
  assert.deepEqual(tabA.pane._messages.map((entry) => entry.sender), ["user", "bot"],
    "delayed reply rendered in the first conversation");
  assert.ok(tabA.pane._messages[1].content.includes("delayed reply for A"));
  assert.equal(tabA.scrollback.length, 2, "first conversation scrollback has the turn pair");
  assert.equal(tabB.pane._messages.length, 0, "second conversation transcript stays untouched");
  assert.equal(tabB.scrollback.length, 0, "second conversation scrollback stays untouched");
  assert.equal(ChatState.currentSessionId, "session-B", "active conversation stays on the second tab");
  assert.equal(GBTabs.state.activeTabId, "tab-B", "tab strip focus stays on the second tab");

  // Criterion 4 — no receipt before acceptance: auto retry reuses the same
  // message_id; the server dedupes it, so only one accepted turn exists.
  MC.sendInTab("tab-A", "retry same message id 4375");
  const retryPayload = socketA.sent[socketA.sent.length - 1];
  assert.ok(retryPayload && retryPayload.message_id, "retry test send has a message id");
  const acceptedFirst = server.receive(retryPayload);
  assert.equal(acceptedFirst.duplicate, false);
  const ackTimer1 = tabA.ackTimer;
  assert.ok(ackTimer1, "tab ack timer armed after send");
  assert.equal(acceptedCount, 2, "first receipt accepted for the retry turn");

  runTimer(ackTimer1);
  assert.equal(socketA.closed, true, "stale socket is closed for reconnect");
  assert.equal(tabA.pending.length, 1, "unacknowledged payload queued once");
  await flush();
  const socketA2 = await connectTab(tabA);
  assert.notEqual(socketA2, socketA, "reconnect creates a new socket");
  assert.equal(socketA2.sent.length, 1, "queued payload replayed after reconnect");
  const replayPayload = socketA2.sent[0];
  assert.equal(replayPayload.message_id, retryPayload.message_id, "retry keeps the original message_id");
  assert.equal(replayPayload.session_id, "session-A", "retry keeps the original conversation");
  const replayReceipt = server.receive(replayPayload);
  assert.equal(replayReceipt.duplicate, true, "server sees the retry as the same message id");
  assert.equal(acceptedCount, 2, "retry adds no duplicate accepted turn");
  recv(tabA, socketA2, replayReceipt.frame);
  assert.equal(tabA.pendingAck, null, "matching receipt clears the tab ack timer");
  assert.equal(tabA.pending.length, 0, "accepted retry leaves no queued payload");
  const retryUserBubbles = tabA.pane._messages.filter((entry) => entry.sender === "user" &&
    entry.content === "retry same message id 4375");
  assert.equal(retryUserBubbles.length, 1, "retry paints only one user bubble");

  // Failure after bounded retries is visible and recoverable with the same id.
  MC.sendInTab("tab-A", "visible failure recovery 4375");
  const failedSocket = tabA.ws;
  const failedPayload = failedSocket.sent[failedSocket.sent.length - 1];
  const failedOriginal = tabA.pendingAck.payload;
  assert.equal(server.receive(failedPayload).duplicate, false);
  const failedCountBefore = acceptedCount;
  runTimer(tabA.ackTimer); // attempt 1 -> reconnect
  await flush();
  const failedSocket2 = await connectTab(tabA);
  assert.equal(failedSocket2.sent[0].message_id, failedPayload.message_id);
  runTimer(tabA.ackTimer); // attempt 2 -> reconnect
  await flush();
  const failedSocket3 = tabA.ws;
  assert.equal(failedSocket3.sent.length, 0, "third attempt waits for its connection");
  runTimer(tabA.ackTimer); // attempt 3 -> give up visibly
  assert.equal(tabA.pendingAck, null, "retry budget ends without a silent pending ack");
  assert.equal(turnState.fails.length, 1, "failed turn surfaces the existing retry control");
  assert.ok(turnState.fails[0].message.length > 0);
  assert.equal(acceptedCount, failedCountBefore, "failed turn accepted once before ack loss");
  // Existing retry control resubmits the same payload/message_id.
  MC.resendInTab("tab-A", failedOriginal);
  assert.equal(failedOriginal.message_id, failedPayload.message_id,
    "resendInTab preserves the failed payload message_id");
  await flush();
  const recoverySocket = await connectTab(tabA);
  assert.ok(recoverySocket.sent.some((payload) => payload.message_id === failedPayload.message_id),
    "recovery sends the original message_id");
  assert.equal(server.receive(failedPayload).duplicate, true, "recovered turn is deduped by message_id");
  assert.equal(acceptedCount, failedCountBefore, "recovery adds no second accepted turn");
}

async function testFixtureContract() {
  assert.equal(fixture.tool.name, "sample_fixture_tool");
  assert.equal(fixture.attachment.name, "sample-chat-notes.txt");
  assert.equal(fixture.attachment.mime, "text/plain");
  assert.ok(fixture.conversations.length >= 2, "fixture defines two conversations for #4375");
  for (const conversation of fixture.conversations) {
    for (const locale of LOCALES) {
      for (const field of ["title", "user", "assistant"]) {
        assert.ok(conversation[field][locale] && conversation[field][locale].trim(),
          `${conversation.key}.${field}.${locale} exists`);
      }
    }
  }
  const seed = read("botserver/crates/botsampledata/src/db/seed_chat.rs");
  const provider = read("botserver/src/llm/sample_chat_fixture.rs");
  assert.ok(seed.includes("botui/ui/suite/chat/fixtures/sample-chat.json"), "seed reads the shared fixture JSON");
  assert.ok(provider.includes("botui/ui/suite/chat/fixtures/sample-chat.json"), "provider reads the shared fixture JSON");
  assert.ok(seed.includes("ON CONFLICT (id) DO NOTHING"), "seeded conversations/messages are conflict-guarded");
  assert.ok(seed.includes("inbox/.owners") === false || seed.includes("drive_path"), "seed carries attachment metadata");
  const drive = read("botserver/crates/botsampledata/src/drive.rs");
  assert.ok(drive.includes("sample_chat_attachment_owner_marker"), "seed writes the attachment owner marker");
  assert.ok(drive.includes("inbox/.owners/"), "seed targets the server-authenticated owner marker path");
  const scope = read("security/assurance/suite-data-scope.toml");
  assert.ok(scope.includes("[fixture.evidence.chat]"), "data-scope manifest records the chat fixture evidence");
  const authored = (scope.match(/^authored = \[([^\]]*)\]/m) || [,""])[1];
  assert.ok(authored.includes('"chat"'), "chat fixture state is authored");
  const contract = read("issues/app-contracts/apps.toml");
  assert.ok(contract.includes('qa_fixture = "authored"'), "app contract marks chat fixture authored");
  assert.ok(contract.includes("qa_fixture_issue = 4734"), "app contract points to the chat fixture issue");
}

(async () => {
  await testFixtureContract();
  await testUc1AndUc2AndUc3();
  await testTwoConversationsDelayedReplyAndRetry();
  console.log("issue 4734/4375 Chat fixture runtime: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
