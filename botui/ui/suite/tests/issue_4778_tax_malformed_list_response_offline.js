#!/usr/bin/env node
"use strict";
/* #4778 — malformed successful list payloads must not crash a Tax table render. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "../tax/tax.js"), "utf8");
const start = source.indexOf("async function fetchData(endpoint) {");
const end = source.indexOf("\nlet invoiceLoad", start);
assert.ok(start >= 0 && end > start, "fetchData remains available");

let response;
const context = {
  fetch: async () => response,
  console: { error() {} }
};
vm.runInNewContext("const API_BASE = '/api/tax';\n" + source.slice(start, end) +
  "\nthis.fetchData = fetchData;", context);

(async function () {
  response = { ok: true, json: async () => [{ number: "1" }] };
  assert.deepEqual(await context.fetchData("nfe"), [{ number: "1" }]);

  response = { ok: true, json: async () => ({ items: [{ number: "2" }] }) };
  assert.deepEqual(await context.fetchData("nfe"), [{ number: "2" }]);

  response = { ok: true, json: async () => [{ number: "1" }, null] };
  assert.equal(await context.fetchData("nfe"), null);
  response = { ok: true, json: async () => ({ items: "not-a-list" }) };
  assert.equal(await context.fetchData("nfe"), null);
  console.log("issue 4778 Tax malformed list response: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
