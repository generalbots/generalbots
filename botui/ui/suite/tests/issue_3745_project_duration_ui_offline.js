#!/usr/bin/env node
"use strict";

/*
 * #3745 — live UAT found the CPM engine correct but the task UI wrong:
 * duration was stored exclusive (Jan 5–7 became 2 days), the table rendered the
 * missing `duration` field as "-", and the computed late dates/float/span were
 * never surfaced. This regression pins the inclusive entry, the DURAÇÃO
 * column and the read surface (task detail + Gantt tooltip) while leaving the
 * CPM engine semantics untouched.
 *
 * Run: node botui/ui/suite/tests/issue_3745_project_duration_ui_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const schedule = require(path.join(__dirname, "../project/project-schedule.js"));
const fixture = JSON.parse(read("botui/ui/suite/tests/fixtures/project/analysis_3745.json"));
const TASK_A = "37450000-0000-4000-8000-000000000001";
const TASK_B = "37450000-0000-4000-8000-000000000002";

let passed = 0;
let failed = 0;
const failures = [];

function check(label, fn) {
  try {
    fn();
    passed += 1;
    console.log("PASS " + label);
  } catch (error) {
    failed += 1;
    failures.push(label + " — " + (error && (error.message || String(error))));
    console.error("FAIL " + label + " — " + (error && (error.message || String(error))));
  }
}

function task(id, start, duration, extra) {
  const day = schedule.dayNumber(start);
  return Object.assign({
    id: id,
    name: id.toUpperCase(),
    start_date: start,
    end_date: schedule.dateFromDay(day + duration - 1),
    duration_days: duration,
    dependencies: [],
  }, extra || {});
}

function gbT(key, fallback, params) {
  if (!fallback) return fallback;
  return String(fallback).replace(/\{\s*\$?([^{}]+?)\s*\}/g, (token, name) =>
    Object.prototype.hasOwnProperty.call(params || {}, name) ? params[name] : token);
}

function makeSandbox(doc, extra) {
  const sandbox = Object.assign({
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    parseInt,
    parseFloat,
    isNaN,
    isFinite,
    setTimeout,
    clearTimeout,
    document: doc,
    gbT,
    gbFormatDate: () => "date",
  }, extra || {});
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  return sandbox;
}

function loadProject(doc, extra) {
  const sandbox = makeSandbox(doc, extra);
  [
    "botui/ui/suite/project/project-schedule-calendar.js",
    "botui/ui/suite/project/project-schedule.js",
    "botui/ui/suite/project/project-gantt.js",
    "botui/ui/suite/project/project-analysis.js",
    "botui/ui/suite/project/project-state_a.js",
  ].forEach((file) => vm.runInContext(read(file), sandbox, { filename: path.basename(file) }));
  return sandbox;
}

/* ── Inclusive duration arithmetic ────────────────────────────────────── */
check("inclusive duration: Jan 5 through Jan 7 is three days", () => {
  assert.strictEqual(schedule.inclusiveDurationDays("2026-01-05", "2026-01-07"), 3);
  assert.strictEqual(schedule.inclusiveDurationDays("2026-01-05", "2026-01-05"), 1);
  assert.strictEqual(schedule.inclusiveDurationDays("2026-01-07", "2026-01-05"), 1);
});

check("display duration: stored duration wins, date span is the fallback", () => {
  assert.strictEqual(schedule.taskDurationDays({ duration_days: 3 }), 3);
  assert.strictEqual(schedule.taskDurationDays({ start_date: "2026-01-05", end_date: "2026-01-07" }), 3);
  assert.strictEqual(schedule.taskDurationDays({ is_milestone: true, duration_days: 0 }), 0);
  assert.strictEqual(schedule.taskDurationDays({ is_milestone: true, duration_days: 2 }), 2);
  assert.strictEqual(schedule.taskDurationDays({}), null);
});

