#!/usr/bin/env node
"use strict";
/* #4743 — legacy or unknown status values must resolve to a safe canonical badge. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const window = {};
const translate = (_key, fallback) => fallback;
vm.runInNewContext(read("botui/ui/suite/fraud/fraud-tables.js"), {
  window,
  escapeHtml: (value) => String(value).replace(/[&<>"']/g, (ch) => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
  }[ch])),
  gbFormatCurrency: (value) => String(value),
  gbFormatDateTime: () => "date",
});
const tables = window.GBFraudTables(translate);
function badge(status) {
  return tables.transactions([{ id: "tx", amount: 1, timestamp: "2026-01-01", status }]);
}
assert.match(badge("APROVADO"), /status-badge approved">Approved<\/span>/,
  "case and Portuguese approved aliases use the canonical label");
assert.match(badge("REVISAO"), /status-badge review">Review<\/span>/,
  "legacy review alias uses canonical review wording");
assert.match(badge("BLOQUEADO"), /status-badge blocked">Blocked<\/span>/,
  "legacy blocked alias uses canonical blocked wording");
assert.match(badge("unrecognized"), /status-badge review">Review<\/span>/,
  "unknown status fails safely to review");
assert.doesNotMatch(badge("<img src=x onerror=alert(1)>"), /<img/,
  "untrusted status is not rendered as markup");
if (fs.existsSync(path.join(root, "botbook/src/07-user-interface/apps/fraud.md"))) {
  assert.match(read("botbook/src/07-user-interface/apps/fraud.md"),
    /Unknown status values display \*\*Review\*\*/);
}
console.log("issue 4743 Fraud status badges: PASS");
