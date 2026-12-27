#!/usr/bin/env node
"use strict";
/* #4770 — adding a dependency must carry the current session CSRF header. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/project/project-state_b.js", "utf8");
const start = source.indexOf("async function addDependency(taskId) {");
assert.ok(start >= 0, "dependency writer remains available");
const requests = [];
const fields = {
  "dep-predecessor": { value: "task-before" },
  "dep-type": { value: "finish_to_start" },
  "dep-lag": { value: "-2", valueAsNumber: -2, setCustomValidity() {} },
};
const context = {
  document: { getElementById: id => fields[id] || null },
  fetch: async (url, options) => { requests.push({ url, options }); return { ok: true }; },
  projectCsrfHeaders: headers => Object.assign({}, headers, { "X-CSRF-Token": "session-token" }),
  projectMutationBody: body => body,
  projectIsLoaded: () => true,
  loadProjectData: async () => {},
  showTaskDetail() {},
  projectT: (_key, fallback) => fallback,
  projectAlert() {},
  projectReadError: async () => ({ status: 500, data: null }),
  projectIsConflict: () => false,
  projectConflictMessage: () => "conflict",
  currentProjectId: "project-1",
  Number,
  JSON,
};
vm.runInNewContext(source.slice(start) + "\nthis.addDependency = addDependency;", context);

(async () => {
  await context.addDependency("task-after");
  assert.equal(requests.length, 1);
  assert.equal(requests[0].options.headers["X-CSRF-Token"], "session-token");
  assert.deepEqual(JSON.parse(requests[0].options.body), {
    predecessor_id: "task-before",
    dependency_type: "finish_to_start",
    lag_days: -2,
  });
  console.log("issue 4770 project dependency CSRF offline: PASS");
})().catch(error => {
  process.stderr.write(String(error.stack || error) + "\n");
  process.exitCode = 1;
});
