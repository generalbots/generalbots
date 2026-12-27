#!/usr/bin/env node
"use strict";
/* #4745 — a stale queue refresh cannot replace a newer queue state. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../handoff/modules/02_queue_agents.js"),
  "utf8"
);
const start = source.indexOf("    async loadQueue() {");
const end = source.indexOf("\n\n    renderStats()", start);
assert.ok(start >= 0 && end > start, "loadQueue remains available");
const method = source.slice(start, end).replace(/,\s*$/, "");

const pending = [];
let renders = 0;
const context = {};
vm.runInNewContext(
  "let queueLoadSequence = 0; this.app = {" + method + "};",
  context
);
const app = context.app;
app.t = key => key;
app.state = { queue: [] };
app.api = () => new Promise((resolve, reject) => pending.push({ resolve, reject }));
app.renderQueue = () => { renders += 1; };
app.renderStats = () => {};
app.esc = value => String(value);

(async () => {
  const oldRequest = app.loadQueue();
  const latestRequest = app.loadQueue();
  pending[1].resolve([{ id: "latest", status: "accepted" }]);
  await latestRequest;
  pending[0].resolve([{ id: "stale", status: "queued" }]);
  await oldRequest;
  assert.equal(app.state.queue[0].id, "latest", "older success cannot replace the latest queue");

  const failedRequest = app.loadQueue();
  const currentRequest = app.loadQueue();
  pending[3].resolve([{ id: "current", status: "accepted" }]);
  await currentRequest;
  pending[2].reject(new Error("stale network failure"));
  await failedRequest;
  assert.equal(app.state.queue[0].id, "current", "older failure cannot clear the current queue");
  assert.equal(renders, 2, "only current successful responses render");
  console.log("issue 4745 Handoff latest queue refresh: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
