#!/usr/bin/env node
"use strict";

/* #3745 — Gantt dependency rendering and scheduling arithmetic.
 * Sources: project-schedule-calendar.js, project-schedule.js, project-gantt.js,
 * project-state_a.js. Run: node botui/ui/suite/tests/issue_3745_project_gantt_schedule_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const schedule = require(path.join(__dirname, "../project/project-schedule.js"));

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

function addDays(start, days) {
  const parts = String(start).split("-").map(Number);
  return new Date(Date.UTC(parts[0], parts[1] - 1, parts[2] + days)).toISOString().slice(0, 10);
}

function task(id, start, duration, deps, extra) {
  return Object.assign({
    id: id,
    name: id.toUpperCase(),
    start_date: start,
    end_date: addDays(start, Math.max(0, duration - 1)),
    duration_days: duration,
    dependencies: deps || [],
  }, extra || {});
}

const sevenDay = schedule.createCalendar({ working_days: [0, 1, 2, 3, 4, 5, 6] });

/* ── Calendar and date arithmetic ─────────────────────────────────────── */
check("calendar: civil day round-trip", () => {
  const day = schedule.dayNumber("2026-12-31");
  assert.strictEqual(schedule.dateFromDay(day), "2026-12-31");
});

check("calendar: default week skips Saturday and Sunday", () => {
  const week = schedule.createCalendar();
  assert.strictEqual(week.isWorking(schedule.dayNumber("2026-01-02")), true);
  assert.strictEqual(week.isWorking(schedule.dayNumber("2026-01-03")), false);
  assert.strictEqual(week.isWorking(schedule.dayNumber("2026-01-04")), false);
});

check("calendar: declared holidays are skipped", () => {
  const cal = schedule.createCalendar({
    working_days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"],
    holidays: ["2026-01-05"],
  });
  const start = schedule.dayNumber("2026-01-02");
  assert.strictEqual(schedule.dateFromDay(cal.shift(start, 1)), "2026-01-06");
});

/* ── Link endpoints: FS, SS, FF, SF ───────────────────────────────────── */
const A = task("a", "2026-01-01", 3);
const B = task("b", "2026-01-06", 2);
const rangeStart = schedule.dayNumber("2025-12-31");
const layout = { rangeStart: rangeStart, pxPerDay: 40, rowHeight: 36, predIndex: 0, succIndex: 1 };

function geometry(type, lag) {
  return schedule.linkGeometry({
    pred: A,
    succ: B,
    dependency_type: type,
    lag_days: lag || 0,
  }, layout);
}

check("links: FS anchors predecessor finish to successor start", () => {
  const link = geometry("finish_to_start");
  assert.strictEqual(link.x1, 160);
  assert.strictEqual(link.x2, 240);
  assert.strictEqual(link.y1, 18);
  assert.strictEqual(link.y2, 54);
});

check("links: SS anchors start to start", () => {
  const link = geometry("start_to_start");
  assert.strictEqual(link.x1, 40);
  assert.strictEqual(link.x2, 240);
});

check("links: FF anchors finish to finish", () => {
  const link = geometry("finish_to_finish");
  assert.strictEqual(link.x1, 160);
  assert.strictEqual(link.x2, 320);
});

check("links: SF anchors predecessor start to successor finish", () => {
  const link = geometry("start_to_finish");
  assert.strictEqual(link.x1, 40);
  assert.strictEqual(link.x2, 320);
});

check("links: the four types produce four different SVGs", () => {
  const signatures = ["finish_to_start", "start_to_start", "finish_to_finish", "start_to_finish"]
    .map((type) => {
      const link = geometry(type);
      return link.x1 + ":" + link.x2;
    });
  assert.strictEqual(new Set(signatures).size, 4, signatures.join(" "));
});

check("links: signed lag is in the label", () => {
  assert.strictEqual(geometry("finish_to_start", 2).label, "FS +2");
  assert.strictEqual(geometry("finish_to_start", -1).label, "FS -1");
  assert.strictEqual(geometry("finish_to_start", 0).label, "FS");
});

check("links: legacy abbreviations normalize to the same type", () => {
  assert.strictEqual(schedule.normalizeType("SS"), "start_to_start");
  assert.strictEqual(schedule.normalizeType("start-to-finish"), "start_to_finish");
});

/* ── Forward pass, backward pass, float, lag, cycles ──────────────────── */

