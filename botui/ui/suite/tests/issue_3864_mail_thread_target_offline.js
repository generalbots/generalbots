#!/usr/bin/env node
"use strict";

/*
 * #3864 — Mail "Collapse all" left the older sender selected for "Draft a
 * reply" while only the newest message was expanded, so the composer could be
 * addressed to the wrong person.
 *
 * This Node/VM regression loads the shipped thread-selection module and the
 * shipped Mail reader in a tiny sandbox and proves:
 *   1. Collapse all leaves the newest message open and selected;
 *   2. expanding an older message makes it the reply target;
 *   3. closing the last open message leaves no target and no composer;
 *   4. repeated collapse/expand cycles always agree with the open message;
 *   5. the reply payload (To, subject, In-Reply-To, chip facts) comes from the
 *      selected message and never from the previously expanded one.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3864_mail_thread_target_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const REPLY_MODULE = "botui/ui/suite/mail/modules/05b_mail_reply.js";
const MAIL_READER = "botui/ui/suite/mail/modules/11_mail_reader.js";
const MAIL_HTML = "botui/ui/suite/mail/mail.html";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const replySource = read(REPLY_MODULE);
const readerSource = read(MAIL_READER);
const mailHtml = read(MAIL_HTML);

// ---- static guards --------------------------------------------------------

assert(replySource.includes("data-mail-collapse"),
  "the thread selection module owns the Collapse all control");
assert(!readerSource.includes("markActiveMessage"),
  "the click-only active class is gone from the reader");
assert(!readerSource.includes(".thread-reply-primary"),
  "the reader no longer falls back to the newest reply when nothing is selected");
assert(readerSource.includes("mail-reply-target-required"),
  "a reply without an expanded message is refused with a message");
assert(mailHtml.indexOf("05b_mail_reply.js") !== -1 &&
  mailHtml.indexOf("05b_mail_reply.js") < mailHtml.indexOf("11_mail_reader.js"),
  "the reply module that owns the selection loads before the reader");
for (const locale of LOCALES) {
  assert(read("botlib/locales/" + locale + "/email.ftl").includes("mail-reply-target-required ="),
    locale + " carries the new key");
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

function matchesSimple(node, selector) {
  let rest = String(selector).trim();
  const attrs = [];
  rest = rest.replace(/\[([\w-]+)(?:="([^"]*)")?\]/g, (token, name, value) => {
    attrs.push([name, value]);
    return "";
  });
  const ids = (rest.match(/#[\w-]+/g) || []).map((token) => token.slice(1));
  const classes = (rest.match(/\.[\w-]+/g) || []).map((token) => token.slice(1));
  rest = rest.replace(/#[\w-]+/g, "").replace(/\.[\w-]+/g, "").trim();
  if (rest && String(node.tagName || "").toLowerCase() !== rest.toLowerCase()) return false;
  if (ids.some((id) => node.id !== id)) return false;
  if (classes.some((name) => !node.classList.contains(name))) return false;
  return attrs.every(([name, value]) => node.getAttribute(name) !== null &&
    (value === undefined || node.getAttribute(name) === decode(value)));
}

function matches(node, selector) {
  return String(selector).split(",").some((part) => {
    const chain = part.trim().split(/\s+/).filter(Boolean);
    if (!chain.length || !matchesSimple(node, chain[chain.length - 1])) return false;
    let index = chain.length - 2;
    let current = node.parentNode;
    while (index >= 0 && current) {
      if (matchesSimple(current, chain[index])) index -= 1;
      current = current.parentNode;
    }
    return index < 0;
  });
}

function descendants(root) {
  const out = [];
  (function walk(node) {
    for (const child of node.children || []) { out.push(child); walk(child); }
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
    this.open = false;
    this.disabled = false;
    this._text = "";
    this._html = "";
    this._listeners = {};
    this.classList = {
      contains: (name) => this._classes().indexOf(name) !== -1,
      add: (name) => { if (this._classes().indexOf(name) === -1) this.className = this._classes().concat(name).join(" "); },
      remove: (name) => { this.className = this._classes().filter((other) => other !== name).join(" "); },
      toggle: (name, force) => {
        const on = force === undefined ? this._classes().indexOf(name) === -1 : !!force;
        if (on) this.classList.add(name); else this.classList.remove(name);
        return on;
      },
    };
  }
  _classes() { return String(this.className || "").split(/\s+/).filter(Boolean); }
  get nextSibling() {
    if (!this.parentNode) return null;
    const list = this.parentNode.children;
    return list[list.indexOf(this) + 1] || null;
  }
  set textContent(value) {
    this._text = String(value == null ? "" : value);
    this._html = escapeHtml(this._text);
    this.children = [];
  }
  get textContent() {
    if (this.children.length) return this.children.map((child) => child.textContent).join("");
    return this._text;
  }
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
        const parent = stack[stack.length - 1];
        parent._text += decode(match[5]);
        continue;
      }
      const tag = match[2].toLowerCase();
      if (match[1] === "/") {
        if (stack.length > 1) stack.pop();
        continue;
      }
      const node = this.ownerDocument.createElement(tag);
      const attrRe = /([\w:-]+)(?:\s*=\s*("([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
      let attr;
      while ((attr = attrRe.exec(match[3]))) {
        const value = decode(attr[3] !== undefined ? attr[3] :
          attr[4] !== undefined ? attr[4] : attr[5] !== undefined ? attr[5] : "");
        node.setAttribute(attr[1], value);
        if (attr[1] === "disabled") node.disabled = true;
      }
      stack[stack.length - 1].appendChild(node);
      if (!(match[4] === "/" || VOID.has(tag))) stack.push(node);
    }
  }
  get innerHTML() { return escapeHtml(this.textContent); }
  setAttribute(name, value) {
    this.attrs[name] = String(value);
    if (name === "id") { this.id = String(value); if (this.ownerDocument) this.ownerDocument._ids[this.id] = this; }
    if (name === "class") this.className = String(value);
    if (name === "open") this.open = true;
  }
  getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; }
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
  addEventListener(type, handler) { (this._listeners[type] = this._listeners[type] || []).push(handler); }
  dispatchEvent(event) { (this._listeners[event.type] || []).forEach((handler) => handler(event)); return true; }
  click() {
    if (this.disabled) return false;
    this.dispatchEvent({ type: "click", target: this, preventDefault() {}, stopPropagation() {} });
    return true;
  }
  querySelector(selector) { return descendants(this).filter((node) => matches(node, selector))[0] || null; }
  querySelectorAll(selector) { return descendants(this).filter((node) => matches(node, selector)); }
  closest(selector) {
    let node = this;
    while (node) {
      if (node.classList && matches(node, selector)) return node;
      node = node.parentNode;
    }
    return null;
  }
}

function translate(fallback, params) {
  return String(fallback == null ? "" : fallback).replace(/\{(\w+)\}/g, (token, name) => (
    params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token
  ));
}
// ---- sandbox --------------------------------------------------------------

function message(doc, id, from, subject) {
  const details = doc.createElement("details");
  details.className = "thread-message";
  details.setAttribute("data-id", id);
  const summary = doc.createElement("summary");
  summary.className = "thread-msg-header";
  details.appendChild(summary);
  const sender = doc.createElement("span");
  sender.className = "thread-from";
  sender.textContent = "<" + from + ">";
  summary.appendChild(sender);
  const actions = doc.createElement("div");
  actions.className = "thread-msg-actions";
  details.appendChild(actions);
  const reply = doc.createElement("button");
  reply.className = "thread-msg-action";
  reply.setAttribute("data-reply-from", from);
  reply.setAttribute("data-reply-subject", subject);
  reply.setAttribute("data-in-reply-to", id);
  actions.appendChild(reply);
  return details;
}

function build() {
  const doc = {
    _ids: {},
    activeElement: null,
    createElement(tag) { return new Element(tag, doc); },
    getElementById(id) { return doc._ids[id] || null; },
    querySelector(selector) { return doc.body.querySelector(selector); },
    addEventListener() {},
    dispatchEvent() { return true; },
  };
  doc.body = doc.createElement("body");

  const content = doc.createElement("div");
  content.id = "mail-content";
  doc.body.appendChild(content);
  const view = doc.createElement("div");
  view.className = "thread-view";
  view.setAttribute("data-thread-id", "t1");
  content.appendChild(view);
  const header = doc.createElement("div");
  header.className = "thread-header";
  view.appendChild(header);
  const heading = doc.createElement("div");
  heading.className = "thread-heading";
  header.appendChild(heading);
  const title = doc.createElement("h2");
  title.textContent = "Beta";
  heading.appendChild(title);
  const older = message(doc, "msg1", "ana@example.test", "Re: Beta");
  const newer = message(doc, "msg2", "bia@example.test", "Re: Beta");
  newer.open = true;
  view.appendChild(older);
  view.appendChild(newer);

  const form = doc.createElement("form");
  form.id = "compose-form";
  doc.body.appendChild(form);
  for (const id of ["compose-to", "compose-subject", "compose-in-reply-to"]) {
    const input = doc.createElement("input");
    input.id = id;
    form.appendChild(input);
  }
  const body = doc.createElement("div");
  body.id = "compose-body";
  form.appendChild(body);

  const state = { composeOpened: false, announced: [] };
  const win = {
    gbT(key, fallback, params) { return translate(fallback || key, params); },
    addEventListener() {},
    openCompose() { state.composeOpened = true; },
  };
  win.document = doc;
  win.window = win;
  win.GBMailTriage = {
    t(key, fallback, params) { return translate(fallback || key, params); },
    announce(text) { state.announced.push(String(text)); },
    currentFolder() { return "inbox"; },
    focusRow() {},
  };

  const sandbox = { window: win, document: doc, console, Promise, Event: function Event(type) { this.type = type; } };
  vm.createContext(sandbox);
  vm.runInContext(replySource, sandbox, { filename: "05b_mail_reply.js" });
  vm.runInContext(readerSource, sandbox, { filename: "11_mail_reader.js" });
  win.GBMailReader.enhanceReader();

  return {
    doc,
    state,
    view,
    older,
    newer,
    tools: view.querySelector(".thread-reader-tools"),
    activeId() {
      const node = view.querySelector(".thread-message.is-active-message");
      return node ? node.getAttribute("data-id") : null;
    },
    replyActionId() {
      const node = view.querySelector(".thread-message.is-active-message .thread-msg-action[data-reply-from]");
      return node ? node.getAttribute("data-in-reply-to") : null;
    },
    /* The browser flips <details> and then fires `toggle` on the view. */
    reveal(node) { node.open = true; view.dispatchEvent({ type: "toggle", target: node }); },
    hide(node) { node.open = false; view.dispatchEvent({ type: "toggle", target: node }); },
    clickSummary(node) {
      view.dispatchEvent({
        type: "click",
        target: node.querySelector(".thread-msg-header"),
        preventDefault() {},
        stopPropagation() {},
      });
    },
    clickTools(selector) { this.tools.querySelector(selector).click(); },
    draft() {
      state.composeOpened = false;
      this.doc.getElementById("compose-to").value = "";
      this.doc.getElementById("compose-subject").value = "";
      this.doc.getElementById("compose-in-reply-to").value = "";
      this.clickTools("[data-mail-draft-chat]");
      return {
        opened: state.composeOpened,
        to: this.doc.getElementById("compose-to").value,
        subject: this.doc.getElementById("compose-subject").value,
        thread: this.doc.getElementById("compose-in-reply-to").value,
        chip: this.doc.getElementById("mail-chat-context"),
        facts: this.facts(),
      };
    },
    facts() {
      const chip = this.doc.getElementById("mail-chat-context");
      const facts = chip ? chip.querySelector(".mail-chat-context-facts") : null;
      return facts ? facts.textContent : "";
    },
  };
}

