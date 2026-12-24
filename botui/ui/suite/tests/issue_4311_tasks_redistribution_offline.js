#!/usr/bin/env node
"use strict";
/*
 * #4311 — Redistribute must not load the full directory or synthesize a
 * directory-sized candidate list, and preview errors (including HTTP 413)
 * must surface a clear message instead of freezing the tab.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const dataSource = read("botui/ui/suite/tasks/tasks-redistribution-data.js");
const sandbox = { window: {} };
vm.runInNewContext(dataSource, sandbox);
const api = sandbox.window.GBTasksRedistributionData;
assert.ok(api && typeof api.buildCandidates === "function", "candidate helper exported");
const hugeState = {
  users: Array.from({ length: 32515 }, (_, index) => ({ id: "user-" + index })),
  people: [],
  timeOff: [],
  task: { due_date: new Date().toISOString() },
};
const hugeCandidates = api.buildCandidates(hugeState);
assert.strictEqual(hugeCandidates.length, 0,
  "candidate hints stay empty at production directory scale");
assert.doesNotMatch(dataSource, /GBTasksCapacity|weeklyHoursFor/,
  "UI must not invent weekly capacity defaults");

const ui = read("botui/ui/suite/tasks/tasks-redistribution.js");
assert.doesNotMatch(ui, /\/api\/directory\/users/, "no full directory fetch");
assert.match(ui, /\/api\/people\?limit=200/, "labels use scoped people");
assert.match(ui, /body\.message \|\| body\.error/, "server JSON error message is surfaced");
assert.match(ui, /failure\.status = response\.status/, "HTTP status is preserved");
assert.match(ui, /candidates: DATA\.buildCandidates\(state\)/, "preview sends bounded candidates");
assert.match(ui, /JSON\.stringify\(body\)/, "preview body is serialized once");

const html = read("botui/ui/suite/tasks/tasks.html");
assert.match(html, /tasks-redistribution-data\.js/);
assert.match(html, /tasks-redistribution\.js/);

console.log("issue 4311 Tasks redistribution request size/offline: PASS");
