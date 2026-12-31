#!/usr/bin/env node
"use strict";

/* #4756 — fixture markers are labeled as examples, not live measurements. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../../..");
function read(relative) { return fs.readFileSync(path.join(ROOT, relative), "utf8"); }

class Node {
  constructor(tag) { this.tag = tag; this.children = []; this.attrs = {}; this.className = ""; this.textContent = ""; this.parentNode = null; }
  appendChild(child) { child.parentNode = this; this.children.push(child); return child; }
  setAttribute(name, value) { this.attrs[name] = String(value); }
  set textContent(value) { this._textContent = String(value); this.children = []; }
  get textContent() { return this._textContent || ""; }
}
const section = { querySelectorAll() { return []; } };
const list = new Node("ol");
list.parentNode = section;
const panel = { querySelector(selector) { return selector === "[data-drilldown-markers]" ? list : null; } };
const context = {
  window: { gbT(_key, fallback) { return fallback; } },
  document: { createElement(tag) { return new Node(tag); } },
};
vm.runInNewContext(read("botui/ui/suite/monitoring/live-drilldown-markers.js"), context);

context.window.GBDrilldownMarkers.render(panel, {
  markers: [{ source: "monitoring fixture", kind: "slo", value: "99.8%", status: "at-risk", at: "2026-12-20T09:00:00Z" }],
});
assert.equal(list.children[0].className, "telemetry-drilldown-fixture-note");
assert.match(list.children[0].textContent, /not live measurements/i);
assert.equal(list.children.length, 2, "the fixture marker remains visible beneath its note");

context.window.GBDrilldownMarkers.render(panel, {
  markers: [{ source: "collector", kind: "slo", value: "99.9%", status: "ok", at: "2026-12-30T09:00:00Z" }],
});
assert.equal(list.children.length, 1, "collector markers do not get the fixture label");
assert.notEqual(list.children[0].className, "telemetry-drilldown-fixture-note");

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const source = read(`botlib/locales/${locale}/monitoring.ftl`);
  assert.match(source, /^monitoring-tile-marker-fixture-note\s*=/m, `${locale} has the fixture note`);
}
const book = read("botbook/src/07-user-interface/apps/monitoring.md");
assert.match(book, /deterministic examples, not live measurements/);
assert.match(book, /firing and resolved timeline\s+entries/);
assert.match(book, /snapshot metadata without an image/);
console.log("issue 4756 Monitoring markers offline: PASS");
