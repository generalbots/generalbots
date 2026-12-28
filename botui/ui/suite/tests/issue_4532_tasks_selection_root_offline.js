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

const allocationFragment = read("botserver/crates/botuifragments/src/ui_fragments/timeclock_allocation.rs");
assert.match(allocationFragment, /fn task_link\(task_id: Uuid, title: Option<&str>, project_id: Option<Uuid>\)/,
  "allocation task links accept project identity");
assert.match(allocationFragment, /label\.push_str\(&format!\(" · \{\}", short_ref\(task_id\)\)\)/,
  "allocation task links include the task reference");
assert.match(allocationFragment, /if let Some\(project_id\) = project_id \{[\s\S]*?short_ref\(project_id\)/,
  "allocation task links include the project reference when present");
assert.match(allocationFragment, /task_link\(row\.task_id, row\.title\.as_deref\(\), row\.project_id\)/,
  "allocation rows preserve task identity in the return link");
assert.match(allocationFragment, /task_link\(running\.task_id, running\.title\.as_deref\(\), running\.project_id\)/,
  "the running task preserves task identity in the return link");
console.log("issue 4532 task selection root fallback: PASS");
