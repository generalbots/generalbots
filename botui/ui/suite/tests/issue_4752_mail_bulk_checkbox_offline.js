#!/usr/bin/env node
"use strict";
/* #4752 — the delegated bulk-selection handler must bind even when GBMailBoot
 * owns the inbox load, so checking a row updates selectedEmails and the bar. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const listeners = {};
const body = {
  addEventListener(type, handler) {
    if (!listeners[type]) listeners[type] = [];
    listeners[type].push(handler);
  },
  removeEventListener(type, handler) {
    const list = listeners[type] || [];
    const index = list.indexOf(handler);
    if (index >= 0) list.splice(index, 1);
  },
};
const buttons = [{ disabled: true }, { disabled: true }];
const count = { textContent: "" };
const bulkBar = {
  hidden: true,
  style: {
    display: "none",
    removeProperty(name) {
      if (name === "display") this.display = "";
    },
  },
  querySelectorAll(selector) {
    return selector === "button" ? buttons : [];
  },
  querySelector(selector) {
    return selector === ".selected-count" ? count : null;
  },
};
const document = {
  readyState: "complete",
  body,
  getElementById(id) {
    return id === "bulk-actions" ? bulkBar : null;
  },
  querySelector() {
    return null;
  },
  querySelectorAll() {
    return [];
  },
  addEventListener() {},
  removeEventListener() {},
};
let bootStarted = 0;
const window = {
  GBMailBoot: {
    start() {
      bootStarted += 1;
    },
  },
};
const context = vm.createContext({
  window,
  document,
  console,
  Set,
  Array,
  Object,
  Promise,
  String,
  JSON,
  selectedEmails: new Set(),
});
const load = (file) =>
  vm.runInContext(
    fs.readFileSync(path.join(__dirname, "../mail/modules", file), "utf8"),
    context
  );
load("02_panels_compose.js");
load("04_search_accounts.js");
load("05_init_extras.js");

assert.equal(bootStarted, 1, "GBMailBoot owns the inbox startup path");
assert.equal((listeners.change || []).length, 1, "checkbox change handler is bound");

const checkbox = (checked) => ({
  target: {
    classList: { contains: (name) => name === "mail-item-checkbox" },
    checked,
    dataset: { id: "mail-1" },
  },
});
listeners.change[0](checkbox(true));
assert.equal(context.selectedEmails.size, 1, "checking a row selects its id");
assert.ok(context.selectedEmails.has("mail-1"));
assert.equal(bulkBar.hidden, false, "checking a row reveals the bulk bar");
assert.equal(buttons.every((button) => !button.disabled), true, "bulk actions enable");
assert.equal(count.textContent, "1 selected");

listeners.change[0](checkbox(false));
assert.equal(context.selectedEmails.size, 0, "unchecking a row clears the selection");
assert.equal(bulkBar.hidden, true, "empty selection hides the bulk bar");
assert.equal(buttons.every((button) => button.disabled), true, "bulk actions disable");
assert.equal(count.textContent, "0 selected");
console.log("issue 4752 Mail bulk checkbox binding: PASS");
