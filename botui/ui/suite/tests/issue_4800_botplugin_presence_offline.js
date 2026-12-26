#!/usr/bin/env node
"use strict";

// #4800: capability-free presence detection, not clipboard/editor UAT.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const root = path.resolve(__dirname, "../../../..");
const read = file => fs.readFileSync(path.join(root, file), "utf8");
const core = read("botplugin/office/00_core.js");
const boot = read("botplugin/office/03_boot.js");

function fixture(url, options = {}) {
  const location = new URL(url);
  const attrs = new Map();
  const markers = new Map();
  const sent = [];
  const listeners = [];
  const document = {
    documentElement: { setAttribute(name, value) { attrs.set(name, value); } },
    head: { appendChild(element) { markers.set(element.id, element); } },
    getElementById(id) { return markers.get(id) || null; },
    createElement(tag) { assert.equal(tag, "meta"); return {}; },
    get activeElement() { throw Error("presence must not inspect document contents"); }
  };
  const context = vm.createContext({ URL, location, document });
  context.window = context;
  context.top = options.inFrame ? {} : context;
  context.postMessage = (data, targetOrigin) => sent.push({ data, targetOrigin });
  context.addEventListener = (type, callback) => {
    assert.equal(type, "message", "presence must not register keyboard or clipboard listeners");
    listeners.push(callback);
  };
  Object.defineProperty(context, "chrome", { get() { throw Error("presence must not access extension data"); } });
  Object.defineProperty(context, "navigator", { get() { throw Error("presence must not access clipboard"); } });
  Object.defineProperty(context, "fetch", { get() { throw Error("presence must not access network"); } });
  vm.runInContext(core, context);
  // Deliberately omit the UI and page globals: detection is required even
  // when the independent office assistant cannot initialize.
  vm.runInContext(boot, context);
  return { location, attrs, markers, sent, listeners, context };
}

const urls = [
  "https://docs.google.com/document/d/example/edit",
  "https://docs.google.com/spreadsheets/d/example/edit",
  "https://docs.google.com/presentation/d/example/edit",
  "https://sheets.google.com/example",
  "https://slides.google.com/example",
  "https://generalbots.org/suite/docs/docs.html",
  "https://suite.generalbots.com/suite/sheet/sheet.html",
  "https://suite.pragmatismo.com.br/suite/slides/slides.html",
  "http://localhost:3000/suite/docs/docs.html",
  "http://127.0.0.1:3000/suite/sheet/sheet.html",
  "http://localhost:3000/suite/slides/slides.html"
];

for (const url of urls) {
  const f = fixture(url);
  assert.equal(f.attrs.get("data-gb-botplugin"), "present", url);
  assert.equal(f.markers.get("gb-botplugin-marker").name, "gb-botplugin");
  assert.equal(f.markers.get("gb-botplugin-marker").content, "present");
  assert.equal(f.sent.length, 1);
  assert.equal(f.listeners.length, 1);
  assert.equal(f.sent[0].targetOrigin, f.location.origin);
  assert.deepEqual(Object.keys(f.sent[0].data).sort(), ["apps", "sources", "type", "version"]);
  assert.equal(f.sent[0].data.type, "GB_BOTPLUGIN_READY");
  // A re-run must not create duplicate listeners or repeat the announcement.
  vm.runInContext(boot, f.context);
  assert.equal(f.sent.length, 1);
  assert.equal(f.listeners.length, 1);

  // Only a well-shaped, same-origin, same-window presence query is accepted.
  const receive = f.listeners[0];
  const source = vm.runInContext("window", f.context);
  receive({ origin: "https://unrelated.example", source, data: { type: "GB_BOTPLUGIN_PING" } });
  receive({ origin: f.location.origin, source: {}, data: { type: "GB_BOTPLUGIN_PING" } });
  for (const data of [null, "GB_BOTPLUGIN_PING", ["GB_BOTPLUGIN_PING"], {},
    { type: "GB_BOTPLUGIN_PING", action: "unsupported" },
    { type: "GB_BOTPLUGIN_READY" }]) {
    receive({ origin: f.location.origin, source, data });
  }
  assert.equal(f.sent.length, 1, "malformed and unrelated messages ignored");
  receive({ origin: f.location.origin, source, data: { type: "GB_BOTPLUGIN_PING" } });
  assert.equal(f.sent.length, 2, "valid ping returns only the fixed presence response");
  assert.deepEqual(f.sent[1].data, f.sent[0].data);
  assert.equal(f.sent[1].targetOrigin, f.location.origin);
}

for (const url of [
  "https://docs.google.com/documentary/example",
  "https://docs.google.com/spreadsheets-extra/example",
  "https://docs.google.com/presentation-extra/example",
  "http://docs.google.com/document/d/example",
  "https://generalbots.org/prefix/suite/docs/docs.html",
  "https://generalbots.org/suite/docs-extra/example",
  "https://generalbots.org/suite/chat/example",
  "http://suite.generalbots.com/suite/docs/example",
  "https://generalbots.com.unrelated.example/suite/docs/example",
  "http://localhost:3000/api/suite/docs/example",
  "https://web.whatsapp.com/"
]) {
  const f = fixture(url);
  assert.equal(f.attrs.size, 0, url);
  assert.equal(f.sent.length, 0);
  assert.equal(f.listeners.length, 0);
}
const frame = fixture(urls[0], { inFrame: true });
assert.equal(frame.attrs.size, 0, "presence is top-level only");
assert.equal(frame.listeners.length, 0);

const manifest = JSON.parse(read("botplugin/manifest.json"));
assert.ok(!manifest.permissions.includes("clipboardRead"));
assert.ok(!manifest.permissions.includes("clipboardWrite"));
assert.ok(!manifest.host_permissions.includes("<all_urls>"));
const office = manifest.content_scripts.find(entry => entry.js.includes("office/03_boot.js"));
assert.ok(office);
assert.ok(!office.all_frames);
assert.ok(office.matches.includes("https://docs.google.com/document/*"));
assert.ok(office.matches.includes("https://docs.google.com/spreadsheets/*"));
assert.ok(office.matches.includes("https://docs.google.com/presentation/*"));
assert.ok(office.matches.includes("http://localhost/suite/docs/*"));
assert.ok(office.matches.includes("http://127.0.0.1/suite/sheet/*"));
assert.ok(office.matches.includes("http://127.0.0.1/suite/slides/*"));
console.log("issue 4800 presence and permission contracts: PASS");