// ---- regression cases -----------------------------------------------------

// 1. The newest message starts as the target and the reply payload agrees.
let env = build();
assert.strictEqual(env.older.open, false, "the older message starts collapsed");
assert.strictEqual(env.newer.open, true, "the newest message starts expanded");
assert.strictEqual(env.activeId(), "msg2", "the newest expanded message is selected");
assert.strictEqual(env.replyActionId(), "msg2", "the keyboard reply selector resolves the target");
let draft = env.draft();
assert.strictEqual(draft.opened, true, "drafting opens the composer");
assert.strictEqual(draft.to, "bia@example.test", "the recipient is the newest sender");
assert.strictEqual(draft.thread, "msg2", "In-Reply-To is the newest message");
assert.strictEqual(draft.subject, "Re: Beta", "the subject comes from the selected message");
assert(draft.facts.indexOf("bia@example.test") !== -1, "the chip names the selected sender");

// 2. #3864: expand the older message, then Collapse all.
env = build();
env.reveal(env.older);
assert.strictEqual(env.activeId(), "msg1", "expanding the older message makes it the target");
env.clickTools("[data-mail-collapse]");
assert.strictEqual(env.older.open, false, "Collapse all closes the older message");
assert.strictEqual(env.newer.open, true, "Collapse all keeps only the newest message open");
assert.strictEqual(env.activeId(), "msg2", "Collapse all selects the newest expanded message");
draft = env.draft();
assert.strictEqual(draft.to, "bia@example.test", "the reply goes to the newest sender, not the older one");
assert.strictEqual(draft.thread, "msg2", "the reply references the newest message");
assert(draft.facts.indexOf("ana@example.test") === -1, "the older sender never reaches the chip");

