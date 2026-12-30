#!/usr/bin/env node
"use strict";
/* #4752 wave4 — offline Node contracts for visible bulk selection, count,
 * action enablement, bulk delete, and the API 404/default/primary fixes. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const has = (source, token, label) => assert.ok(source.includes(token), label);

const css = read("botui/ui/suite/mail/mail/08_mail_list_viewer.css");
has(css, "#bulk-actions[hidden]", "hidden bulk bar stays hidden");
has(css, ".mail-item-checkbox", "checkbox has a visible style");

const htmx = read("botserver/crates/botemail/src/handlers/htmx/list_emails_htmx.rs");
has(htmx, "Result<Option<LoadedMessage>, String>", "content lookup returns Option");
has(htmx, "Ok(None) => {\n            return Ok((\n                StatusCode::NOT_FOUND", "missing content returns 404");
has(htmx, "Ok(Ok(0)) => (\n            StatusCode::NOT_FOUND", "second delete returns 404");
const sigRead = read("botserver/crates/botemail/src/handlers/signature_read.rs");
has(sigRead, "load_default_signature(&pool, user_id)", "default signature uses shared loader");
const fixtureSeed = read("botserver/crates/botemail/src/fixture_seed.rs");
has(fixtureSeed, "fixture_is_primary = other_primary.is_none() && oldest_real.is_none()",
  "fixture never demotes a real primary mailbox");
has(fixtureSeed, "Fixture real primary restore failed", "legacy demotion restores real primary");
const accounts = read("botserver/crates/botemail/src/handlers/accounts.rs");
has(accounts, "Failed to restore primary account", "account deactivation restores active primary");

const listeners = {};
const buttons = [{ disabled: true }, { disabled: true }];
const count = { textContent: "" };
const bulkBar = {
  hidden: true,
  style: { display: "none", removeProperty(name) { if (name === "display") this.display = ""; } },
  querySelectorAll(selector) { return selector === "button" ? buttons : []; },
  querySelector(selector) { return selector === ".selected-count" ? count : null; },
};
const body = {
  addEventListener(type, handler) { (listeners[type] = listeners[type] || []).push(handler); },
  removeEventListener() {},
};
const document = {
  readyState: "complete",
  body,
  getElementById(id) { return id === "bulk-actions" ? bulkBar : null; },
  querySelector() { return null; },
  querySelectorAll() { return []; },
  addEventListener() {},
  removeEventListener() {},
};
const fetchCalls = [];
const toasts = [];
let confirmPrompt = null;
const context = vm.createContext({
  window: {
    GBMailBoot: { start() {} },
    GBModal: { confirm(message, title, callback) { confirmPrompt = message; callback(); } },
    showNotification(message, kind) { toasts.push({ message, kind }); },
  },
  document, console, Set, Array, Object, Promise, String, JSON, setTimeout, clearTimeout,
  currentFolder: "inbox",
  selectedEmails: new Set(),
  mailAuthHeaders() { return { "Content-Type": "application/json" }; },
  mailSuiteToken() { return ""; },
  fetch(url, options) {
    fetchCalls.push({ url, options, body: JSON.parse(options.body) });
    return Promise.resolve({ json: () => Promise.resolve({ success: true }) });
  },
});
const load = (file) => vm.runInContext(
  fs.readFileSync(path.join(__dirname, "../..", "botui/ui/suite/mail/modules", file), "utf8"),
  context);
load("02_panels_compose.js");
load("04_search_accounts.js");
load("05_init_extras.js");
load("03_bulk_actions.js");

(async () => {
  assert.ok((listeners.change || []).length >= 1, "bulk checkbox change handler is bound");
  /* 05_init_extras binds the checkbox handler; 03_bulk_actions adds the rule
   * switch handler after it, so the checkbox handler is first. */
  const checkboxHandler = listeners.change[0];
  const check = (id, checked) => checkboxHandler({
    target: { classList: { contains: (name) => name === "mail-item-checkbox" },
              checked, dataset: { id } },
  });
  check("mail-1", true);
  assert.equal(context.selectedEmails.size, 1);
  assert.equal(bulkBar.hidden, false);
  assert.equal(buttons.every((button) => !button.disabled), true);
  assert.equal(count.textContent, "1 selected");
  check("mail-2", true);
  assert.equal(context.selectedEmails.size, 2);
  assert.equal(count.textContent, "2 selected");
  context.deleteSelected();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(confirmPrompt, "Delete 2 emails?");
  assert.equal(fetchCalls.length, 1);
  assert.equal(fetchCalls[0].url, "/api/email/bulk/delete");
  assert.deepEqual(fetchCalls[0].body.ids.sort(), ["mail-1", "mail-2"]);
  assert.equal(context.selectedEmails.size, 0);
  assert.equal(bulkBar.hidden, true);
  assert.equal(buttons.every((button) => button.disabled), true);
  assert.equal(count.textContent, "0 selected");
  assert.equal(toasts[0].message, "2 emails deleted");
  console.log("issue 4752 Mail wave4 offline contracts: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
