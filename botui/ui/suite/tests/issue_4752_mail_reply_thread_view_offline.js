#!/usr/bin/env node
"use strict";
/* #4752 — Reply on a rendered thread conversation must recognize .thread-view,
 * prefill the compose modal and keep the clicked message's reply attributes. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function el(tag, className, attrs) {
  const map = Object.assign({}, attrs || {});
  const node = {
    tagName: tag.toUpperCase(),
    className: className || "",
    parentNode: null,
    style: {},
    textContent: "",
    value: "",
    children: [],
    setAttribute(name, value) { map[name] = String(value); },
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(map, name) ? map[name] : null; },
    hasAttribute(name) { return Object.prototype.hasOwnProperty.call(map, name); },
    addEventListener() {},
    querySelector() { return null; },
    focus() {},
    dispatchEvent() {},
  };
  node.classList = {
    contains(name) { return String(node.className).split(/\s+/).includes(name); },
  };
  return node;
}

const content = el("div", "", { id: "mail-content" });
const view = el("div", "thread-view", { "data-thread-id": "thread-1" });
const subject = el("h2");
subject.textContent = "Quarterly report ready";
const body = el("div", "mail-body");
body.textContent = "The summary file is attached.";
const button = el("button", "thread-msg-action", {
  "data-reply-from": "alice@sample.com",
  "data-reply-subject": "Quarterly report ready",
  "data-in-reply-to": "<fixture-quarterly@generalbots.local>",
});
view.appendChild = undefined;
function attach(parent, child) {
  child.parentNode = parent;
  parent.children.push(child);
  if (!parent.querySelector) return;
}
content.children.push(view);
view.parentNode = content;
view.children.push(subject, body, button);
subject.parentNode = view;
body.parentNode = view;
button.parentNode = view;
view.querySelector = function (selector) {
  if (selector === "button[data-reply-from]" || selector === "[data-reply-from]") return button;
  if (selector === "h2") return subject;
  if (selector === ".mail-body") return body;
  return null;
};

const modal = el("dialog", "", { id: "compose-modal" });
modal.open = false;
modal.showModal = function () { modal.open = true; };
const fields = {
  "compose-modal": modal,
  "compose-subject": el("input", "", { id: "compose-subject" }),
  "compose-to": el("input", "", { id: "compose-to" }),
  "compose-in-reply-to": el("input", "", { id: "compose-in-reply-to" }),
  "compose-account": el("select", "", { id: "compose-account" }),
  "compose-status": el("p", "", { id: "compose-status" }),
  "compose-body": el("div", "", { id: "compose-body" }),
};
const chips = {};
const window = {
  MailAccounts: [{ id: "account-1", is_primary: true }],
  GBRecipientChips: {
    setValues(values) { Object.assign(chips, values); },
  },
  openCompose() { modal.open = true; },
  Event: function Event() {},
};
const document = {
  getElementById(id) { return fields[id] || null; },
  querySelector(selector) {
    if (selector === "#mail-content .thread-view" || selector === ".thread-view") return view;
    if (selector === "#mail-content .mail-content-view" || selector === ".mail-content-view") return null;
    if (selector === '#compose-form input[name="cc"]') return null;
    if (selector === "#compose-form .cc-bcc") return null;
    return null;
  },
  createElement(tag) {
    const node = el(tag);
    node.textContent = "";
    return node;
  },
};
vm.runInNewContext(
  fs.readFileSync(path.join(__dirname, "../mail/modules/05b_mail_reply.js"), "utf8"),
  { window, document, String, Array, Object, RegExp }
);

const source = window.GBMailReply.sourceFromButton(button);
assert.ok(source, "thread-view reply button resolves a source");
assert.equal(source.view, view, "view is detected from the thread ancestor");
assert.equal(source.to, "alice@sample.com", "reply recipient is prefilled");
assert.equal(source.subject, "Quarterly report ready", "reply subject is captured");
assert.equal(source.inReplyTo, "<fixture-quarterly@generalbots.local>", "reply thread reference is captured");

const started = window.GBMailReply.beginFromButton(button);
assert.equal(started, true, "beginFromButton reports success");
assert.equal(modal.open, true, "compose modal opens from a thread-view Reply button");
assert.equal(chips.to, "alice@sample.com", "recipient chips are prefilled");
assert.equal(fields["compose-subject"].value, "Quarterly report ready", "subject field is prefilled");
assert.equal(fields["compose-in-reply-to"].value, "<fixture-quarterly@generalbots.local>", "in-reply-to field is prefilled");
console.log("issue 4752 mail reply thread-view: PASS");
