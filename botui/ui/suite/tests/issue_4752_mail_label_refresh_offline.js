#!/usr/bin/env node
"use strict";
/* #4752 — creating a label uses a localized toast and refreshes the list immediately. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

let modalClosed = 0;
let notified = null;
let ajaxCall = null;
let listReloaded = 0;
const fields = {
  "new-label-name": { value: "UAT4752Label" },
  "new-label-color": { value: "#22c55e" },
  "labels-modal": { close() { modalClosed += 1; } },
  "labels-list": {},
  "rules-list": {},
};
const window = {
  gbT(key, fallback) {
    return ({
      "mail-label-created": "Marcador criado",
      "mail-rule-deleted": "Regra excluída",
      "mail-rule-delete-failed": "Não foi possível excluir a regra. Tente novamente.",
      "mail-rule-delete-confirm": "Excluir esta regra?",
      "action-delete": "Excluir",
    })[key] || fallback;
  },
  showNotification(message, kind) { notified = { message, kind }; },
  htmx: {
    ajax(method, url, options) { ajaxCall = { method, url, options }; },
  },
  GBModal: {
    confirm(message, title, callback) { callback(); },
  },
};
const document = {
  body: { addEventListener() {}, removeEventListener() {} },
  getElementById(id) { return fields[id] || null; },
  addEventListener() {},
};
function mailAuthHeaders(token) { return { "Content-Type": "application/json", Authorization: "Bearer " + token }; }
function mailSuiteToken() { return "token"; }
function refreshMailList() { listReloaded += 1; }
function fetch(url, options) {
  return Promise.resolve({
    ok: true,
    status: 200,
    json() { return Promise.resolve({ success: true, name: "UAT4752Label" }); },
  });
}
const context = {
  window, document, fetch, mailAuthHeaders, mailSuiteToken, refreshMailList,
  String, Array, Object, Promise, console, encodedURIComponent: encodeURIComponent,
  encodeURIComponent, setTimeout,
};
vm.runInNewContext(
  fs.readFileSync(path.join(__dirname, "../mail/modules/03_bulk_actions.js"), "utf8"),
  context
);
vm.runInNewContext(
  fs.readFileSync(path.join(__dirname, "../mail/modules/03b_rule_delete.js"), "utf8"),
  context
);

(async () => {
  context.saveLabel();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(modalClosed, 1, "label modal closes after save");
  assert.deepEqual(notified, { message: "Marcador criado", kind: "success" });
  assert.equal(ajaxCall.url, "/api/ui/email/labels", "labels fragment refreshes immediately");
  assert.equal(ajaxCall.method, "GET");
  assert.equal(ajaxCall.options.target, "#labels-list");
  assert.equal(listReloaded, 1, "mail list refreshes for the new label count");

  notified = null;
  ajaxCall = null;
  let sent = null;
  const realFetch = context.fetch;
  context.fetch = function (url, options) {
    sent = { url, options };
    return Promise.resolve({
      ok: true,
      status: 200,
      json() { return Promise.resolve({ success: true, id: "rule-1" }); },
    });
  };
  context.window.deleteRule("rule-1");
  await new Promise((resolve) => setTimeout(resolve, 0));
  context.fetch = realFetch;
  assert.equal(sent.url, "/api/email/rules/rule-1");
  assert.equal(sent.options.method, "DELETE");
  assert.deepEqual(notified, { message: "Regra excluída", kind: "success" });
  assert.equal(ajaxCall.url, "/api/ui/email/rules", "rules fragment refreshes after delete");
  console.log("issue 4752 mail label refresh and rule delete: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
