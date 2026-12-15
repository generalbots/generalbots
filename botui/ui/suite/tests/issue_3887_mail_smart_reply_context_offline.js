#!/usr/bin/env node
"use strict";

/*
 * #3887 — choosing a Smart Reply suggestion kept the text but opened an
 * unaddressed composer outside the original thread. Ordinary Reply and a
 * suggested reply must bind the same account, To, Subject and In-Reply-To.
 *
 * Boots the shipped compose, smart-reply, shared reply and delegated action
 * modules in a tiny DOM with a mocked account/send transport. No server,
 * browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3887_mail_smart_reply_context_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;

function check(cond, label) {
  assert.ok(cond, label);
  passed += 1;
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 14); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

function escapeHtml(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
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
    this._text = "";
    this._html = "";
    this._listeners = {};
    this.checked = false;
    this.disabled = false;
  }
  set textContent(v) {
    this._text = String(v == null ? "" : v);
    this._html = escapeHtml(this._text);
    this.children = [];
  }
  get textContent() { return this._text; }
  set innerHTML(v) {
    this._html = String(v == null ? "" : v);
    this._text = this._html.replace(/<[^>]*>/g, "");
    this.children = [];
  }
  get innerHTML() { return this._html; }
  get firstChild() { return this.children[0] || null; }
  setAttribute(name, value) {
    this.attrs[name] = String(value);
    if (name === "id") { this.id = String(value); if (this.ownerDocument) this.ownerDocument._ids[this.id] = this; }
    if (name === "class") this.className = String(value);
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
    return true;
  }
  focus() { this.focused = true; if (this.ownerDocument) this.ownerDocument.activeElement = this; }
  closest(selector) {
    let node = this;
    while (node) {
      if (selector.indexOf("#mail-content") !== -1 && selector.indexOf("data-reply-from") !== -1) {
        if (node.getAttribute && node.getAttribute("data-reply-from") !== null &&
            !(node.getAttribute("data-forward-from") !== null)) return node;
      } else if (selector === ".mail-content-view" && String(node.className || "").indexOf("mail-content-view") !== -1) {
        return node;
      } else if (selector === ".cc-bcc" && String(node.className || "").indexOf("cc-bcc") !== -1) {
        return node;
      }
      node = node.parentNode;
    }
    return null;
  }
  querySelector(selector) {
    if (selector === "h2") return this._find((n) => n.tagName === "H2");
    if (selector === ".mail-body") return this._find((n) => String(n.className).indexOf("mail-body") !== -1);
    if (selector === ".thread-from") return this._find((n) => String(n.className).indexOf("thread-from") !== -1);
    if (selector.indexOf("data-reply-from") !== -1) {
      return this._find((n) => n.getAttribute && n.getAttribute("data-reply-from") !== null);
    }
    return null;
  }
  querySelectorAll() { return []; }
  _find(pred) {
    for (const child of this.children) {
      if (pred(child)) return child;
      const nested = child._find(pred);
      if (nested) return nested;
    }
    return null;
  }
}

function viewFixture(doc, options) {
  const cfg = options || {};
  const view = new El("div", doc);
  view.className = "mail-content-view";
  view.setAttribute("data-email-id", cfg.id || "A");
  const heading = new El("h2", doc);
  heading.textContent = cfg.subject || "Meeting";
  const body = new El("div", doc);
  body.className = "mail-body";
  body.textContent = cfg.body || "Can we meet Tuesday at 10?";
  const from = new El("span", doc);
  from.className = "thread-from";
  from.textContent = cfg.senderName || "Ana";
  const button = new El("button", doc);
  button.setAttribute("data-reply-from", cfg.from || "ana@example.invalid");
  button.setAttribute("data-reply-subject", cfg.subject || "Meeting");
  button.setAttribute("data-in-reply-to", cfg.inReplyTo || "msg-42");
  view.appendChild(heading);
  view.appendChild(from);
  view.appendChild(body);
  view.appendChild(button);
  doc.body.appendChild(view);
  return { view, heading, body, from, button };
}

function boot(options) {
  const cfg = options || {};
  const state = {
    requests: [],
    sendPayloads: [],
    replyResponse: { suggestions: ["Tuesday works"] },
    deferredReply: !!cfg.deferredReply,
    pendingReply: null,
  };
  const doc = {
    readyState: "complete",
    _ids: {},
    _listeners: {},
    activeElement: null,
    body: null,
    documentElement: null,
    createElement(tag) { return new El(tag, doc); },
    getElementById(id) { return doc._ids[id] || null; },
    addEventListener(type, handler) {
      (doc._listeners[type] = doc._listeners[type] || []).push(handler);
    },
    dispatchEvent(event) {
      (doc._listeners[event.type] || []).slice().forEach((handler) => handler(event));
      return true;
    },
    querySelector(selector) {
      if (selector === "#mail-content .mail-content-view" || selector === ".mail-content-view") {
        return state.currentView || null;
      }
      if (selector === "#compose-form .cc-bcc") return doc._ids["cc-row"] || null;
      if (selector === '#compose-form input[name="cc"]') return doc._ids["compose-cc"] || null;
      if (selector === '#compose-form [type="submit"]') return doc._ids["compose-submit"] || null;
      if (selector.indexOf("data-email-id") !== -1) return state.currentView || null;
      return null;
    },
    querySelectorAll() { return []; },
  };
  doc.body = new El("body", doc);
  doc.documentElement = new El("html", doc);

  const form = new El("form", doc);
  form.id = "compose-form";
  doc.body.appendChild(form);
  doc._ids["compose-form"] = form;
  const modal = new El("dialog", doc);
  modal.id = "compose-modal";
  modal.open = false;
  modal.showModal = function () { this.open = true; };
  modal.close = function () { this.open = false; };
  doc.body.appendChild(modal);
  doc._ids["compose-modal"] = modal;

  const fields = {};
  [
    ["compose-account", "select"], ["compose-to", "input"], ["compose-cc", "input"],
    ["compose-bcc", "input"], ["compose-subject", "input"], ["compose-in-reply-to", "input"],
    ["compose-body-hidden", "input"],
  ].forEach(([id, tag]) => {
    const el = new El(tag, doc);
    el.id = id;
    form.appendChild(el);
    doc._ids[id] = el;
    fields[id] = el;
  });
  fields["compose-account"].value = "acct-1";
  const body = new El("div", doc);
  body.id = "compose-body";
  body.setAttribute("contenteditable", "true");
  form.appendChild(body);
  doc._ids["compose-body"] = body;
  const status = new El("div", doc);
  status.id = "compose-status";
  status.setAttribute("role", "status");
  status.setAttribute("aria-live", "polite");
  form.appendChild(status);
  doc._ids["compose-status"] = status;

  const sendButton = new El("button", doc);
  sendButton.setAttribute("type", "submit");
  form.appendChild(sendButton);

  const view1 = viewFixture(doc, { id: "A", subject: "Meeting", from: "ana@example.invalid", inReplyTo: "msg-42" });
  const smart = new El("div", doc);
  smart.id = "smart-reply-A";
  smart.className = "smart-reply-chips";
  view1.view.appendChild(smart);
  doc._ids["smart-reply-A"] = smart;
  state.currentView = view1.view;
  state.view1 = view1;
  state.smart = smart;

  const windowObj = {
    document: doc,
    Event: function Event(type, init) { this.type = type; this.bubbles = !!(init && init.bubbles); },
    gbT(key, fallback, params) {
      const translations = {
        "mail-smart-reply-stale": "A mensagem mudou. Escolha uma resposta novamente.",
        "mail-smart-reply-ready": "Resposta para { $name } pronta para revisar",
        "mail-smart-reply-templates": "Reply templates",
        "mail-smart-reply-title": "Smart replies",
      };
      let text = translations[key] || (fallback === undefined ? key : String(fallback));
      Object.keys(params || {}).forEach((name) => {
        text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
      });
      return text;
    },
    MailAccounts: [{ id: "acct-1", email: "me@example.test", is_primary: true }],
    showNotification() {},
  };
  windowObj.window = windowObj;
  windowObj.fetch = (url, init) => {
    const rec = { url: String(url), options: init || {}, body: init && init.body ? JSON.parse(init.body) : null };
    state.requests.push(rec);
    if (state.deferredReply) {
      return new Promise((resolve) => {
        state.pendingReply = () => resolve({
          ok: true, status: 200, json: () => Promise.resolve(state.replyResponse),
        });
      });
    }
    return Promise.resolve({
      ok: true, status: 200, json: () => Promise.resolve(state.replyResponse),
    });
  };

  const sendCalls = [];
  const mailFetch = (url, init) => {
    if (String(url) === "/api/email/accounts") {
      return Promise.resolve({
        ok: true,
        json: () => Promise.resolve({ data: [{ id: "acct-1", email: "me@example.test", is_primary: true }] }),
      });
    }
    if (String(url) === "/api/email/send") {
      const payload = init && init.body ? JSON.parse(init.body) : {};
      sendCalls.push(payload);
      return Promise.resolve({ ok: true, text: () => Promise.resolve("") });
    }
    return Promise.resolve({ ok: true, json: () => Promise.resolve({}) });
  };

  const sandbox = {
    window: windowObj,
    document: doc,
    fetch: (...args) => windowObj.fetch(...args),
    Event: windowObj.Event,
    CustomEvent: windowObj.Event,
    console: console,
    Promise, JSON, String, Number, Object, Array, Date, RegExp, Math,
    setTimeout: (fn) => { fn(); return 1; },
    clearTimeout() {},
    gbT: windowObj.gbT,
    initFolderHandlers: () => {},
    handleCheckboxChange: () => {},
    mailSessionReady: () => Promise.resolve(true),
    mailHasSession: () => true,
    mailFetch: mailFetch,
    mailAuthHeaders: () => ({}),
    mailSuiteToken: () => "",
    mailAccessToken: () => "",
    mailT: windowObj.gbT,
    refreshMailList: () => {},
    showNotification: () => {},
    htmx: undefined,
    atob: (v) => Buffer.from(v, "base64").toString("binary"),
    escape: global.escape,
  };
  sandbox.window.fetch = windowObj.fetch;
  vm.createContext(sandbox);
  const files = [
    "botui/ui/suite/mail/modules/01_compose.js",
    "botui/ui/suite/mail/modules/05a_smart_reply.js",
    "botui/ui/suite/mail/modules/05b_mail_reply.js",
    "botui/ui/suite/mail/modules/05_init_extras.js",
  ];
  files.forEach((file) => vm.runInContext(read(file), sandbox, { filename: path.basename(file) }));
  windowObj.openCompose = sandbox.openCompose;

  return {
    sandbox, window: windowObj, doc, state, body, status, form,
    fields, view1, smart, sendCalls,
    addView(opts) {
      const fixture = viewFixture(doc, opts);
      doc._ids["smart-reply-" + opts.id] = (() => {
        const el = new El("div", doc);
        el.id = "smart-reply-" + opts.id;
        fixture.view.appendChild(el);
        return el;
      })();
      return fixture;
    },
    clickReply(button) {
      doc.dispatchEvent({ type: "click", target: button, preventDefault() {}, stopPropagation() {} });
    },
    submit() {
      doc.dispatchEvent({
        type: "submit", target: form, preventDefault() {}, stopPropagation() {},
      });
    },
  };
}

function resetFields(env) {
  Object.keys(env.fields).forEach((id) => { env.fields[id].value = ""; });
  env.fields["compose-account"].value = "acct-1";
  env.body.textContent = "";
  env.body.innerHTML = "";
  env.status.textContent = "";
  if (env.sandbox.GBRecipientChips) env.sandbox.GBRecipientChips.reset();
}

function chipSourceId(html) {
  const match = html.match(/onclick="useSmartReply\('Tuesday works', '([^']+)'\)"/);
  return match ? match[1] : "";
}

async function main() {
  // 1. Ordinary Reply and a generated Smart Reply bind identical envelope fields.
  let env = boot();
  env.clickReply(env.view1.button);
  await flush();
  const ordinary = {
    account: env.fields["compose-account"].value,
    to: env.fields["compose-to"].value,
    subject: env.fields["compose-subject"].value,
    inReplyTo: env.fields["compose-in-reply-to"].value,
  };
  check(ordinary.account === "acct-1", "ordinary Reply selects the sending account");
  check(ordinary.to === "ana@example.invalid", "ordinary Reply addresses the sender");
  check(ordinary.subject === "Meeting", "ordinary Reply keeps the subject");
  check(ordinary.inReplyTo === "msg-42", "ordinary Reply keeps the original Message-ID");
  env.sendCalls.length = 0;
  env.submit();
  await flush();
  const ordinaryPayload = env.sendCalls[0];
  check(ordinaryPayload && ordinaryPayload.account_id === "acct-1" &&
    ordinaryPayload.to === "ana@example.invalid" && ordinaryPayload.subject === "Meeting" &&
    ordinaryPayload.in_reply_to === "msg-42", "the ordinary reply submit payload carries the envelope");

  env = boot();
  env.window.loadSmartReplies("A");
  await flush();
  const sourceId = chipSourceId(env.smart.innerHTML);
  check(!!sourceId, "the rendered suggestion captures its source message");
  env.window.useSmartReply("Tuesday works", sourceId);
  await flush();
  const suggested = {
    account: env.fields["compose-account"].value,
    to: env.fields["compose-to"].value,
    subject: env.fields["compose-subject"].value,
    inReplyTo: env.fields["compose-in-reply-to"].value,
  };
  check(suggested.account === ordinary.account, "the suggestion uses the same account as Reply");
  check(suggested.to === ordinary.to, "the suggestion addresses the same sender as Reply");
  check(suggested.subject === ordinary.subject, "the suggestion keeps the same subject as Reply");
  check(suggested.inReplyTo === ordinary.inReplyTo, "the suggestion keeps the same thread metadata as Reply");
  check(env.body.textContent === "Tuesday works", "the suggestion text is placed in the editor");
  check(env.status.textContent === "Resposta para Ana pronta para revisar",
    "the ready announcement names the bound recipient");
  check(env.sendCalls.length === 0, "choosing a suggestion never sends automatically");
  env.submit();
  await flush();
  const suggestedPayload = env.sendCalls[0];
  check(suggestedPayload && suggestedPayload.account_id === ordinaryPayload.account_id &&
    suggestedPayload.to === ordinaryPayload.to && suggestedPayload.subject === ordinaryPayload.subject &&
    suggestedPayload.in_reply_to === ordinaryPayload.in_reply_to,
    "the suggested reply submit payload matches Reply's envelope");
  check(String(suggestedPayload.body).indexOf("Tuesday works") !== -1,
    "the submitted suggested reply includes the chosen text");

  // 2. Local templates bind the same context when the model is unavailable.
  env = boot();
  env.state.replyResponse = { suggestions: [] };
  env.window.fetch = (url, init) => {
    env.state.requests.push({ url: String(url), options: init || {} });
    return Promise.resolve({ ok: false, status: 503, json: () => Promise.resolve({}) });
  };
  env.window.loadSmartReplies("A");
  await flush();
  const fallbackIdMatch = env.smart.innerHTML.match(/onclick="useSmartReply\('The proposed time works for me\.', '([^']+)'\)"/);
  const fallbackId = fallbackIdMatch ? fallbackIdMatch[1] : "";
  check(env.smart.innerHTML.indexOf("Reply templates") !== -1, "local templates are rendered as fallback");
  check(!!fallbackId, "a local template captures its source message too");
  env.window.useSmartReply("The proposed time works for me.", fallbackId);
  await flush();
  check(env.fields["compose-to"].value === "ana@example.invalid" &&
    env.fields["compose-subject"].value === "Meeting" &&
    env.fields["compose-in-reply-to"].value === "msg-42",
    "a local template binds the same sender, subject and thread");
  check(env.body.textContent === "The proposed time works for me.",
    "the local template fills the editor");

  // 3. Changing the open message while suggestions load keeps the draft and
  //    makes the old chip stale with the localized message.
  env = boot({ deferredReply: true });
  env.window.loadSmartReplies("A");
  const other = env.addView({ id: "B", subject: "Other", from: "bob@example.invalid", inReplyTo: "msg-99" });
  env.state.currentView = other.view;
  env.fields["compose-to"].value = "draft@example.invalid";
  env.fields["compose-subject"].value = "Draft subject";
  env.body.textContent = "Keep my draft";
  env.state.pendingReply();
  await flush();
  const staleId = chipSourceId(env.smart.innerHTML);
  check(!!staleId, "the loaded suggestion still references its original message");
  env.window.useSmartReply("Tuesday works", staleId);
  await flush();
  check(env.smart.innerHTML.indexOf("A mensagem mudou. Escolha uma resposta novamente.") !== -1,
    "the stale chip explains that the message changed");
  check(env.body.textContent === "Keep my draft", "the stale chip keeps the current draft body");
  check(env.fields["compose-to"].value === "draft@example.invalid" &&
    env.fields["compose-subject"].value === "Draft subject",
    "the stale chip leaves the draft envelope untouched");
  check(env.status.textContent === "", "no ready announcement is made for a stale chip");

  // 4. Changing the message body in place also invalidates the chip.
  env = boot();
  env.window.loadSmartReplies("A");
  await flush();
  const sameViewId = chipSourceId(env.smart.innerHTML);
  env.view1.body.textContent = "The meeting moved to Wednesday.";
  resetFields(env);
  env.body.textContent = "Existing draft";
  env.window.useSmartReply("Tuesday works", sameViewId);
  await flush();
  check(env.smart.innerHTML.indexOf("A mensagem mudou. Escolha uma resposta novamente.") !== -1,
    "a body change invalidates the chip");
  check(env.body.textContent === "Existing draft", "the draft is kept after an in-place change");

  console.log("issue_3887_mail_smart_reply_context: " + passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
