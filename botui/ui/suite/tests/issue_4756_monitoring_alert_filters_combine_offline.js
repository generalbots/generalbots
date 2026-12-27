#!/usr/bin/env node
"use strict";
/* #4756 — alert text search and severity/status filters should compose. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "../monitoring/alerts.js"), "utf8");
const start = source.indexOf("let alertSearchQuery = '';");
const end = source.indexOf("\nfunction filterRules()", start);
assert.ok(start >= 0 && end > start, "alert filters remain available");

const items = [
  { classList: { contains: (name) => name === "critical" }, dataset: { status: "active" }, textContent: "Disk full", style: {} },
  { classList: { contains: (name) => name === "warning" }, dataset: { status: "active" }, textContent: "Disk full warning", style: {} },
  { classList: { contains: (name) => name === "critical" }, dataset: { status: "resolved" }, textContent: "Disk full resolved", style: {} }
];
const controls = {
  "severity-filter": { value: "critical" },
  "status-filter": { value: "active" }
};
const context = {
  document: {
    getElementById(id) { return controls[id]; },
    querySelectorAll() { return items; }
  }
};
vm.runInNewContext(source.slice(start, end) + "\nthis.filterAlerts = filterAlerts; this.searchAlerts = searchAlerts;", context);

context.searchAlerts("Disk FULL");
assert.deepEqual(items.map((item) => item.style.display), ["", "none", "none"]);
context.searchAlerts("");
assert.deepEqual(items.map((item) => item.style.display), ["", "none", "none"]);
controls["severity-filter"].value = "all";
context.filterAlerts();
assert.deepEqual(items.map((item) => item.style.display), ["", "", "none"]);

console.log("issue 4756 Monitoring alert filters combine: PASS");