check("CPM engine semantics are unchanged: duration_days is already inclusive", () => {
  assert.strictEqual(schedule.durationOf({ duration_days: 3 }), 3);
  assert.strictEqual(schedule.durationOf({ start_date: "2026-01-05", end_date: "2026-01-07" }), 3);
});

check("server create/update keep the stored end date inside the inclusive duration", () => {
  const create = read("botserver/crates/botproject/src/handlers/forbidden.rs");
  const update = read("botserver/crates/botproject/src/handlers/get_timeline.rs");
  [create, update].forEach((source) => {
    assert(source.includes("saturating_sub(1)"), "inclusive end date missing");
    assert(!source.includes("Duration::days(req.duration_days as i64)"), "exclusive end date returned");
    assert(!source.includes("Duration::days(duration_days as i64)"), "exclusive end date returned");
  });
});

/* ── Task entry payload ───────────────────────────────────────────────── */
async function createTaskCase() {
  const doc = createDocument();
  const sandbox = makeSandbox(doc, {
    currentProjectId: "37450000-0000-4000-8000-000000000000",
    currentTasks: [],
    currentZoom: "week",
    projectIsLoaded: () => true,
    loadProjectData: () => Promise.resolve(),
    renderGantt: () => {},
    loadProjectList: () => {},
  });
  const calls = [];
  sandbox.fetch = (url, options) => {
    calls.push({ url: url, options: options });
    return Promise.resolve({ ok: true, json: () => Promise.resolve({}) });
  };
  vm.runInContext(read("botui/ui/suite/project/project-schedule-calendar.js"), sandbox, {
    filename: "project-schedule-calendar.js",
  });
  vm.runInContext(read("botui/ui/suite/project/project-schedule.js"), sandbox, {
    filename: "project-schedule.js",
  });
  vm.runInContext(read("botui/ui/suite/project/project-import.js"), sandbox, {
    filename: "project-import.js",
  });

  ["project-modal", "new-task-name", "new-task-start", "new-task-end"].forEach((id) => {
    const node = doc.createElement("div");
    node.setAttribute("id", id);
    doc.body.appendChild(node);
  });
  doc.getElementById("new-task-name").value = "Design mockups";
  doc.getElementById("new-task-start").value = "2026-01-05";
  doc.getElementById("new-task-end").value = "2026-01-07";

  await sandbox.createTask();
  assert.strictEqual(calls.length, 1, "createTask must POST once");
  const body = JSON.parse(calls[0].options.body);
  assert.strictEqual(calls[0].url, "/api/projects/37450000-0000-4000-8000-000000000000/tasks");
  assert.strictEqual(body.start_date, "2026-01-05");
  assert.strictEqual(body.duration_days, 3, "Jan 5–7 must be sent as 3 inclusive days");
  assert.notStrictEqual(body.duration_days, 2);
}

/* ── DURAÇÃO column ───────────────────────────────────────────────────── */
check("table: the DURAÇÃO column renders the inclusive duration, never '-'", () => {
  const doc = createDocument();
  const body = doc.createElement("div");
  body.setAttribute("id", "gantt-table-body");
  doc.body.appendChild(body);
  const sandbox = loadProject(doc);
  sandbox.renderGanttTable([task("a", "2026-01-05", 3)]);
  const cell = doc.getElementById("gantt-table-body").querySelector(".col-duration");
  assert(cell, "duration cell missing");
  assert.strictEqual(cell.textContent, "3d");
  assert.notStrictEqual(cell.textContent.trim(), "-");
});

/* ── Computed values surface ──────────────────────────────────────────── */
check("task detail: late start/finish, total/free float and elapsed span", () => {
  const doc = createDocument();
  ["task-details", "details-panel"].forEach((id) => {
    const node = doc.createElement("div");
    node.setAttribute("id", id);
    doc.body.appendChild(node);
  });
  const sandbox = loadProject(doc, {
    taskNameCache: {},
  });
  sandbox.currentTasks = [task(TASK_A, "2026-01-01", 3), task(TASK_B, "2026-01-06", 2)];
  sandbox.currentProjectAnalysis = fixture;
  sandbox.showTaskDetail(TASK_A);
  const panel = doc.getElementById("task-details");
  const analysis = panel.querySelector(".td-analysis");
  assert(analysis, "schedule analysis block missing: " + panel.innerHTML);
  const text = analysis.textContent;
  ["Late start", "2026-01-01", "Late finish", "2026-01-03",
    "Total float", "Free float", "Elapsed span", "0d", "7d"].forEach((token) => {
    assert(text.indexOf(token) >= 0, token + " missing: " + text);
  });
  assert.strictEqual(sandbox.projectTaskAnalysis(TASK_A).elapsedSpan, 7);
});

