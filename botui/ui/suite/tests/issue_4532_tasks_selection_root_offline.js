#!/usr/bin/env node
"use strict";
/* #4532 — opening a task must survive the app root's missing legacy id. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const stateSource = read("botui/ui/suite/tasks/tasks-scoped-state.js");
const getWindowSource = stateSource.match(/function getTasksWindow\(\) \{[\s\S]*?\n\}/);
assert.ok(getWindowSource, "task root resolver exists");

const app = { id: "", querySelectorAll: () => [] };
const sandbox = {
  window: { TasksRuntime: {} },
  document: {
    getElementById: () => null,
    querySelector: (selector) => selector === '[data-gb-app="tasks"]' ? app : null,
  },
};
const resolveRoot = vm.runInNewContext(`${getWindowSource[0]}\ngetTasksWindow;`, sandbox);
assert.strictEqual(resolveRoot(), app, "resolver finds the Tasks app root by its data attribute");
assert.strictEqual(app.id, "window-tasks", "resolver restores the legacy root id");
assert.strictEqual(sandbox.window.TasksRuntime.windowEl, app, "resolved root is cached for task handlers");

const progressSource = read("botui/ui/suite/tasks/tasks-scoped-progress.js");
const selectTask = progressSource.match(/function selectTask\(taskId\) \{[\s\S]*?\n\}/);
assert.ok(selectTask, "task selection handler exists");
assert.match(selectTask[0], /var tasksRoot = getTasksWindow\(\);[\s\S]*?if \(tasksRoot\)/,
  "card highlighting is guarded when the root is absent");
assert.match(selectTask[0], /loadTaskDetails\(taskId\);/,
  "details still load when card highlighting has no root");
console.log("issue 4532 task selection root fallback: PASS");