function run(tasks, options) {
  return schedule.schedule(tasks, Object.assign({ calendar: sevenDay, project_start: "2026-01-01" }, options || {}));
}

check("schedule: A 3d → B 2d FS is five days with zero float", () => {
  const result = run([
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
  ]);
  assert.strictEqual(result.spanDays, 5);
  assert.strictEqual(result.workingDays, 5);
  assert.strictEqual(result.tasks.a.earlyStartDate, "2026-01-01");
  assert.strictEqual(result.tasks.b.earlyStartDate, "2026-01-04");
  assert.strictEqual(result.tasks.b.earlyFinishDate, "2026-01-05");
  assert.strictEqual(result.tasks.a.totalFloatDays, 0);
  assert.strictEqual(result.tasks.b.totalFloatDays, 0);
  assert.strictEqual(result.tasks.a.isCritical, true);
  assert.strictEqual(result.tasks.b.isCritical, true);
});

check("schedule: +2 lag moves B and reports seven days", () => {
  const result = run([
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 2 }]),
  ]);
  assert.strictEqual(result.tasks.b.earlyStartDate, "2026-01-06");
  assert.strictEqual(result.tasks.b.earlyFinishDate, "2026-01-07");
  assert.strictEqual(result.spanDays, 7);
});

check("schedule: negative lag pulls B one day earlier", () => {
  const result = run([
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: -1 }]),
  ]);
  assert.strictEqual(result.tasks.b.earlyStartDate, "2026-01-03");
  assert.strictEqual(result.tasks.b.earlyFinishDate, "2026-01-04");
  assert.strictEqual(result.spanDays, 4);
});

check("schedule: SS lag starts both chains from the predecessor start", () => {
  const result = run([
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "start_to_start", lag_days: 2 }]),
  ]);
  assert.strictEqual(result.tasks.b.earlyStartDate, "2026-01-03");
  assert.strictEqual(result.tasks.b.earlyFinishDate, "2026-01-04");
});

check("schedule: FF lag aligns the successor finish", () => {
  const result = run([
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_finish", lag_days: 0 }]),
  ]);
  assert.strictEqual(result.tasks.b.earlyFinishDate, "2026-01-03");
  assert.strictEqual(result.tasks.b.earlyStartDate, "2026-01-02");
});

check("schedule: SF lag aligns the successor finish to the predecessor start", () => {
  const result = run([
    task("a", "2026-01-02", 3),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "start_to_finish", lag_days: 0 }]),
  ]);
  assert.strictEqual(result.tasks.b.earlyFinishDate, "2026-01-02");
  assert.strictEqual(result.tasks.b.earlyStartDate, "2026-01-01");
});

check("schedule: real calendar skips weekend and holiday", () => {
  const cal = schedule.createCalendar({
    working_days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"],
    holidays: ["2026-01-05"],
  });
  const result = schedule.schedule([
    task("a", "2026-01-02", 2),
    task("b", "2026-01-02", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
  ], { calendar: cal, project_start: "2026-01-02" });
  assert.strictEqual(result.tasks.a.earlyStartDate, "2026-01-02");
  assert.strictEqual(result.tasks.a.earlyFinishDate, "2026-01-06");
  assert.strictEqual(result.tasks.b.earlyStartDate, "2026-01-07");
  assert.strictEqual(result.tasks.b.earlyFinishDate, "2026-01-08");
});

check("schedule: equal parallel critical paths both have zero float", () => {
  const result = run([
    task("a", "2026-01-01", 2),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
    task("c", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
    task("d", "2026-01-01", 1, [
      { predecessor_id: "b", dependency_type: "finish_to_start", lag_days: 0 },
      { predecessor_id: "c", dependency_type: "finish_to_start", lag_days: 0 },
    ]),
  ]);
  ["a", "b", "c", "d"].forEach((id) => {
    assert.strictEqual(result.tasks[id].isCritical, true, id + " must be critical");
    assert.strictEqual(result.tasks[id].totalFloatDays, 0, id + " float");
  });
});

check("schedule: a side task reports the known slack and is not critical", () => {
  const result = run([
    task("a", "2026-01-01", 2),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
    task("e", "2026-01-01", 1, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
  ]);
  assert.strictEqual(result.tasks.e.totalFloatDays, 1);
  assert.strictEqual(result.tasks.e.isCritical, false);
});

check("schedule: cycles are reported instead of hanging", () => {
  const result = run([
    task("a", "2026-01-01", 2, [{ predecessor_id: "b", dependency_type: "finish_to_start", lag_days: 0 }]),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
  ]);
  assert.strictEqual(result.hasCycle, true);
  assert.strictEqual(result.cycleIds.length, 2);
  assert.strictEqual(result.tasks.a.isCritical, false);
});

check("schedule: a milestone has one day and follows its link", () => {
  const result = run([
    task("a", "2026-01-01", 3),
    task("m", "2026-01-01", 1, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }], {
      is_milestone: true,
    }),
  ]);
  assert.strictEqual(result.tasks.m.earlyStartDate, "2026-01-04");
  assert.strictEqual(result.tasks.m.earlyFinishDate, "2026-01-04");
  assert.strictEqual(result.tasks.m.isCritical, true);
});

/* ── Shipped Gantt renderer ───────────────────────────────────────────── */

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
    parseInt,
    parseFloat,
    isNaN,
    setTimeout,
    clearTimeout,
    document: doc,
    gbFormatDate: () => "date",
    gbT: (key, fallback, params) => fallback && String(fallback).replace(/\{\s*\$?([^{}]+?)\s*\}/g,
      (token, name) => Object.prototype.hasOwnProperty.call(params || {}, name) ? params[name] : token),
    fetch: () => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve([]) }),
  }, extra || {});
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  return sandbox;
}

