#!/usr/bin/env node
"use strict";

/*
 * #3838 — clicking a Smart Reply suggestion opened Compose empty, and the
 * chosen text must survive that handoff exactly once.
 *
 * The old chip handler wrote the suggestion into #compose-body and then called
 * openCompose(), whose resetComposeModel() cleared every field. This regression
 * boots the shipped compose, Smart Reply, shared Reply and chip-wrapper modules
 * in a tiny DOM and proves:
 *   1. the wrapper alone (no Smart Reply module) still applies the suggestion;
 *   2. the real chip path binds To/Subject/In-Reply-To and applies one copy;
 *   3. a delayed account load neither empties nor duplicates the text;
 *   4. a second selection replaces the text in the open composer in place;
 *   5. a later New message still resets, so nothing leaks.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3838_mail_smart_reply_selection_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = "botui/ui/suite/mail/modules/";
const STALE_DRAFT = "Stale draft from before the selection";

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function escapeHtml(value) {
  return String(value)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;")
    .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

class El {
  constructor(tag, doc) {
    this.tagName = String(tag || "div").toUpperCase();
    this.ownerDocument = doc;
    this.id = "";
    this.className = "";
    this.attrs = {};
    this.children = [];
    this.parentNode = null;
    this.value = "";
    this.style = {};
    this.dataset = {};
    this.checked = false;
    this.open = false;
    this.isConnected = true;
    this._text = "";
    this._html = "";
    this._listeners = {};
  }
  set textContent(value) {
    this._text = String(value == null ? "" : value);
    this._html = escapeHtml(this._text);
    this.children = [];
  }
  get textContent() { return this._text; }
  set innerHTML(value) {
    this._html = String(value == null ? "" : value);
    this._text = this._html.replace(/<[^>]*>/g, "");
    this.children = [];
  }
  get innerHTML() { return this._html; }
  get firstChild() { return this.children[0] || null; }
  setAttribute(name, value) {
    this.attrs[name] = String(value);
    if (name === "id") {
      this.id = String(value);
      if (this.ownerDocument) this.ownerDocument._ids[this.id] = this;
    }
  }
  getAttribute(name) {
    if (name === "id") return this.id || null;
    return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null;
  }
  hasAttribute(name) { return this.getAttribute(name) !== null; }
  removeAttribute(name) { delete this.attrs[name]; }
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
  replaceChildren() { this.children = []; }
  addEventListener(type, handler) {
    (this._listeners[type] = this._listeners[type] || []).push(handler);
  }
  removeEventListener(type, handler) {
    const list = this._listeners[type] || [];
    const index = list.indexOf(handler);
    if (index !== -1) list.splice(index, 1);
  }
  dispatchEvent(event) {
    (this._listeners[event.type] || []).forEach((handler) => handler.call(this, event));
    if (this.id === "compose-body" && event.type === "input") {
      this.ownerDocument._events.push("body:input");
    }
    return true;
  }
  focus() {
    this.ownerDocument.activeElement = this;
    if (this.id === "compose-body") this.ownerDocument._events.push("body:focus");
  }
  querySelector(selector) {
    if (selector === "h2") return this._find((node) => node.tagName === "H2");
    if (selector === ".mail-body") return this._find((node) => String(node.className).indexOf("mail-body") !== -1);
    if (selector === ".thread-from") return this._find((node) => String(node.className).indexOf("thread-from") !== -1);
    if (selector.indexOf("data-reply-from") !== -1) {
      return this._find((node) => node.getAttribute && node.getAttribute("data-reply-from") !== null);
    }
    return null;
  }
  querySelectorAll() { return []; }
  closest(selector) {
    let node = this;
    while (node) {
      if (selector.charAt(0) === ".") {
        const wanted = selector.slice(1);
        const classes = String(node.className || "").split(/\s+/);
        if (classes.indexOf(wanted) !== -1) return node;
      } else if (selector.charAt(0) === "#") {
        if (node.id === selector.slice(1)) return node;
      }
      node = node.parentNode;
    }
    return null;
  }
  _find(predicate) {
    for (const child of this.children) {
      if (predicate(child)) return child;
      const nested = child._find(predicate);
      if (nested) return nested;
    }
    return null;
  }
}

function boot(withSmartReply) {
  const events = [];
  const timers = [];
  const doc = {
    readyState: "complete",
    _ids: {},
    _events: events,
    activeElement: null,
    addEventListener() {},
    createElement(tag) { return new El(tag, doc); },
    getElementById(id) { return doc._ids[id] || null; },
    querySelector(selector) {
      if (selector === "#mail-content .mail-content-view" || selector === ".mail-content-view") {
        return doc._ids["mail-content-view"] || null;
      }
      if (selector === '#compose-form [type="submit"]') return doc._ids["compose-submit"] || null;
      if (selector.indexOf("data-reply-from") !== -1) {
        const view = doc._ids["mail-content-view"];
        return view ? view.querySelector("button[data-reply-from]") : null;
      }
      return null;
    },
    querySelectorAll() { return []; },
  };
  doc.body = new El("body", doc);
  const form = new El("form", doc);
  form.id = "compose-form";
  doc.body.appendChild(form);
  doc._ids["compose-form"] = form;
  const modal = new El("dialog", doc);
  modal.id = "compose-modal";
  modal.showModalCalls = 0;
  modal.showModal = function () {
    this.open = true;
    this.showModalCalls += 1;
    events.push("modal:open");
  };
  modal.close = function () { this.open = false; };
  doc.body.appendChild(modal);
  doc._ids["compose-modal"] = modal;
  [["compose-account", "select"], ["compose-to", "input"], ["compose-cc", "input"],
    ["compose-bcc", "input"], ["compose-subject", "input"],
    ["compose-in-reply-to", "input"], ["compose-body-hidden", "input"]].forEach(([id, tag]) => {
    const field = new El(tag, doc);
    field.id = id;
    form.appendChild(field);
    doc._ids[id] = field;
  });
  doc._ids["compose-account"].value = "acct-1";
  const status = new El("div", doc);
  status.id = "compose-status";
  form.appendChild(status);
  const submit = new El("button", doc);
  submit.setAttribute("type", "submit");
  form.appendChild(submit);
  doc._ids["compose-submit"] = submit;
  const body = new El("div", doc);
  body.id = "compose-body";
  body.setAttribute("contenteditable", "true");
  form.appendChild(body);
  doc._ids["compose-body"] = body;

  const view = new El("div", doc);
  view.className = "mail-content-view";
  view.setAttribute("data-email-id", "A");
  const heading = new El("h2", doc);
  heading.textContent = "Meeting";
  const sender = new El("span", doc);
  sender.className = "thread-from";
  sender.textContent = "Ana";
  const message = new El("div", doc);
  message.className = "mail-body";
  message.textContent = "Can we meet Tuesday at 10?";
  const reply = new El("button", doc);
  reply.setAttribute("data-reply-from", "ana@example.invalid");
  reply.setAttribute("data-reply-subject", "Meeting");
  reply.setAttribute("data-in-reply-to", "msg-42");
  const chips = new El("div", doc);
  chips.id = "smart-reply-A";
  chips.className = "smart-reply-chips";
  [heading, sender, message, reply, chips].forEach((node) => view.appendChild(node));
  doc.body.appendChild(view);
  doc._ids["mail-content-view"] = view;
  doc._ids["smart-reply-A"] = chips;

  let resolveSession;
  const session = new Promise((resolve) => { resolveSession = resolve; });
  const windowObj = {
    document: doc,
    Event: function Event(type, init) { this.type = type; this.bubbles = !!(init && init.bubbles); },
    gbT(key, fallback, params) {
      let text = fallback === undefined ? key : String(fallback);
      Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    MailAccounts: [{ id: "acct-1", email: "me@example.test", is_primary: true }],
    showNotification() {},
  };
  windowObj.window = windowObj;
  windowObj.fetch = (url) => {
    if (String(url).indexOf("/api/ai/generate-reply") !== -1) {
      return Promise.resolve({
        ok: true,
        status: 200,
        json: () => Promise.resolve({ suggestions: ["Tuesday works", "Thursday works"] }),
      });
    }
    return Promise.resolve({ ok: true, json: () => Promise.resolve({}) });
  };
  windowObj.GBMailDrafts = {
    begin() {
      timers.push(() => {
        events.push("draft:check");
        if (!body._text.trim()) {
          body.textContent = STALE_DRAFT;
          events.push("draft:restored");
        }
      });
    },
  };
  const sandbox = {
    window: windowObj,
    document: doc,
    fetch: (...args) => windowObj.fetch(...args),
    Event: windowObj.Event,
    console,
    Promise, JSON, String, Number, Object, Array, Date, RegExp, Math,
    setTimeout(callback) { timers.push(callback); return timers.length; },
    clearTimeout() {},
    gbT: windowObj.gbT,
    initFolderHandlers() {},
    handleCheckboxChange() {},
    mailSessionReady() { return session; },
    mailHasSession() { return true; },
    mailFetch(url) {
      if (String(url) === "/api/email/accounts") {
        return Promise.resolve({
          ok: true,
          json: () => Promise.resolve({ data: [{ id: "acct-1", email: "me@example.test", is_primary: true }] }),
        });
      }
      return Promise.resolve({ ok: true, json: () => Promise.resolve({}) });
    },
    mailAuthHeaders() { return {}; },
    mailSuiteToken() { return ""; },
    mailAccessToken() { return ""; },
    mailT: windowObj.gbT,
    refreshMailList() {},
    showNotification() {},
    atob(value) { return Buffer.from(value, "base64").toString("binary"); },
    escape: global.escape,
  };
  vm.createContext(sandbox);
  vm.runInContext(read(MODULES + "01_compose.js"), sandbox, { filename: "01_compose.js" });
  if (withSmartReply !== false) {
    vm.runInContext(read(MODULES + "05a_smart_reply.js"), sandbox, { filename: "05a_smart_reply.js" });
    vm.runInContext(read(MODULES + "05b_mail_reply.js"), sandbox, { filename: "05b_mail_reply.js" });
  }
  vm.runInContext(read(MODULES + "05_init_extras.js"), sandbox, { filename: "05_init_extras.js" });
  windowObj.openCompose = sandbox.openCompose;
  return {
    window: windowObj,
    doc,
    body,
    modal,
    chips,
    events,
    resolveSession,
    runTimers() { while (timers.length) timers.shift()(); },
  };
}

function pass(label) {
  console.log("PASS " + label);
}

function select(env, text) {
  assert.strictEqual(typeof env.window.useSmartReply, "function",
    "the chip wrapper exposes window.useSmartReply");
  env.window.useSmartReply(text);
}

async function main() {
  // 1. The minimal handoff named in the issue: compose + the chip wrapper, with
  //    no Smart Reply module. It must not be a silent no-op and must insert one
  //    copy, replacing the previous choice on a second click.
  let env = boot(false);
  select(env, "Obrigado, Ana");
  assert.strictEqual(env.body.textContent, "Obrigado, Ana",
    "the wrapper applies the suggestion without the Smart Reply module");
  assert.strictEqual(env.modal.open, true, "the wrapper opens Compose");
  select(env, "Obrigado, Ana!");
  assert.strictEqual(env.body.textContent, "Obrigado, Ana!",
    "a second selection replaces the first");
  assert.strictEqual(env.body.textContent.split("Obrigado").length - 1, 1,
    "the chosen text is inserted exactly once");
  assert.strictEqual(env.modal.showModalCalls, 1,
    "the second selection reuses the open composer");
  pass("wrapper-only handoff inserts once and keeps the second selection");

  // 2. Real modules: the shipped chip path binds the reply envelope and applies
  //    the text once while the account promise is still pending.
  env = boot();
  env.window.loadSmartReplies("A");
  await flush(12);
  const source = env.chips.innerHTML.match(
    /onclick="useSmartReply\('Tuesday works', '([^']+)'\)"/);
  assert(source, "the rendered chip carries its source message: " + env.chips.innerHTML);
  env.window.useSmartReply("Tuesday works", source[1]);
  assert.strictEqual(env.body.textContent, "Tuesday works",
    "the shipped chip path fills the composer");
  assert.strictEqual(env.body.getAttribute("contenteditable"), "true",
    "the applied suggestion stays editable");
  assert.strictEqual(env.body.textContent.split("Tuesday works").length - 1, 1,
    "the suggestion is inserted exactly once");
  assert.strictEqual(env.doc._ids["compose-to"].value, "ana@example.invalid",
    "the reply is addressed to the sender");
  assert.strictEqual(env.doc._ids["compose-subject"].value, "Meeting",
    "the subject is bound to the source message");
  assert.strictEqual(env.doc._ids["compose-in-reply-to"].value, "msg-42",
    "the thread reference is restored");
  pass("the real chip path applies the suggestion once with the envelope");

  // 3. Delayed account loading must not empty or duplicate the chosen text.
  env.resolveSession(true);
  await flush(30);
  assert.strictEqual(env.body.textContent, "Tuesday works",
    "account loading does not clear the selection");
  assert.strictEqual(env.body.textContent.split("Tuesday works").length - 1, 1,
    "account loading does not duplicate the selection");
  assert.strictEqual(env.modal.showModalCalls, 1,
    "account loading does not reopen the composer");
  pass("delayed account loading keeps exactly one suggestion");

  // 4. A second selection replaces it in the already-bound composer without a
  //    reset, so To/Cc, tracking and attachments are preserved.
  env.window.useSmartReply("Thursday works", source[1]);
  assert.strictEqual(env.body.textContent, "Thursday works",
    "the second selection replaces the first");
  assert.strictEqual(env.body.textContent.split("works").length - 1, 1,
    "the second selection is also inserted exactly once");
  assert.strictEqual(env.modal.showModalCalls, 1,
    "the second selection does not re-run the composer reset");
  assert.strictEqual(env.doc._ids["compose-to"].value, "ana@example.invalid",
    "the second selection keeps the recipient");
  assert.strictEqual(env.events.filter(function (name) {
    return name === "body:input";
  }).length, 2, "each selection notifies draft persistence once");
  env.runTimers();
  assert.strictEqual(env.body.textContent, "Thursday works",
    "the delayed draft restore does not overwrite the second selection");
  pass("the second selection is applied in place exactly once");

  // 4b. The no-source call form used by the issue repro still fills the open
  //     composer once, without another reset.
  env.window.GBMailSmartReply.use("Obrigado, Ana");
  assert.strictEqual(env.body.textContent, "Obrigado, Ana",
    "direct use() applies a source-less suggestion");
  assert.strictEqual(env.body.textContent.split("Obrigado").length - 1, 1,
    "the source-less suggestion is inserted exactly once");
  assert.strictEqual(env.modal.showModalCalls, 1,
    "direct use() reuses the open composer");
  pass("source-less use() inserts once in the open composer");

  // 5. A later New message still resets, so the old choice cannot leak.
  env.modal.close();
  env.window.openCompose();
  assert.strictEqual(env.body.textContent, "", "a fresh compose starts empty");
  assert.strictEqual(env.doc._ids["compose-subject"].value, "", "the subject is reset");
  env.runTimers();
  assert.strictEqual(env.body.textContent, STALE_DRAFT,
    "only the existing draft store may fill a fresh empty composer");
  pass("a new message still resets the composer");

  console.log("issue_3838_mail_smart_reply_selection_offline: PASS");
}

main().catch(function (error) {
  console.error("FAIL " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
