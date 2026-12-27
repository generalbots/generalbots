#!/usr/bin/env node
"use strict";
/*
 * #4530 — epic-level integration check for Timeclock ↔ Tasks ↔ Project:
 * runtime workday endpoints, Tasks inspector allocation controls, Timeclock
 * workday view and localized strings in all ten catalogs.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const allocationJs = read("botui/ui/suite/tasks/tasks-allocation.js");
assert.match(allocationJs, /window\.GBTasksAllocation = \{ render: render, refresh: load \}/);
assert.match(allocationJs, /\/api\/timeclock\/workday/);
assert.match(allocationJs, /\/api\/timeclock\/workday\/task/);
assert.match(allocationJs, /source_event_id/);
assert.match(allocationJs, /expected_revision/);
assert.match(allocationJs, /stale_workday/);
assert.match(allocationJs, /gb-timeclock-allocation-ping/);
assert.match(allocationJs, /gb-task-allocation-status/);
assert.match(allocationJs, /aria-live="polite"/);

const timeline = read("botui/ui/suite/tasks/tasks-step-timeline.js");
assert.match(timeline, /id="gb-task-allocation"/);
assert.match(timeline, /window\.GBTasksAllocation\.render\(task\)/);

const tasksHtml = read("botui/ui/suite/tasks/tasks.html");
assert.match(tasksHtml, /tasks-allocation\.js/);
assert.match(tasksHtml, /tasks-allocation\.css/);

const timeclockHtml = read("botui/ui/suite/timeclock/timeclock.html");
assert.match(timeclockHtml, /timeclock-allocation-bus\.js/);
assert.match(read("botui/ui/suite/timeclock/timeclock-allocation-bus.js"),
  /gb-timeclock-allocation-ping/);

const fragment = read("botserver/crates/botuifragments/src/ui_fragments/timeclock_allocation.rs");
assert.match(fragment, /\/api\/timeclock\/forms\/task-allocation/);
assert.match(fragment, /\/api\/timeclock\/forms\/task-stop/);
assert.match(fragment, /\/api\/timeclock\/forms\/reconcile/);
assert.match(fragment, /\/tasks\?task_id=/);
assert.match(fragment, /timeclock-allocation-assigned/);
assert.match(fragment, /timeclock-allocation-unassigned/);
assert.match(fragment, /timeclock-allocation-running/);

const workdayService = read("botserver/crates/bottimeclock/src/workday_service.rs");
assert.match(workdayService, /pub fn set_task_allocation/);
assert.match(workdayService, /stale_error/);
assert.match(workdayService, /source_event_id/);
assert.match(read("botserver/crates/bottimeclock/src/workday_queries.rs"),
  /pub fn sync_after_punch/);
assert.match(read("botserver/crates/bottimeclock/src/handlers.rs"),
  /sync_after_punch/);
assert.match(read("botserver/crates/bottimeclock/src/routes.rs"),
  /\/api\/timeclock\/workday\/task/);
assert.match(read("botserver/crates/bottimeclock/src/allocation_sync.rs"),
  /sync_reconciled_allocations/);

const allocationKeys = [
  "timeclock-allocation-error",
  "timeclock-allocation-stale",
  "timeclock-allocation-on-break",
  "timeclock-allocation-not-clocked-in",
  "timeclock-allocation-task-unavailable",
  "timeclock-allocation-conflict",
  "timeclock-allocation-choose-task",
  "timeclock-allocation-start",
  "timeclock-allocation-stop",
  "timeclock-allocation-assigned",
  "timeclock-allocation-worked",
  "timeclock-allocation-running",
  "timeclock-allocation-open-task",
  "timeclock-allocation-task",
  "timeclock-allocation-minutes",
  "timeclock-allocation-state",
  "timeclock-allocation-refresh",
  "timeclock-allocation-saving",
  "timeclock-allocation-unconfirmed",
  "timeclock-allocation-reconciled",
];
const taskKeys = [
  "tasks-allocation-loading",
  "tasks-allocation-selected",
  "tasks-allocation-task-today",
  "tasks-allocation-current",
];
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const timeclock = read(`botlib/locales/${locale}/timeclock.ftl`);
  for (const key of allocationKeys) {
    assert.match(timeclock, new RegExp(`^${key} = .+`, "m"),
      `${locale}/timeclock.ftl missing ${key}`);
  }
  const tasks = read(`botlib/locales/${locale}/ui-productivity.ftl`);
  for (const key of taskKeys) {
    assert.match(tasks, new RegExp(`^${key} = .+`, "m"),
      `${locale}/ui-productivity.ftl missing ${key}`);
  }
}

const css = read("botui/ui/suite/tasks/tasks-allocation.css");
const cssWithoutComments = css.replace(/\/\*[\s\S]*?\*\//g, "");
assert.doesNotMatch(cssWithoutComments, /#[0-9a-fA-F]{3,8}\b/, "no ad-hoc colors");
assert.match(css, /var\(--id-focus\)/, "focus uses identity focus token");
const jsWithoutComments = allocationJs.replace(/\/\*[\s\S]*?\*\//g, "");
assert.doesNotMatch(jsWithoutComments, /#[0-9a-fA-F]{3,8}\b/, "no ad-hoc colors in JS");

console.log("issue 4530 Timeclock/Tasks/Project workday integration: PASS");