function insert(doc, tag, attrs, parent) {
  const node = doc.createElement(tag);
  Object.keys(attrs || {}).forEach((key) => node.setAttribute(key, attrs[key]));
  (parent || doc.body).appendChild(node);
  return node;
}

function buildGanttDoc() {
  const doc = createDocument();
  insert(doc, "div", { id: "gantt-timeline-header" });
  insert(doc, "div", { id: "gantt-chart-body", class: "gantt-chart-body" });
  const critical = insert(doc, "input", { id: "show-critical", type: "checkbox" });
  critical.checked = true;
  return doc;
}

function loadGantt() {
  const doc = buildGanttDoc();
  const sandbox = makeSandbox(doc);
  ["botui/ui/suite/project/project-schedule-calendar.js",
    "botui/ui/suite/project/project-schedule.js",
    "botui/ui/suite/project/project-gantt.js"].forEach((file) => {
    vm.runInContext(read(file), sandbox, { filename: path.basename(file) });
  });
  return { doc, sandbox };
}

const linkTasks = [
  task("a", "2026-01-01", 3),
  task("b", "2026-01-06", 2, [
    { predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 2 },
    { predecessor_id: "a", dependency_type: "start_to_start", lag_days: 2 },
    { predecessor_id: "a", dependency_type: "finish_to_finish", lag_days: 2 },
    { predecessor_id: "a", dependency_type: "start_to_finish", lag_days: 2 },
  ]),
];

check("gantt: renders one arrow per typed dependency", () => {
  const { doc, sandbox } = loadGantt();
  sandbox.currentProjectData = { settings: { working_days: [0, 1, 2, 3, 4, 5, 6] } };
  sandbox.renderGantt(linkTasks, "day");
  const body = doc.getElementById("gantt-chart-body");
  assert.strictEqual(body.querySelectorAll("g.gantt-arrow").length, 4, body.innerHTML);
});

check("gantt: arrows show FS, SS, FF, SF and signed lag", () => {
  const { doc, sandbox } = loadGantt();
  sandbox.currentProjectData = { settings: { working_days: [0, 1, 2, 3, 4, 5, 6] } };
  sandbox.renderGantt(linkTasks, "day");
  const html = doc.getElementById("gantt-chart-body").innerHTML;
  ["FS +2", "SS +2", "FF +2", "SF +2"].forEach((label) => {
    assert(html.indexOf(">" + label + "<") >= 0, label + " missing: " + html);
  });
});