// 3. Expand an older message after collapsing: it becomes the target again.
env = build();
env.reveal(env.older);
env.clickTools("[data-mail-collapse]");
env.clickSummary(env.older);
assert.strictEqual(env.activeId(), "msg1", "a header click selects the message that opens");
env.reveal(env.older);
draft = env.draft();
assert.strictEqual(draft.to, "ana@example.test", "the recipient follows the expanded message");
assert.strictEqual(draft.thread, "msg1", "In-Reply-To follows the expanded message");
assert(draft.facts.indexOf("ana@example.test") !== -1, "the chip names the expanded sender");

// 4. All messages closed: no target, no composer, and a clear explanation.
env = build();
env.clickTools("[data-mail-collapse]");
env.hide(env.newer);
assert.strictEqual(env.activeId(), null, "closing the last message clears the target");
assert.strictEqual(env.replyActionId(), null, "the keyboard reply has no stale target");
draft = env.draft();
assert.strictEqual(draft.opened, false, "no composer opens without a target");
assert.strictEqual(draft.chip, null, "no reply chip is built without a target");
assert.deepStrictEqual(env.state.announced, ["Choose a message to reply to."],
  "the reader asks for a message instead of guessing");

// 5. Repeated collapse/expand cycles always agree with the open message.
env = build();
for (const next of [env.older, env.newer, env.older, env.newer]) {
  env.reveal(next);
  assert.strictEqual(env.activeId(), next.getAttribute("data-id"), "the revealed message is the target");
  env.clickTools("[data-mail-collapse]");
  assert.strictEqual(env.activeId(), "msg2", "Collapse all always returns to the newest message");
  assert.strictEqual(env.older.open, false, "no older message stays open after Collapse all");
}
assert.strictEqual(env.newer.open, true, "the newest message stays expanded");

// 6. Expand all keeps an existing target; without one it selects the newest.
env = build();
env.reveal(env.older);
env.clickTools("[data-mail-expand]");
assert.strictEqual(env.older.open, true, "Expand all opens the older message");
assert.strictEqual(env.activeId(), "msg1", "Expand all does not retarget an existing selection");
env.clickTools("[data-mail-collapse]");
env.hide(env.newer);
env.clickTools("[data-mail-expand]");
assert.strictEqual(env.activeId(), "msg2", "Expand all without a target selects the newest message");

console.log("PASS issue #3864 — Collapse all reply target and payload");
