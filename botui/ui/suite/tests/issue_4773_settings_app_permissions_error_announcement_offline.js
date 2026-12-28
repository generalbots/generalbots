#!/usr/bin/env node
"use strict";

/* #4773 — App permissions errors must be announced as errors, then recover to
   the normal status region after a successful refresh. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

class Node {
  constructor(id) {
    this.id = id;
    this.children = [];
    this.attributes = {};
    this.dataset = {};
    this.textContent = "";
    this.className = "";
    this.open = false;
  }
  appendChild(child) { this.children.push(child); return child; }
  replaceChildren(...children) { this.children = children; }
  setAttribute(name, value) { this.attributes[name] = String(value); }
  addEventListener() {}
  matches(selector) { return selector === "#app-permissions-section" && this.id === selector.slice(1); }
  querySelector(selector) { return selector === "#app-permissions-section" ? this : null; }
}

const section = new Node("app-permissions-section");
const list = new Node("app-permissions-list");
const refresh = new Node("app-permissions-refresh");
const status = new Node("app-permissions-status");
const nodes = { [section.id]: section, [list.id]: list, [refresh.id]: refresh, [status.id]: status };
let responses = [
  { ok: false, status: 503, json: async () => ({}) },
  { ok: true, status: 200, json: async () => ({ permissions: [] }) },
];

const window = { location: { hash: "" } };
const document = {
  readyState: "loading",
  getElementById(id) { return nodes[id] || null; },
  createElement(tag) { return new Node(tag); },
  addEventListener() {},
};
const context = {
  window,
  document,
  fetch: async () => responses.shift(),
  Promise,
  console,
};
vm.runInNewContext(
  fs.readFileSync(path.join(__dirname, "../settings/settings-app-permissions.js"), "utf8"),
  context
);

(async () => {
  context.window.loadAppPermissionsPanel();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(list.attributes.role, "alert", "failed load is announced as an alert");
  assert.equal(list.attributes["aria-live"], "assertive", "failed load is assertive");
  assert.match(list.children[0].textContent, /unavailable|try again/i);

  context.window.loadAppPermissionsPanel();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(list.attributes.role, "status", "successful retry restores the status region");
  assert.equal(list.attributes["aria-live"], "polite", "successful retry is polite");
  assert.match(list.children[0].textContent, /no app permissions/i);
  console.log("issue 4773 Settings app permissions error announcement: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
