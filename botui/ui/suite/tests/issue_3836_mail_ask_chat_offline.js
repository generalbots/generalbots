#!/usr/bin/env node
"use strict";

/*
 * #3836 — Mail "Ask Chat" showed a review instruction after Chat rejected the
 * conversation. This Node/VM regression loads the shipped Mail reader and the
 * shared handoff in a tiny sandbox and proves: the handoff uses a valid mail
 * type/id; a rejected or thrown handoff surfaces the real reason and keeps the
 * editable question/draft; a ready handoff stages a scoped context in Chat and
 * sends nothing; a thread change during the access check is not handed off;
 * missing Chat and an empty question are reported; every locale has the new
 * strings.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3836_mail_ask_chat_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const ENTITY_CHAT = "botui/ui/suite/js/entity-chat.js";
const MAIL_READER = "botui/ui/suite/mail/modules/11_mail_reader.js";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const entityChatSource = read(ENTITY_CHAT);
const mailSource = read(MAIL_READER);

// ---- static guards --------------------------------------------------------

assert(mailSource.includes("shared.handoff("),
  "the mail handoff calls the shared helper");
assert(!/GBEntityChat\.open\s*\(/.test(mailSource),
  "the old open() path with a nested entity is gone");
assert(mailSource.includes('"mail:" + ref.id'),
  "the handoff source carries a valid mail type/id");
assert(!/sendMessage\s*\(/.test(mailSource), "the handoff never sends a message");
assert(!/requestSubmit\s*\(/.test(mailSource), "the handoff never submits the composer");
assert(!/localStorage|sessionStorage/.test(mailSource), "the handoff stores no draft or id");

for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/email.ftl");
  for (const key of ["mail-chat-opening", "mail-chat-question-required"]) {
    assert(catalog.includes(key + " ="), locale + " carries " + key);
  }
}

// ---- tiny DOM -------------------------------------------------------------
const ENTITIES = { "&lt;": "<", "&gt;": ">", "&amp;": "&", "&quot;": "\"",
  "&#39;": "'", "&nbsp;": " ", "&times;": "\u00d7" };
const VOID = new Set(["br", "img", "input", "hr", "meta", "link"]);

function decode(value) {
  return String(value).replace(/&(?:lt|gt|amp|quot|#39|nbsp|times);/g, (token) => ENTITIES[token]);
}

function escapeHtml(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function matches(node, selector) {
  if (!node || !selector) return false;
  if (selector.charAt(0) === "[") {
    return Object.prototype.hasOwnProperty.call(node.attrs, selector.slice(1, -1));
  }
  if (selector.charAt(0) === "#") return node.id === selector.slice(1);
  if (selector.charAt(0) === ".") {
    const classes = String(node.className || "").split(/\s+/).filter(Boolean);
    return selector.slice(1).split(".").every((name) => classes.indexOf(name) !== -1);
  }
  return String(node.tagName || "").toLowerCase() === selector.toLowerCase();
}

function descendants(root) {
  const out = [];
  (function walk(node) {
    for (const child of node.children || []) {
      out.push(child);
      walk(child);
    }
  })(root);
  return out;
}

class Element {
  constructor(tag, doc) {
    this.tagName = String(tag || "div").toUpperCase();
    this.ownerDocument = doc;
    this.id = "";
    this.className = "";
    this.attrs = {};
    this.children = [];
    this.parentNode = null;
    this.value = "";
    this._text = "";
    this._html = "";
    this._listeners = {};
    this.scrollTop = 0;
    this.scrollHeight = 0;
  }
  set textContent(value) {
    this._text = String(value == null ? "" : value);
    this._html = escapeHtml(this._text);
    this.children = [];
    if (this.ownerDocument) this.ownerDocument._ids[this.id] = this;
  }
  get textContent() { return this._text; }
  set innerHTML(value) {
    this._html = String(value == null ? "" : value);
    this.children = [];
    this._text = "";
    if (!this._html) return;
    const stack = [this];
    const re = /<(\/?)([a-zA-Z][\w:-]*)([^>]*?)(\/?)>|([^<]+)/g;
    let match;
    while ((match = re.exec(this._html))) {
      if (match[5] !== undefined) {
        const text = decode(match[5]);
        const parent = stack[stack.length - 1];
        parent._text += text;
        if (parent.tagName === "TEXTAREA") parent.value += text;
        continue;
      }
      const closing = match[1] === "/";
      const tag = match[2].toLowerCase();
      if (closing) {
        if (stack.length > 1) stack.pop();
        continue;
      }
      const node = this.ownerDocument.createElement(tag);
      const attrRe = /([\w:-]+)(?:\s*=\s*("([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
      let attr;
      while ((attr = attrRe.exec(match[3]))) {
        const name = attr[1];
        const value = decode(attr[3] !== undefined ? attr[3] :
          attr[4] !== undefined ? attr[4] :
          attr[5] !== undefined ? attr[5] : "");
        if (name === "class") node.className = value;
        else if (name === "id") node.id = value;
        else node.attrs[name] = value;
      }
      stack[stack.length - 1].appendChild(node);
      if (!(match[4] === "/" || VOID.has(tag))) stack.push(node);
    }
  }
  get innerHTML() { return this._html; }
  setAttribute(name, value) {
    this.attrs[name] = String(value);
    if (name === "id") this.id = String(value);
    if (name === "class") this.className = String(value);
    if (name === "id" && this.ownerDocument) this.ownerDocument._ids[this.id] = this;
  }
  getAttribute(name) {
    return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null;
  }
  appendChild(child) {
    child.parentNode = this;
    this.children.push(child);
    if (child.id && this.ownerDocument) this.ownerDocument._ids[child.id] = child;
    return child;
  }
  removeChild(child) {
    const index = this.children.indexOf(child);
    if (index !== -1) this.children.splice(index, 1);
    child.parentNode = null;
    return child;
  }
  addEventListener(type, handler) {
    (this._listeners[type] = this._listeners[type] || []).push(handler);
  }
  dispatchEvent(event) {
    (this._listeners[event.type] || []).forEach((handler) => handler(event));
    return true;
  }
  click() {
    const event = { type: "click", target: this, preventDefault() {}, stopPropagation() {} };
    (this._listeners.click || []).forEach((handler) => handler(event));
  }
  focus() {
    this._focused = true;
  }
  setSelectionRange() {}
  querySelector(selector) {
    return descendants(this).find((node) => matches(node, selector)) || null;
  }
  querySelectorAll(selector) {
    return descendants(this).filter((node) => matches(node, selector));
  }
}

function translate(fallback, params) {
  return String(fallback == null ? "" : fallback).replace(/\{(\w+)\}/g, (token, name) => (
    params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token
  ));
}

function makeView(state) {
  const sender = { textContent: "Ana" };
  const message = {
    querySelector(selector) { return selector === ".thread-from" ? sender : selector === ".thread-msg-action[data-reply-from]" ? { getAttribute() { return null; } } : null; },
  };
  const view = {
    id: "t1",
    querySelector(selector) {
      return selector === ".thread-heading h2" ? { textContent: "Beta" }
        : selector === ".thread-message.is-active-message" ? message : null;
    },
    querySelectorAll(selector) {
      return selector === ".thread-message" ? [message] : [];
    },
    getAttribute(name) {
      if (name === "data-thread-id") return view.id;
      return null;
    },
  };
  return view;
}

function build(options) {
  const config = options || {};
  const state = {
    view: null,
    composeBody: { innerHTML: "Intro", textContent: "Intro", focus() {} },
    input: null,
    calls: [],
    openCalls: 0,
    sent: [],
    focusCalls: [],
    handoffResult: null,
    handoffThrow: false,
    fetchCalls: [],
    accessAllowed: config.accessAllowed !== false,
  };

  const doc = {
    readyState: "complete",
    _ids: {},
    _listeners: {},
    activeElement: null,
    createElement(tag) { return new Element(tag, doc); },
    getElementById(id) {
      if (id === "compose-body") return state.composeBody;
      if (id === "messageInput") return state.input;
      return doc._ids[id] || null;
    },
    querySelector(selector) {
      if (selector === "#mail-content .thread-view") return state.view;
      if (selector === "#compose-form #compose-body") return null;
      return doc.body.querySelector(selector);
    },
    querySelectorAll() { return []; },
    addEventListener(type, handler) {
      (doc._listeners[type] = doc._listeners[type] || []).push(handler);
    },
    dispatchEvent(event) {
      (doc._listeners[event.type] || []).forEach((handler) => handler(event));
      return true;
    },
  };
  doc.body = doc.createElement("body");
  doc.documentElement = doc.createElement("html");
  state.view = makeView(state);

  const input = doc.createElement("textarea");
  input.id = "messageInput";
  input.value = config.draft || "";
  doc.body.appendChild(input);
  state.input = input;

  const win = {
    gbT(key, fallback, params) { return translate(fallback || key, params); },
    Event: function Event(type, init) {
      this.type = type;
      this.bubbles = !!(init && init.bubbles);
    },
    CustomEvent: function CustomEvent(type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
    listeners: {},
    addEventListener(type, handler) {
      (win.listeners[type] = win.listeners[type] || []).push(handler);
    },
    dispatchEvent(event) {
      (win.listeners[event.type] || []).forEach((handler) => handler(event));
      return true;
    },
    setTimeout() { return 0; },
    clearTimeout() {},
    WindowManager: {
      openWindows: [{ id: "chat" }],
      focus(id) { state.focusCalls.push(id); },
      openDeepLink(id) { state.focusCalls.push(id); },
      toggleMinimize(id) { state.focusCalls.push(id); },
    },
    sendMessage(message) { state.sent.push(message); },
    openCompose() { state.composeOpened = true; },
    mailFetch(url) {
      state.fetchCalls.push(String(url));
      if (config.deferredFetch) {
        return new Promise((resolve) => { state.resolveFetch = resolve; });
      }
      return Promise.resolve({ ok: state.accessAllowed });
    },
    gbLogError() {},
  };
  win.document = doc;
  win.window = win;

  const sandbox = {
    window: win,
    document: doc,
    Event: win.Event,
    CustomEvent: win.CustomEvent,
    console,
    Promise,
    setTimeout() { return 0; },
    clearTimeout() {},
  };
  vm.createContext(sandbox);
  if (config.loadEntityChat !== false) {
    vm.runInContext(entityChatSource, sandbox, { filename: "entity-chat.js" });
  }
  vm.runInContext(mailSource, sandbox, { filename: "11_mail_reader.js" });

  if (win.GBEntityChat) {
    const original = win.GBEntityChat.handoff;
    win.GBEntityChat.handoff = function (source, context, question, opts) {
      state.calls.push({ source, context, question, opts });
      if (state.handoffThrow) throw new Error("handoff exploded");
      if (state.handoffResult) return state.handoffResult;
      return original.call(this, source, context, question, opts);
    };
    win.GBEntityChat.open = function () { state.openCalls += 1; return true; };
  }

  const fixture = {
    win, doc, state,
    view: state.view,
    input,
    open() {
      win.mailDraftReplyWithChat();
      const host = doc.getElementById("mail-chat-context");
      assert(host, "the mail chip must be mounted");
      return {
        host,
        status: host.querySelector(".mail-chat-context-status"),
        question: host.querySelector(".mail-chat-question"),
        ask: host.querySelector("[data-mail-chat-ask]"),
      };
    },
  };
  return fixture;
}

const flush = () => new Promise((resolve) => setImmediate(resolve));
async function settle() {
  for (let i = 0; i < 6; i += 1) await flush();
}

// ---- regression cases -----------------------------------------------------

(async () => {
  // 1. A ready handoff stages a scoped draft in Chat and only then shows review.
  let fixture = build({ draft: "my reply" });
  let chip = fixture.open();
  chip.question.value = "Can you confirm the dates?";
  chip.ask.click();
  assert.strictEqual(chip.status.textContent, "Checking access\u2026",
    "progress starts with the access check");
  await settle();
  assert.strictEqual(fixture.state.calls.length, 1, "the shared handoff is called once");
  const call = fixture.state.calls[0];
  assert.strictEqual(call.source, "mail:t1", "the source is a valid mail type/id");
  assert(call.context.indexOf("Beta") !== -1, "the context names the thread");
  assert(call.context.indexOf("Ana") !== -1, "the context names the sender");
  assert(call.context.indexOf("inbox") !== -1, "the context names the folder");
  assert.strictEqual(call.question, "Can you confirm the dates?", "the editable question travels");
  assert.strictEqual(typeof call.opts.checkAccess, "function", "access is rechecked by the helper");
  assert.strictEqual(fixture.state.openCalls, 0, "the invalid open() path is never used");
  assert(chip.status.textContent.indexOf("Review the context") !== -1,
    "review is shown only after a ready handoff");
  assert(fixture.input.value.indexOf("Beta") !== -1, "Chat receives the thread context");
  assert(fixture.input.value.indexOf("Can you confirm the dates?") !== -1,
    "Chat receives the reviewed question");
  assert(fixture.input.value.indexOf("my reply") !== -1, "the existing Chat draft is kept");
  assert.strictEqual(fixture.state.sent.length, 0, "nothing is sent");
  assert(fixture.state.focusCalls.indexOf("chat") !== -1, "Chat is focused");
  // 2. A rejected handoff surfaces its real reason, not the review instruction.
  fixture = build({ draft: "my reply" });
  chip = fixture.open();
  chip.question.value = "Keep this question";
  fixture.state.handoffResult = { ok: false, reason: "Service unavailable" };
  chip.ask.click();
  await settle();
  assert.strictEqual(chip.status.textContent, "Service unavailable",
    "the real failure is shown");
  assert(chip.status.textContent.indexOf("Review the context") === -1,
    "the review instruction is suppressed on failure");
  assert.strictEqual(chip.question.value, "Keep this question", "the question stays editable");
  assert.strictEqual(fixture.input.value, "my reply", "the existing draft is untouched on failure");
  assert.strictEqual(fixture.state.sent.length, 0, "nothing is sent on failure");
  // 3. A missing Chat helper is reported separately and keeps the question.
  fixture = build({ loadEntityChat: false });
  chip = fixture.open();
  chip.question.value = "Question kept offline";
  chip.ask.click();
  await settle();
  assert(chip.status.textContent.indexOf("not available") !== -1,
    "missing Chat is announced");
  assert.strictEqual(chip.question.value, "Question kept offline", "the question is kept");
  assert.strictEqual(fixture.state.sent.length, 0, "nothing is sent without Chat");
  // 4. A thread change while access is pending is not handed off.
  fixture = build({ deferredFetch: true });
  chip = fixture.open();
  chip.question.value = "Should not travel";
  chip.ask.click();
  assert.strictEqual(chip.status.textContent, "Checking access\u2026", "the check is pending");
  fixture.view.id = "t2";
  fixture.state.resolveFetch({ ok: true });
  await settle();
  assert.strictEqual(fixture.state.calls.length, 0, "the stale thread is never handed off");
  assert(chip.status.textContent.indexOf("no longer have access") !== -1,
    "the changed thread is reported");
  assert.strictEqual(fixture.input.value, "", "the stale draft is discarded");
  assert.strictEqual(fixture.state.sent.length, 0, "nothing is sent for a stale thread");
  // 5. An empty question is validated before any access check or handoff.
  fixture = build();
  chip = fixture.open();
  chip.question.value = "   ";
  chip.ask.click();
  assert.strictEqual(chip.status.textContent, "Write a question first.",
    "the empty question is reported");
  assert.strictEqual(fixture.state.fetchCalls.length, 0, "no access request is made");
  assert.strictEqual(fixture.state.calls.length, 0, "no handoff is attempted");
  assert(chip.question._focused, "the question regains focus");

  console.log("PASS mail-ask-chat (#3836): shared handoff, real failures, scoped draft, no send");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
