#!/usr/bin/env node
"use strict";

/* #4779 — AutoTask rows remain visible when the shared date formatter is not
 * loaded by the standalone Tasks page. Run with node from the repository root. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const source = fs.readFileSync(path.resolve(__dirname, "../tasks/tasks-autotask-api.js"), "utf8");

async function load(rows, formatter) {
  const list = { isConnected: true, innerHTML: "", querySelectorAll() { return []; } };
  const document = {
    readyState: "complete",
    addEventListener() {},
    getElementById(id) { return id === "autotask-items-list" ? list : null; },
    createElement() {
      return {
        set textContent(value) { this.value = String(value); },
        get innerHTML() {
          return this.value.replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/\"/g, "&quot;").replace(/'/g, "&#39;");
        },
      };
    },
  };
  const window = {};
  if (formatter) window.gbFormatDateTime = formatter;
  const context = {
    window,
    document,
    fetch: async () => ({ ok: true, json: async () => rows }),
    Date,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    console,
  };
  vm.runInNewContext(source, context, { filename: "tasks-autotask-api.js" });
  await new Promise((resolve) => setImmediate(resolve));
  return list.innerHTML;
}

(async function main() {
  const withoutFormatter = await load([
    { id: "run-1", title: "Nightly summary", status: "pending", created_at: "2026-12-27T12:00:00Z" },
  ]);
  assert.match(withoutFormatter, /Nightly summary/);
  assert.match(withoutFormatter, /pending/);
  assert.doesNotMatch(withoutFormatter, /Could not load AutoTask items/);

  const invalidDate = await load([
    { id: "run-2", title: "Malformed date", status: "pending", created_at: "not-a-date" },
  ]);
  assert.match(invalidDate, /Malformed date/);
  assert.doesNotMatch(invalidDate, /Invalid Date/);

  const sharedFormatter = await load([
    { id: "run-3", title: "Formatted date", status: "pending", created_at: "2026-12-27T12:00:00Z" },
  ], () => "localized date");
  assert.match(sharedFormatter, /localized date/);
  console.log("issue 4779 AutoTask list date fallback: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
