#!/usr/bin/env node
"use strict";

/*
 * #4111 — Tasks: show remaining weekly capacity before assigning a task.
 *
 * Offline only: exercises the pure capacity model, the localized preview
 * lines, the modal wiring contract (preview only, no assignments) and all ten
 * catalogues. Browser layout and screen-reader speech stay live UAT.
 *
 * Run: node botui/ui/suite/tests/issue_4111_tasks_capacity_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const CAPACITY_JS = "botui/ui/suite/tasks/tasks-assignees-capacity.js";
const CAPACITY_VIEW_JS = "botui/ui/suite/tasks/tasks-assignees-capacity-view.js";
const CAPACITY_CSS = "botui/ui/suite/tasks/tasks-assignees-capacity.css";
const ASSIGNEES_JS = "botui/ui/suite/tasks/tasks-assignees.js";
const DECISIONS_JS = "botui/ui/suite/tasks/tasks-scoped-decisions.js";
const EDIT_SAVE_JS = "botui/ui/suite/tasks/tasks-edit-save.js";
const TASKS_HTML = "botui/ui/suite/tasks/tasks.html";

let passed = 0;
function check(value, label) {
  assert.ok(value, label);
  passed += 1;
}
function equal(actual, expected, label) {
  assert.strictEqual(actual, expected, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function interpolate(text, params) {
  return String(text).replace(/\{\s*\$?([^{}]+?)\s*\}/g, (token, name) =>
    params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token,
  );
}

function loadCapacity() {
  const sandbox = {
    console,
    Date,
    Math,
    Number,
    String,
    Object,
    Array,
    Intl,
    Promise,
    setTimeout,
    parseInt,
    parseFloat,
    isNaN,
    gbT: (key, fallback, params) => interpolate(fallback == null ? key : fallback, params),
  };
  sandbox.window = sandbox;
  sandbox.document = {
    documentElement: { lang: "en" },
    getElementById: () => null,
    createElement: () => ({ style: {}, className: "", textContent: "", appendChild() {} }),
  };
  vm.runInNewContext(read(CAPACITY_JS), sandbox, { filename: CAPACITY_JS });
  vm.runInNewContext(read(CAPACITY_VIEW_JS), sandbox, { filename: CAPACITY_VIEW_JS });
  return { model: sandbox.GBTasksCapacity, view: sandbox.GBTasksCapacityView, sandbox };
}

const loaded = loadCapacity();
const cap = loaded.model;
const view = loaded.view;

function task(overrides) {
  return Object.assign({ id: "t" + Math.random(), status: "todo" }, overrides || {});
}

// ---- The acceptance example: 32 working hours, 8 off, 20 allocated --------
const example = cap.compute({
  weekStart: "2026-12-14",
  workingHours: 32,
  timeOffHours: 8,
  tasks: [
    task({ id: "known", estimated_hours: 20, due_date: "2026-12-16" }),
    task({ id: "unknown", estimated_hours: null, due_date: "2026-12-16" }),
  ],
  proposal: { hours: 6 },
});
equal(example.totals.capacity, 24, "capacity = working hours - time off");
equal(example.totals.committed, 20, "known effort is committed");
equal(example.totals.free, 4, "free = capacity - committed");
equal(example.totals.projected, 26, "projected adds the proposed six hours");
equal(example.totals.over, 2, "at least two hours over after assignment");
equal(example.totals.unknownCount, 1, "unknown effort is called out separately");
equal(example.totals.committed, 20, "unknown effort never appears as available time");

// ---- Recurrences count each occurrence once -------------------------------
const recurrence = cap.compute({
  weekStart: "2026-12-14",
  workingHours: 40,
  tasks: [
    task({ id: "r1", occurrence_id: "occ-1", estimated_hours: 10, due_date: "2026-12-15" }),
    task({ id: "r2", occurrence_id: "occ-1", estimated_hours: 10, due_date: "2026-12-15" }),
  ],
});
equal(recurrence.totals.committed, 10, "duplicate recurrence rows are counted once");
equal(cap.taskIdentity({ recurrence_id: "s1", due_date: "2026-12-15" }),
  cap.taskIdentity({ recurrence_id: "s1", due_date: "2026-12-15" }), "same occurrence identity");
check(cap.taskIdentity({ recurrence_id: "s1", due_date: "2026-12-15" }) !==
  cap.taskIdentity({ recurrence_id: "s1", due_date: "2026-12-22" }), "different occurrence day");

// ---- Part-time work, holiday and carryover --------------------------------
equal(cap.weeklyHoursFor({ custom_fields: { weekly_hours: 20 } }), 20, "part-time week");
equal(cap.weeklyHoursFor({}), 40, "full-time default");
const partTime = cap.compute({ weekStart: "2026-12-14", workingHours: 20 });
equal(partTime.totals.capacity, 20, "part-time capacity");
const holiday = cap.compute({
  weekStart: "2026-12-14",
  workingHours: 40,
  personId: "p1",
  timeOff: [{ person_id: "p1", status: "approved", date: "2026-12-16", hours: 8 }],
});
equal(holiday.totals.capacity, 32, "holiday hours reduce capacity");
const longLeave = cap.compute({
  weekStart: "2026-12-14",
  weeks: 2,
  workingHours: 40,
  personId: "p1",
  timeOff: [{
    person_id: "p1", status: "approved", start_date: "2026-12-14",
    end_date: "2026-12-25", hours_requested: 80,
  }],
});
equal(longLeave.weeks[0].capacity, 0, "multi-week leave is prorated, first week");
equal(longLeave.weeks[1].capacity, 0, "multi-week leave is prorated, second week");
const carryover = cap.compute({
  weekStart: "2026-12-14",
  workingHours: 24,
  carryoverHours: 6,
  tasks: [task({ id: "c1", estimated_hours: 10, due_date: "2026-12-15" })],
});
equal(carryover.totals.committed, 16, "carryover is added to committed work");

// ---- A proposal spanning two weeks ---------------------------------------
const spanning = cap.compute({
  weekStart: "2026-12-14",
  weeks: 2,
  workingHours: 24,
  tasks: [task({ id: "s1", estimated_hours: 20, due_date: "2026-12-15" })],
  proposal: { hours: 12, weeks: 2 },
});
equal(spanning.weeks.length, 2, "two-week preview");
equal(spanning.weeks[0].projected, 26, "week one carries its proposal share");
equal(spanning.weeks[0].over, 2, "week one shows the overage");
equal(spanning.weeks[1].proposed, 6, "week two carries the other share");
equal(spanning.weeks[1].over, 0, "week two has no overage");
equal(spanning.totals.over, 2, "totals keep the overage");
const perWeek = cap.compute({
  weekStart: "2026-12-14",
  weeks: 2,
  workingHours: 24,
  proposal: { perWeek: [6, 4] },
});
equal(perWeek.weeks[0].proposed, 6, "explicit first-week share");
equal(perWeek.weeks[1].proposed, 4, "explicit second-week share");

// ---- Blocked work has its own policy -------------------------------------
const blocked = cap.compute({
  weekStart: "2026-12-14",
  workingHours: 8,
  tasks: [task({ id: "b1", estimated_hours: 4, status: "blocked" })],
});
equal(blocked.totals.blocked, 4, "blocked effort is shown separately");
equal(blocked.totals.blockedCount, 1, "blocked task count");
equal(blocked.totals.committed, 4, "default policy reserves blocked effort");
const excluded = cap.compute({
  weekStart: "2026-12-14",
  workingHours: 8,
  blockedPolicy: "exclude",
  tasks: [task({ id: "b2", estimated_hours: 4, status: "blocked" })],
});
equal(excluded.totals.blocked, 4, "blocked effort remains visible when excluded");
equal(excluded.totals.committed, 0, "exclude policy keeps blocked effort out of committed");

// ---- Unassigned work stays visible ---------------------------------------
const unassigned = cap.compute({
  weekStart: "2026-12-14",
  workingHours: 40,
  unassignedTasks: [
    task({ id: "u1", estimated_hours: 5, due_date: "2026-12-16" }),
    task({ id: "u2", estimated_hours: null, due_date: "2026-12-16" }),
  ],
});
equal(unassigned.unassigned.count, 2, "unassigned tasks stay visible");
equal(unassigned.unassigned.hours, 5, "unassigned known hours");
equal(unassigned.unassigned.unknownCount, 1, "unassigned unknown effort");

// ---- Preview lines are localized and complete ----------------------------
const lines = view.describe(example, { unassigned: true });
const week = lines.filter((line) => line.kind === "week")[0];
check(week.metrics.join(" ").includes("24h available"), "available line");
check(week.metrics.join(" ").includes("20h committed"), "committed line");
check(week.metrics.join(" ").includes("4h free"), "free line");
check(week.projection.includes("2h over"), "over line");
check(week.unknown.includes("1 task(s) without estimate"), "unknown line");
check(lines.some((line) => line.kind === "unassigned"), "unassigned line");

// ---- The view renders weeks, unknowns and candidate buttons ---------------
function makeNode(tag) {
  const node = {
    tagName: tag, children: [], className: "", textContent: "", attrs: {}, listeners: {},
    appendChild(child) { this.children.push(child); child.parentNode = this; return child; },
    setAttribute(name, value) { this.attrs[name] = String(value); },
    addEventListener(type, fn) { this.listeners[type] = fn; },
    click() { if (this.listeners.click) this.listeners.click({}); },
  };
  return node;
}
const panel = makeNode("div");
let picked = "";
loaded.sandbox.document = {
  documentElement: { lang: "en" },
  createElement: makeNode,
  getElementById: () => null,
};
view.render(panel, example, {
  unassigned: true,
  candidates: [{ id: "bob", label: "Bob", free: 4, over: 2, unknownCount: 0 }],
  onCandidate: (id) => { picked = id; },
});
function flatten(node) {
  return [node.textContent || ""].concat(node.children.map(flatten)).join(" ");
}
const rendered = flatten(panel);
check(rendered.includes("24h available"), "rendered available");
check(rendered.includes("20h committed"), "rendered committed");
check(rendered.includes("4h free"), "rendered free");
check(rendered.includes("2h over"), "rendered over");
check(rendered.includes("1 task(s) without estimate"), "rendered unknown");
check(rendered.includes("0 unassigned task(s)"), "rendered unassigned");
const button = panel.children.filter((child) => child.className === "task-capacity-candidates")[0]
  .children.filter((child) => child.className === "task-capacity-candidate")[0];
equal(button.attrs.role, "listitem", "candidate is a list item");
button.click();
equal(picked, "bob", "candidate click only re-previews");

// ---- All ten catalogues carry the same keys and placeholders -------------
function catalog(locale) {
  const map = {};
  read("botlib/locales/" + locale + "/ui-productivity.ftl").split("\n").forEach((line) => {
    const match = /^(tasks-capacity[\w-]*)\s*=\s*(.*)$/.exec(line);
    if (match) map[match[1]] = match[2];
  });
  return map;
}
const english = catalog("en");
const keys = Object.keys(english).sort();
equal(keys.length, 24, "capacity catalogue key count");
const placeholders = (value) => (String(value).match(/\{[a-z]+\}/g) || []).sort().join(",");
LOCALES.forEach((locale) => {
  const map = catalog(locale);
  equal(Object.keys(map).sort().join(","), keys.join(","), locale + " key parity");
  keys.forEach((key) => {
    check(map[key] && map[key].trim().length > 0, locale + " non-empty " + key);
    equal(placeholders(map[key]), placeholders(english[key]), locale + " placeholders " + key);
  });
});
check(english["tasks-capacity-conflict"].length > 60, "English long label");
check(catalog("pt-BR")["tasks-capacity-conflict"].length > 60, "pt-BR long label");

// ---- Wiring: preview only, no assignment writes --------------------------
const capacitySource = read(CAPACITY_JS);
const viewSource = read(CAPACITY_VIEW_JS);
const assigneesSource = read(ASSIGNEES_JS);
const decisionsSource = read(DECISIONS_JS);
const editSaveSource = read(EDIT_SAVE_JS);
const css = read(CAPACITY_CSS);
const html = read(TASKS_HTML);

check(!/method:\s*["'](POST|PATCH|PUT|DELETE)["']/i.test(viewSource),
  "capacity preview never issues a write");
check(!/assignee_id\s*=/.test(viewSource), "capacity preview never sets an assignee");
check(assigneesSource.includes("GBTasksCapacityView.mount"), "picker mounts the capacity preview");
check(assigneesSource.includes("estimated_hours"), "create sends the estimate");
check(decisionsSource.includes("editingTaskRevision"), "edit keeps the opened revision");
check(editSaveSource.includes("estimated_hours"), "edit sends the estimate");
check(editSaveSource.includes("confirmEditConflict"), "conflict asks before overwriting");
check(html.includes("tasks-edit-save.js"), "page loads the edit save module");
check(/setAttribute\("role", "status"\)/.test(viewSource), "panel is a status region");
check(viewSource.includes("aria-live"), "panel is announced");
check(viewSource.includes("aria-atomic"), "panel announces atomically");
check(html.includes("tasks-assignees-capacity.js"), "page loads the model module");
check(html.includes("tasks-assignees-capacity-view.js"), "page loads the view module");
check(html.includes("tasks-assignees-capacity.css"), "page loads the preview styles");
check(/min-height:\s*44px/.test(css), "candidate rows meet the 44 px touch target");
check(css.includes("--id-"), "styles use identity tokens");
check(/max-width:\s*100%/.test(css), "panel cannot force horizontal scroll");
check(css.includes("@media (max-width: 550px)"), "550 px app window rule");
check(css.includes("@media (max-width: 390px)"), "390 px phone rule");

// ---- Backend keeps the estimate -----------------------------------------
const types = read("botserver/crates/bottasks/src/types.rs");
const engine = read("botserver/crates/bottasks/src/task_api/engine.rs");
const handlers = read("botserver/crates/bottasks/src/task_api/handlers.rs");
check(types.includes("pub estimated_hours: Option<f64>"), "create carries an estimate");
check(types.includes("Option<Option<f64>>"), "update can replace the estimate");
check(engine.includes("new_estimated_hours"), "update merges the estimate");
check(handlers.includes("payload.estimated_hours"), "handler forwards the estimate");

console.log("issue_4111_tasks_capacity_offline: " + passed + " checks passed");
