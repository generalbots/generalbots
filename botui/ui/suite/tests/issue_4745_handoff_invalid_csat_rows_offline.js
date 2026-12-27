#!/usr/bin/env node
"use strict";
/* #4745 — CSAT summaries and rows use only valid 1–5 ratings. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/handoff/modules/04_analytics_channels.js"), "utf8");
const nodes = new Map();
const document = { getElementById(id) { if (!nodes.has(id)) nodes.set(id, { innerHTML: "" }); return nodes.get(id); } };
const app = {
  state: { csat: [
    { rating: "5", comment: "Great" }, { rating: 3, comment: "Fine" },
    { rating: "bad", comment: "Invalid" }, { rating: 6, comment: "Out of range" },
    { rating: 0, comment: "No rating" }, { rating: null, comment: "Missing" },
  ] },
  t: (_key, fallback, params = {}) => Object.keys(params).reduce((text, key) => text.replaceAll('{' + key + '}', String(params[key])), fallback),
  esc: value => String(value == null ? "" : value).replace(/[&<>"']/g, char => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[char]),
  fmtTime: value => String(value),
};
const window = { HandoffApp: app };
vm.runInNewContext(source, { window, document, Number, Object, Array });
app.renderCSAT();
app.renderCsatTable();
assert.match(nodes.get("csat-grid").innerHTML, /4\.0/);
assert.match(nodes.get("csat-grid").innerHTML, /2 ratings/);
assert.doesNotMatch(nodes.get("csat-grid").innerHTML, /NaN/);
assert.match(nodes.get("csat-body").innerHTML, /Great/);
assert.match(nodes.get("csat-body").innerHTML, /Fine/);
assert.doesNotMatch(nodes.get("csat-body").innerHTML, /Invalid|Out of range|No rating|Missing/);
console.log("issue 4745 handoff invalid CSAT rows: PASS");
