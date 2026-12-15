#!/usr/bin/env node
"use strict";

/*
 * #3837 — Mail "Add to the reply draft" copied the private question and the
 * thread metadata into the outgoing body.
 *
 * This Node/VM regression loads the shipped Mail reader in a tiny sandbox and
 * proves:
 *   1. the insert button stays disabled until a reply was produced;
 *   2. only the reviewed reply prose reaches the composer — an echoed
 *      Question:/Context:/From:/Message: block is filtered out;
 *   3. a question-only answer is rejected and leaves the draft untouched;
 *   4. the reviewed text is inserted as plain text, at the caret, with undo;
 *   5. a draft that changes during the asynchronous access check is left
 *      untouched;
 *   6. a Chat completion supplies the reviewed snippet, never the question.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3837_mail_reply_draft_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MAIL_READER = "botui/ui/suite/mail/modules/11_mail_reader.js";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const PRIVATE_QUESTION = "Draft a polite reply to this message.";

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const mailSource = read(MAIL_READER);

// ---- static guards --------------------------------------------------------

assert(!mailSource.includes("contextBlock("),
  "the insert path no longer builds a context/question block");
assert(mailSource.includes("publicProse("),
  "the insert path filters private context through publicProse");
assert(mailSource.includes("reviewed = \"\""),
  "a reviewed snippet is the only source for insertion");
for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/email.ftl");
  for (const key of ["mail-chat-review-empty", "mail-chat-review-ready", "mail-chat-review-stale"]) {
    assert(catalog.includes(key + " ="), locale + " carries " + key);
  }
}

// ---- tiny DOM -------------------------------------------------------------

const ENTITIES = {
  "&lt;": "<", "&gt;": ">", "&amp;": "&", "&quot;": "\"",
  "&#39;": "'", "&nbsp;": " ", "&times;": "\u00d7",
};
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
    this.dataset = {};
    this.style = {};
    this.hidden = false;
    this.disabled = false;
    this.scrollTop = 0;
    this.scrollHeight = 0;
  }
  set textContent(value) {
    this._text = String(value == null ? "" : value);
    this._html = escapeHtml(this._text);
    this.children = [];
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
        else if (name === "id") { node.id = value; this.ownerDocument._ids[value] = node; }
        else node.attrs[name] = value;
        if (name === "disabled") node.disabled = true;
        if (name === "hidden") node.hidden = true;
      }
      stack[stack.length - 1].appendChild(node);
      if (!(match[4] === "/" || VOID.has(tag))) stack.push(node);
    }
  }
  get innerHTML() { return this._html; }
  setAttribute(name, value) {
    this.attrs[name] = String(value);
    if (name === "id") { this.id = String(value); if (this.ownerDocument) this.ownerDocument._ids[this.id] = this; }
    if (name === "class") this.className = String(value);
  }
  getAttribute(name) {
    return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null;
  }
  removeAttribute(name) { delete this.attrs[name]; }
  appendChild(child) {
    child.parentNode = this;
    this.children.push(child);
    if (child.id && this.ownerDocument) this.ownerDocument._ids[child.id] = child;
    return child;
  }
  insertBefore(child, before) {
    const index = this.children.indexOf(before);
    child.parentNode = this;
    if (index === -1) this.children.push(child);
    else this.children.splice(index, 0, child);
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
    if (this.disabled) return false;
    const event = { type: "click", target: this, preventDefault() {}, stopPropagation() {} };
    (this._listeners.click || []).forEach((handler) => handler(event));
    return true;
  }
  focus() {
    this._focused = true;
    if (this.ownerDocument) this.ownerDocument.activeElement = this;
  }
  setSelectionRange() {}
  querySelector(selector) {
    return descendants(this).find((node) => matches(node, selector)) || null;
  }
  querySelectorAll(selector) {
    return descendants(this).filter((node) => matches(node, selector));
  }
  closest() { return null; }
}

function translate(fallback, params) {
  return String(fallback == null ? "" : fallback).replace(/\{(\w+)\}/g, (token, name) => (
    params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token
  ));
}

function makeView() {
  const sender = { textContent: "Ana" };
  const reply = {
    getAttribute(name) {
      if (name === "data-reply-from") return "ana@example.com";
      if (name === "data-reply-subject") return "Re: Beta";
      if (name === "data-in-reply-to") return "<m1@example.com>";
      return null;
    },
  };
  const message = {
    querySelector(selector) {
      if (selector === ".thread-from") return sender;
      if (selector === ".thread-msg-action[data-reply-from]") return reply;
      return null;
    },
    classList: { add() {}, toggle() {} },
  };
  const view = {
    id: "t1",
    querySelector(selector) {
      if (selector === ".thread-heading h2") return { textContent: "Beta" };
      if (selector === ".thread-message.is-active-message") return message;
      return null;
    },
    querySelectorAll(selector) {
      return selector === ".thread-message" ? [message] : [];
    },
    getAttribute(name) { return name === "data-thread-id" ? view.id : null; },
  };
  return view;
}

function build(options) {
  const config = options || {};
  const state = {
    view: makeView(),
    calls: [],
    commands: [],
    resolveFetch: null,
    deferred: !!config.deferred,
  };

  const doc = {
    readyState: "complete",
    _ids: {},
    _listeners: {},
    activeElement: null,
    createElement(tag) { return new Element(tag, doc); },
    createTextNode(text) { const node = new Element("#text", doc); node.textContent = text; return node; },
    getElementById(id) { return doc._ids[id] || null; },
    querySelector(selector) {
      if (selector === "#mail-content .thread-view") return state.view;
      if (selector === "#compose-form #compose-body") return state.body;
      return null;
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

  const form = doc.createElement("form");
  form.id = "compose-form";
  doc.body.appendChild(form);

  const body = doc.createElement("div");
  body.id = "compose-body";
  body.setAttribute("contenteditable", "true");
  body.innerHTML = config.html || "Intro";
  form.appendChild(body);
  state.body = body;

  const thread = doc.createElement("input");
  thread.id = "compose-in-reply-to";
  thread.value = "<m1@example.com>";
  form.appendChild(thread);

  const subject = doc.createElement("input");
  subject.id = "compose-subject";
  subject.value = "Re: Beta";
  form.appendChild(subject);

  const win = {
    gbT(key, fallback, params) { return translate(fallback || key, params); },
    Event: function Event(type, init) { this.type = type; this.bubbles = !!(init && init.bubbles); },
    listeners: {},
    addEventListener(type, handler) {
      (win.listeners[type] = win.listeners[type] || []).push(handler);
    },
    dispatchEvent(event) {
      (win.listeners[event.type] || []).forEach((handler) => handler(event));
      return true;
    },
    openCompose() { state.composeOpened = true; },
    mailFetch(url) {
      state.calls.push(String(url));
      if (state.deferred) return new Promise((resolve) => { state.resolveFetch = resolve; });
      return Promise.resolve({ ok: config.accessAllowed !== false });
    },
  };
  win.document = doc;
  win.window = win;

  doc.execCommand = function (command, ui, text) {
    if (command !== "insertText") return false;
    state.commands.push(String(text));
    body.innerHTML = String(body.innerHTML || "") + escapeHtml(text).replace(/\n/g, "<br>");
    return true;
  };

  const sandbox = {
    window: win,
    document: doc,
    Event: win.Event,
    CustomEvent: win.Event,
    console,
    Promise,
    setTimeout() { return 0; },
    clearTimeout() {},
  };
  vm.createContext(sandbox);
  vm.runInContext(mailSource, sandbox, { filename: "11_mail_reader.js" });

  const api = win.GBMailReader;
  assert(api, "the reader registers window.GBMailReader");
  return {
    api,
    win,
    doc,
    state,
    body,
    open() {
      win.mailDraftReplyWithChat();
      const host = doc.getElementById("mail-chat-context");
      assert(host, "the mail chip must be mounted");
      return {
        host,
        status: host.querySelector(".mail-chat-context-status"),
        question: host.querySelector(".mail-chat-question"),
        insert: host.querySelector("[data-mail-chat-insert]"),
        preview: host.querySelector(".mail-chat-review"),
      };
    },
  };
}

const flush = () => new Promise((resolve) => setImmediate(resolve));
async function settle() {
  for (let i = 0; i < 6; i += 1) await flush();
}

// ---- regression cases -----------------------------------------------------

(async () => {
  // 1. No reviewed result: insertion stays disabled and never calls the server.
  let env = build();
  let chip = env.open();
  assert.strictEqual(chip.insert.disabled, true, "insert starts disabled");
  assert.strictEqual(chip.preview.hidden, true, "there is no preview yet");
  assert.strictEqual(env.api.canInsert(), false, "the reader reports no reviewed reply");
  assert.strictEqual(await env.api.insertReviewed(), false, "inserting without a reply is refused");
  assert.strictEqual(env.body.textContent, "Intro", "the draft is byte-for-byte unchanged");
  assert.strictEqual(env.state.calls.length, 0, "the access check is not called without a result");

  // 2. Only the reviewed prose is inserted; echoed metadata is stripped.
  env = build();
  chip = env.open();
  env.api.review("Obrigada, Ana.\nQuestion: " + PRIVATE_QUESTION +
    "\nContext: mail Beta\nMessage: Beta\nFrom: Ana <ana@example.com>\n" +
    "Messages in the conversation: 1\nFrom Ana · 1 messages in this conversation");
  assert.strictEqual(chip.preview.textContent, "Obrigada, Ana.", "only the reply prose is previewed");
  assert.strictEqual(chip.insert.disabled, false, "insert is enabled by the reviewed reply");
  assert.strictEqual(env.api.canInsert(), true, "the reader reports a reviewed reply");
  assert.strictEqual(await env.api.insertReviewed(), true, "the reviewed reply is inserted");
  assert.strictEqual(env.body.textContent, "IntroObrigada, Ana.", "the draft keeps its text and adds the reply");
  assert.strictEqual(env.body.textContent.indexOf("Question:"), -1, "the private question never leaks");
  assert.strictEqual(env.body.textContent.indexOf("Context:"), -1, "the internal context never leaks");
  assert.strictEqual(env.body.textContent.indexOf("Beta"), -1, "the subject never leaks");
  assert.strictEqual(env.body.textContent.indexOf("ana@example.com"), -1, "the sender address never leaks");
  assert.deepStrictEqual(env.state.commands, ["Obrigada, Ana."], "only the prose reaches the caret command");
  assert.strictEqual(chip.status.textContent, "Added to the reply draft. Review and send it when ready.",
    "the success message is honest");
  assert.strictEqual(chip.insert.disabled, true, "a second insert needs a new review");

  // 3. A question-only answer is not a reply and cannot be inserted.
  env = build();
  chip = env.open();
  env.api.review(PRIVATE_QUESTION);
  assert.strictEqual(chip.preview.hidden, true, "the question is not offered as a reply");
  assert.strictEqual(chip.insert.disabled, true, "insert stays disabled");
  assert.strictEqual(await env.api.insertReviewed(), false, "the question is refused");
  assert.strictEqual(env.body.textContent, "Intro", "the draft is untouched");
  assert.strictEqual(env.state.calls.length, 0, "no access check for a rejected result");

  // 4. Markup in a reviewed answer is inserted as text, and undo restores it.
  env = build({ html: "<p>Intro <strong>bold</strong></p>" });
  chip = env.open();
  const original = env.body.innerHTML;
  env.api.review("Obrigada, Ana.\n<img src=x onerror=alert(1)>");
  assert.strictEqual(await env.api.insertReviewed(), true, "the reviewed answer is inserted");
  assert.strictEqual(env.body.innerHTML.indexOf("<img"), -1, "markup is escaped into plain text");
  assert.strictEqual(env.body.innerHTML.indexOf("<strong>bold</strong>") >= 0, true, "existing rich text survives");
  assert.strictEqual(env.api.undoInsert(), true, "the insertion can be undone");
  assert.strictEqual(env.body.innerHTML, original, "undo restores the exact previous draft");

  // 5. A draft that changes while access is checked is not overwritten.
  env = build({ deferred: true });
  chip = env.open();
  env.api.review("Obrigada, Ana.");
  const pending = env.api.insertReviewed();
  assert.strictEqual(chip.status.textContent, "Checking access…", "the check is pending");
  env.doc.getElementById("compose-in-reply-to").value = "<m2@example.com>";
  env.state.resolveFetch({ ok: true });
  assert.strictEqual(await pending, false, "the stale draft is refused");
  assert.strictEqual(env.body.textContent, "Intro", "the draft is untouched");
  assert.strictEqual(env.state.commands.length, 0, "nothing is inserted into the new draft");
  assert.strictEqual(chip.status.textContent,
    "The draft changed while the reply was prepared. Review the suggestion again.",
    "the stale draft is reported");

  // 6. A Chat completion supplies the snippet; the question is still filtered.
  env = build();
  chip = env.open();
  env.win.dispatchEvent({
    type: "gb-chat-bot-complete",
    detail: { content: "Obrigada, Ana.\nQuestion: " + PRIVATE_QUESTION },
  });
  assert.strictEqual(chip.preview.textContent, "Obrigada, Ana.", "Chat supplies only the reviewed prose");
  assert.strictEqual(chip.insert.disabled, false, "the Chat result enables the explicit insert");
  assert.strictEqual(await env.api.insertReviewed(), true, "the Chat result is inserted");
  assert.strictEqual(env.body.textContent, "IntroObrigada, Ana.", "the draft receives only the reply");
  assert.strictEqual(env.body.textContent.indexOf(PRIVATE_QUESTION), -1, "the question never reaches the draft");

  console.log("PASS mail-reply-draft (#3837): reviewed prose only, no question or thread context");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