check("gantt: SVG endpoints follow the selected dependency type", () => {
  const { doc, sandbox } = loadGantt();
  sandbox.currentProjectData = { settings: { working_days: [0, 1, 2, 3, 4, 5, 6] } };
  sandbox.renderGantt(linkTasks, "day");
  const arrows = doc.getElementById("gantt-chart-body").querySelectorAll("g.gantt-arrow");
  const endpoints = {};
  arrows.forEach((arrow) => {
    const label = arrow.querySelector("text").textContent.trim();
    const path = arrow.querySelector(".gantt-arrow-line").getAttribute("d");
    const match = String(path).match(/^M\s+([-\d.]+)\s+[-\d.]+\s+C\s+.*,\s*([-\d.]+)\s+[-\d.]+$/);
    assert(match, "unreadable path " + path);
    endpoints[label] = [Number(match[1]), Number(match[2])];
  });
  assert.deepStrictEqual(endpoints["FS +2"], [160, 240], JSON.stringify(endpoints));
  assert.deepStrictEqual(endpoints["SS +2"], [40, 240], JSON.stringify(endpoints));
  assert.deepStrictEqual(endpoints["FF +2"], [160, 320], JSON.stringify(endpoints));
  assert.deepStrictEqual(endpoints["SF +2"], [40, 320], JSON.stringify(endpoints));
});

check("gantt: project working_days reach the renderer schedule", () => {
  const { sandbox } = loadGantt();
  sandbox.currentProjectData = {
    settings: { working_days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"] },
  };
  const result = sandbox.ganttSchedule([
    task("a", "2026-01-02", 2),
    task("b", "2026-01-02", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
  ]);
  assert.strictEqual(result.tasks.a.earlyFinishDate, "2026-01-05");
  assert.strictEqual(result.tasks.b.earlyStartDate, "2026-01-06");
});

check("gantt: arrows carry an accessible description with lag", () => {
  const { doc, sandbox } = loadGantt();
  sandbox.currentProjectData = { settings: { working_days: [0, 1, 2, 3, 4, 5, 6] } };
  sandbox.renderGantt(linkTasks, "day");
  const arrows = doc.getElementById("gantt-chart-body").querySelectorAll("g.gantt-arrow");
  arrows.forEach((arrow) => {
    const label = arrow.getAttribute("aria-label");
    assert(label && label.indexOf("Lag +2d") >= 0, label);
    assert(arrow.querySelector("title"), "missing <title>");
  });
});

check("gantt: computed criticality styles the bars (server flag absent)", () => {
  const { doc, sandbox } = loadGantt();
  sandbox.currentProjectData = { settings: { working_days: [0, 1, 2, 3, 4, 5, 6] } };
  sandbox.renderGantt([
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
  ], "day");
  assert.strictEqual(doc.getElementById("gantt-chart-body").querySelectorAll(".gantt-bar.critical").length, 2);
});

check("gantt: toggling critical off keeps every row visible", () => {
  const { doc, sandbox } = loadGantt();
  sandbox.currentProjectData = { settings: { working_days: [0, 1, 2, 3, 4, 5, 6] } };
  vm.runInContext(read("botui/ui/suite/project/project-state_a.js"), sandbox, { filename: "project-state_a.js" });
  sandbox.renderGantt([
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
  ], "day");
  const body = doc.getElementById("gantt-chart-body");
  const rows = body.querySelectorAll(".gantt-bar").length;
  assert.strictEqual(body.getAttribute("data-show-critical"), "true");
  doc.getElementById("show-critical").checked = false;
  sandbox.toggleCriticalPath();
  assert.strictEqual(body.getAttribute("data-show-critical"), "false");
  assert.strictEqual(body.querySelectorAll(".gantt-bar").length, rows);
  assert.strictEqual(body.querySelectorAll(".gantt-bar[style*='display: none']").length, 0);
});

check("gantt: zoom changes scale without changing the row count", () => {
  const { doc, sandbox } = loadGantt();
  sandbox.currentProjectData = { settings: { working_days: [0, 1, 2, 3, 4, 5, 6] } };
  sandbox.renderGantt([
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
  ], "day");
  const body = doc.getElementById("gantt-chart-body");
  const dayRows = body.querySelectorAll(".gantt-row").length;
  const dayWidth = body.style.width;
  sandbox.renderGantt([
    task("a", "2026-01-01", 3),
    task("b", "2026-01-01", 2, [{ predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }]),
  ], "month");
  assert.strictEqual(body.querySelectorAll(".gantt-row").length, dayRows);
  assert.notStrictEqual(body.style.width, dayWidth);
});

console.log(`\nissue 3745: ${passed} passed, ${failed} failed`);
if (failures.length) {
  console.error("\nFailures:");
  failures.forEach((failure) => console.error(" - " + failure));
}
process.exit(failed === 0 ? 0 : 1);
