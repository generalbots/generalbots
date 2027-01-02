#!/usr/bin/env node
"use strict";

/* Offline regression for stale milestone data overwriting the selected key result. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const source = fs.readFileSync(path.join(__dirname, "..", "js", "milestone-links.js"), "utf8");
const pending = new Map();
const document = {
  cookie: "",
  addEventListener() {},
  querySelector() { return null; },
};
const window = {
  document,
  fetch(url) {
    return new Promise((resolve) => pending.set(url, (body) => resolve({
      ok: true,
      json: async () => body,
    })));
  },
};
const context = { window, document, fetch: window.fetch, console, Promise, Date };
vm.runInNewContext(source, context, { filename: "milestone-links.js" });

const listeners = {};
const host = {
  innerHTML: "",
  addEventListener(name, handler) { listeners[name] = handler; },
};
const state = window.GBMilestoneLinks.mount(host, { projectId: "project-1", keyResultId: "kr-a" });
const responseFor = (id) => ({
  measurement_mode: id,
  preview: { acceptance_criteria: "criteria " + id, approver_id: "approver " + id },
});
const keyUrl = (id) => "/api/goals/key-results/" + id + "/milestones?project_id=project-1";

async function settle() { await new Promise((resolve) => setImmediate(resolve)); }
async function main() {
  await settle();
  pending.get("/api/goals/milestones?project_id=project-1")({ project_revision: 1, milestones: [] });
  await settle();
  pending.get(keyUrl("kr-a"))(responseFor("kr-a"));
  await settle();

  const select = (value) => ({
    id: "ms-key-result",
    value,
    getAttribute() { return null; },
    hasAttribute() { return false; },
    matches() { return false; },
  });
  listeners.change({ target: select("kr-b") });
  listeners.change({ target: select("kr-c") });
  pending.get(keyUrl("kr-c"))(responseFor("kr-c"));
  await settle();
  pending.get(keyUrl("kr-b"))(responseFor("kr-b"));
  await settle();

  assert.strictEqual(state.keyResultId, "kr-c");
  assert.strictEqual(state.data.measurement_mode, "kr-c", "late response must not replace selected key-result data");
  assert.strictEqual(state.preview.acceptance_criteria, "criteria kr-c");
  assert.strictEqual(state.approver, "approver kr-c");
  console.log("Goals milestone picker race offline checks passed");
}

main().catch((error) => { console.error(error); process.exitCode = 1; });
