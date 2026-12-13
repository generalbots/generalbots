#!/usr/bin/env node
"use strict";

/*
 * #3490 — offline contract for "Ask about this" without losing the draft.
 *
 * Chat's message menu hands one message to the quote chip, the chip only seeds
 * an empty composer, and every other app hands a reviewed context + question to
 * the same shared draft. Nothing in the flow may send or write a draft to
 * storage.
 *
 * Run: node botui/ui/suite/tests/issue_3490_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

const entityChat = read("botui/ui/suite/js/entity-chat.js");
const askAbout = read("botui/ui/suite/chat/chat-ask-about.js");
const drafts = read("botui/ui/suite/chat/chat-ask-drafts.js");
const helpers = read("botui/ui/suite/chat/messages/50_message_a_helpers.js");
const chatHtml = read("botui/ui/suite/partials/chat.html");

// 1. The shared handoff exists and is a draft, never a transport call.
assert(entityChat.includes("function handoff("), "entity-chat exports a handoff");
assert(/GBEntityChat\s*=\s*\{[^}]*\bhandoff\b/.test(entityChat), "handoff is on GBEntityChat");
assert(entityChat.includes('"gb:entity-chat-handoff"'), "handoff uses the in-memory event");
assert(!/sendMessage\s*\(/.test(entityChat), "handoff never calls sendMessage");
assert(!/\.send\s*\(/.test(entityChat), "handoff never calls a transport send");
assert(!/requestSubmit\s*\(/.test(entityChat), "handoff never submits the composer");
assert(!/fetch\s*\(/.test(entityChat), "handoff never sends a request");
assert(!/localStorage|sessionStorage/.test(entityChat), "handoff never stores the payload");

// 2. Chat composes the quote locally and keeps the entered draft.
assert(askAbout.includes("helper.handoff("), "Chat uses the shared handoff");
assert(askAbout.includes("noNavigate: true"), "Chat consumes its own message context");
assert(askAbout.includes("checkAccess"), "a stale message is checked before quoting");
assert(!/sendMessage\s*\(/.test(askAbout), "Chat quoting never sends");
assert(!/\.send\s*\(/.test(askAbout), "Chat quoting never uses a transport send");
assert(askAbout.includes("nothing is sent automatically"), "the no-autosend rule is documented");
assert(drafts.includes("DRAFT_PREFIX") && drafts.includes("ANCHOR_PREFIX"),
  "draft and scroll anchor are kept per conversation");
assert(chatHtml.includes("/suite/chat/chat-ask-drafts.js") &&
  chatHtml.includes("/suite/chat/chat-ask-about.js") &&
  chatHtml.includes("/suite/js/entity-chat.js"), "Chat loads the three #3490 modules");
assert(helpers.includes("GBChatAskAbout.askAbout") && helpers.includes("GBChatAskAbout.replyTo"),
  "the message menu exposes ask and reply");

// 3. Every locale carries the quote strings.
for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/ui-chat.ftl");
  for (const key of ["chat-ask-about", "chat-ask-about-context", "chat-ask-about-jump",
    "chat-ask-about-remove", "chat-ask-about-added", "chat-ask-about-question"]) {
    assert(catalog.includes(key + " ="), locale + " carries " + key);
  }
}

// ---- runtime contract -----------------------------------------------------

function node(extra) {
  return Object.assign({
    value: "", textContent: "", innerHTML: "", hidden: false, className: "", id: "",
    dataset: {}, children: [], type: "", style: {}, selectionStart: 0, selectionEnd: 0,
    classList: { add() {}, remove() {} },
    setAttribute() {}, removeAttribute() {}, getAttribute() { return null; },
    addEventListener() {}, focus() {}, scrollIntoView() {}, remove() {},
    appendChild(child) { this.children.push(child); return child; },
    querySelector() { return null; }, querySelectorAll() { return []; },
    closest() { return null; }, dispatchEvent(event) { this.dispatched = event; }
  }, extra || {});
}

const input = node({ id: "messageInput", value: "my draft" });
const document = {
  readyState: "complete",
  activeElement: input,
  getElementById(id) { return id === "messageInput" ? input : null; },
  querySelector() { return null; },
  createElement() { return node(); },
  addEventListener() {},
  dispatchEvent() {}
};
const listeners = {};
const window = {
  gbT: (key, fallback, params) => String(fallback || key).replace(/\{([^}]+)\}/g,
    (token, name) => (params && params[name] != null ? String(params[name]) : token)),
  CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
  Event: function Event(type) { this.type = type; },
  addEventListener(type, handler) { (listeners[type] = listeners[type] || []).push(handler); },
  dispatchEvent(event) { (listeners[event.type] || []).forEach((fn) => fn(event)); return true; },
  setTimeout() { return 0; },
  sendCalls: 0,
  sendMessage() { window.sendCalls += 1; }
};
window.window = window;
window.document = document;

vm.runInContext(entityChat, vm.createContext(window), { filename: "entity-chat.js" });
const chat = window.GBEntityChat;
assert(chat && typeof chat.handoff === "function", "handoff is callable at runtime");

const local = chat.handoff("chat-message:abc", "  quoted\ntext ", "What?", {
  noNavigate: true, checkAccess: () => true
});
assert.strictEqual(local.ok, true);
assert.strictEqual(local.payload.context, "quoted text");
assert.strictEqual(local.payload.question, "What?");
assert.strictEqual(input.value, "my draft", "the in-Chat handoff leaves the draft alone");

const denied = chat.handoff("tasks", "Task 1", "Why?", {
  noNavigate: true, checkAccess: () => ({ allowed: false, message: "gone" })
});
assert.strictEqual(denied.ok, false);
assert.strictEqual(denied.reason, "gone", "a stale context is reported, not applied");

const handed = chat.handoff("tasks", "Task 1, step 2", "What is blocking?",
  { checkAccess: () => true });
assert.strictEqual(handed.ok, true);
assert.strictEqual(input.value,
  "Context: Task 1, step 2\nWhat is blocking?\nmy draft",
  "the context is added above the existing draft");
assert.strictEqual(input.dispatched.type, "input", "the composer is updated through input");
assert.strictEqual(window.sendCalls, 0, "the handoff never sends");

let delivered = null;
window.GBChatAskAbout = {};
window.addEventListener("gb:entity-chat-handoff", (event) => { delivered = event.detail; });
input.value = "another draft";
assert.strictEqual(chat.handoff("automations", "Run 12, step 3", "Explain?").ok, true);
assert(delivered && delivered.context === "Run 12, step 3", "the payload reaches Chat");
assert.strictEqual(input.value, "another draft", "the chip owns the draft on the event path");
assert.strictEqual(window.sendCalls, 0, "the event path never sends");

console.log("issue_3490_offline: all checks passed");