check("task detail: falls back to the local schedule when the API read is absent", () => {
  const doc = createDocument();
  ["task-details", "details-panel"].forEach((id) => {
    const node = doc.createElement("div");
    node.setAttribute("id", id);
    doc.body.appendChild(node);
  });
  const sandbox = loadProject(doc, { taskNameCache: {} });
  sandbox.currentProjectData = {
    start_date: "2026-01-01",
    settings: { working_days: [0, 1, 2, 3, 4, 5, 6] },
  };
  sandbox.currentTasks = [
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, {
      dependencies: [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }],
    }),
  ];
  sandbox.currentProjectAnalysis = null;
  sandbox.showTaskDetail("a");
  const text = doc.getElementById("task-details").querySelector(".td-analysis").textContent;
  assert(text.indexOf("Late start") >= 0, text);
  assert(text.indexOf("2026-01-01") >= 0, text);
  assert(text.indexOf("Elapsed span") >= 0, text);
  assert(text.indexOf("5d") >= 0, text);
});

check("gantt tooltip: bar carries duration and the computed values", () => {
  const doc = createDocument();
  ["gantt-timeline-header", "gantt-chart-body"].forEach((id) => {
    const node = doc.createElement("div");
    node.setAttribute("id", id);
    doc.body.appendChild(node);
  });
  const critical = doc.createElement("input");
  critical.setAttribute("id", "show-critical");
  critical.checked = true;
  doc.body.appendChild(critical);

  const sandbox = loadProject(doc);
  sandbox.currentProjectData = {
    start_date: "2026-01-01",
    settings: { working_days: [0, 1, 2, 3, 4, 5, 6] },
  };
  sandbox.renderGantt([
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, {
      dependencies: [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }],
    }),
  ], "day");
  const bars = doc.getElementById("gantt-chart-body").querySelectorAll(".gantt-bar");
  assert.strictEqual(bars.length, 2);
  const title = bars[0].getAttribute("title");
  ["3d", "Late start 2026-01-01", "Late finish 2026-01-03",
    "Total float 0d", "Free float 0d", "Elapsed span 5d"].forEach((token) => {
    assert(title.indexOf(token) >= 0, token + " missing: " + title);
  });
});

/* ── i18n catalogs ────────────────────────────────────────────────────── */
check("every locale catalog carries the new keys", () => {
  const keys = [
    "project-days-value",
    "project-analysis-title",
    "project-analysis-late-start",
    "project-analysis-late-finish",
    "project-analysis-total-float",
    "project-analysis-free-float",
    "project-analysis-elapsed-span",
  ];
  ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach((locale) => {
    const catalog = read("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
    keys.forEach((key) => {
      assert(new RegExp("^" + key + " = .+$", "m").test(catalog), locale + " missing " + key);
    });
  });
});

(async () => {
  try {
    await createTaskCase();
    passed += 1;
    console.log("PASS task entry: createTask posts the inclusive duration");
  } catch (error) {
    failed += 1;
    failures.push("task entry — " + (error && (error.message || String(error))));
    console.error("FAIL task entry — " + (error && (error.message || String(error))));
  }

  console.log(`\nissue 3745 duration UI: ${passed} passed, ${failed} failed`);
  if (failures.length) {
    console.error("\nFailures:");
    failures.forEach((failure) => console.error(" - " + failure));
  }
  process.exit(failed === 0 ? 0 : 1);
})();
