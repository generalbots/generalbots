#!/usr/bin/env node
"use strict";
/* #4749 — failed decision-history reads must not masquerade as an empty history. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "../kyc/kyc-review.js"), "utf8");
const start = source.indexOf("    async function loadHistory(id) {");
const end = source.indexOf("\n    function render(verifications, options) {", start);
assert.ok(start >= 0 && end > start, "loadHistory remains available");

let response;
const host = { innerHTML: "" };
const context = {
  document: { querySelector() { return host; } },
  window: { _kyc: { apiCall() { return response; } } },
  encodeURIComponent,
  esc(value) { return String(value); },
  formatDate(value) { return String(value || ""); },
  t(key, fallback) { return fallback; }
};
vm.runInNewContext(source.slice(start, end) + "\nthis.loadHistory = loadHistory;", context);

(async function () {
  response = Promise.resolve([]);
  await context.loadHistory("case-1");
  assert.match(host.innerHTML, /No decisions recorded/);
  assert.doesNotMatch(host.innerHTML, /Could not load/);

  for (const failed of [null, { error: "unavailable" }]) {
    response = Promise.resolve(failed);
    await context.loadHistory("case-1");
    assert.match(host.innerHTML, /Could not load decision history/);
    assert.doesNotMatch(host.innerHTML, /No decisions recorded/);
  }

  response = Promise.resolve([{ from_status: "pending", to_status: "approved" }]);
  await context.loadHistory("case-1");
  assert.match(host.innerHTML, /pending → approved/);

  response = Promise.reject(new Error("offline"));
  await context.loadHistory("case-1");
  assert.match(host.innerHTML, /Could not load decision history/);
  assert.match(host.innerHTML, /role="status"/);
  assert.doesNotMatch(host.innerHTML, /No decisions recorded/);
  console.log("issue 4749 KYC history load failure: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
