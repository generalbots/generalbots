#!/usr/bin/env node
"use strict";

/*
 * #4088 — resource overload simulation and its effect on the critical path.
 *
 * The fixture is one work resource at 50% of an 8-hour day with two 3-hour
 * assignments on Monday (6h assigned, 4h available, 2h over). One task has
 * two working days of float, the other is critical, and a milestone closes
 * the chain. Previewing the move must clear the overload without touching
 * the milestone; moving the critical work must report the delay instead.
 *
 * Run: node botui/ui/suite/tests/issue_4088_project_load_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const fixture = JSON.parse(read("botui/ui/suite/tests/fixtures/project/load_4088.json"));
const core = require(path.join(__dirname, "../project/project-simulation-preview.js"));
const view = require(path.join(__dirname, "../project/project-simulation-view.js"));

const IDS = {
  ana: fixture.resources[0].id,
  design: fixture.tasks[0].id,
  build: fixture.tasks[1].id,
  launch: fixture.tasks[2].id,
  review: fixture.tasks[3].id,
};
const MONDAY = "2026-01-05";
const TUESDAY = "2026-01-06";
const NEXT_MONDAY = "2026-01-12";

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

function clone(value) {
  return JSON.parse(JSON.stringify(value));
}

function options(extra) {
  return Object.assign({
    revision: "rev-1",
    working_days: fixture.working_days,
    hours_per_day: fixture.hours_per_day,
    project_start: fixture.project_start,
  }, extra || {});
}

function simulate(tasks, resources, assignments, extra) {
  return core.simulate(
    tasks || fixture.tasks,
    resources || fixture.resources,
    assignments || fixture.assignments,
    options(extra)
  );
}

function preview(move, extra) {
  return core.previewMove(fixture.tasks, fixture.resources, fixture.assignments,
    options(extra), move);
}

function mondayRow(model) {
  return model.rows.find((row) => row.date === MONDAY);
}

/* ── Dated workload ───────────────────────────────────────────────────── */
check("fixture: Monday shows 6h assigned against 4h capacity and 2h over", () => {
  const model = simulate();
  const row = mondayRow(model);
  assert(row, "missing Monday row");
  assert.strictEqual(row.allocated, 6);
  assert.strictEqual(row.capacity, 4);
  assert.strictEqual(row.overload, 2);
  assert.strictEqual(row.remaining, 0);
  assert.deepStrictEqual(row.tasks.map((task) => task.id).sort(), [IDS.design, IDS.review].sort());
  assert.strictEqual(model.overload_days, 1);
  assert.strictEqual(model.sums.overload, 2);
});

check("capacity: 50% of an 8-hour working day is four hours", () => {
  const calendar = core.simulate([], [], [], options()).calendar;
  const day = core.simulate([], [], [], options()).calendar.snap(
    new Date(Date.UTC(2026, 0, 5)).getTime() / 86400000
  );
  assert.strictEqual(core.dayCapacity(calendar, fixture.resources[0], day, {}, 8), 4);
});

check("contributors identify both assignments behind the overload", () => {
  const list = core.contributors(simulate());
  const names = list.map((item) => item.task_name).sort();
  assert.deepStrictEqual(names, ["Design", "Review"]);
  assert.strictEqual(list[0].overload, 2);
});

check("a split allocation is counted once per task and day", () => {
  const assignments = fixture.assignments.concat([
    clone(fixture.assignments[0]),
    clone(fixture.assignments[0]),
  ]);
  const row = mondayRow(simulate(fixture.tasks, fixture.resources, assignments));
  assert.strictEqual(row.allocated, 6, "duplicate Review rows must not add hours");
  assert.strictEqual(row.overload, 2);
});

check("effort spread over several working days is divided by the days", () => {
  const assignments = [{
    id: "split",
    task_id: IDS.review,
    resource_id: IDS.ana,
    units: 50,
    work_hours: 3,
    start_date: MONDAY,
    end_date: TUESDAY,
  }];
  const model = simulate(fixture.tasks, fixture.resources, assignments);
  assert.strictEqual(mondayRow(model).allocated, 1.5);
  assert.strictEqual(model.rows.find((row) => row.date === TUESDAY).allocated, 1.5);
});

check("a holiday has no capacity and the assignment stays over", () => {
  const row = mondayRow(simulate(undefined, undefined, undefined, { holidays: [MONDAY] }));
  assert.strictEqual(row.capacity, 0);
  assert.strictEqual(row.overload, 6);
  assert.strictEqual(row.reason, "holiday");
});

check("time off removes the capacity without rewriting the assignments", () => {
  const resources = [Object.assign(clone(fixture.resources[0]), { unavailable: [MONDAY] })];
  const row = mondayRow(simulate(fixture.tasks, resources));
  assert.strictEqual(row.capacity, 0);
  assert.strictEqual(row.overload, 6);
  assert.strictEqual(row.reason, "time-off");
});

check("weekend-only effort stays visible as a zero-capacity overload", () => {
  const assignments = [{
    id: "weekend",
    task_id: IDS.review,
    resource_id: IDS.ana,
    units: 50,
    work_hours: 3,
    start_date: "2026-01-10",
    end_date: "2026-01-10",
  }];
  const model = simulate(fixture.tasks, fixture.resources, assignments);
  assert.strictEqual(model.rows.length, 1);
  assert.strictEqual(model.rows[0].date, "2026-01-10");
  assert.strictEqual(model.rows[0].capacity, 0);
  assert.strictEqual(model.rows[0].allocated, 3);
  assert.strictEqual(model.rows[0].overload, 3);
  assert.strictEqual(model.rows[0].reason, "weekend");
});

check("a missing estimate is unknown, never zero", () => {
  const assignments = fixture.assignments.concat([{
    id: "unknown",
    task_id: IDS.launch,
    resource_id: IDS.ana,
    units: 0,
    work_hours: 0,
    start_date: MONDAY,
    end_date: MONDAY,
  }]);
  const model = simulate(fixture.tasks, fixture.resources, assignments);
  const row = mondayRow(model);
  assert.strictEqual(row.unknown, true);
  assert.strictEqual(row.allocated, 6, "unknown effort must not be counted as zero work");
  assert.deepStrictEqual(model.unknown_tasks, [IDS.launch]);
});

/* ── Preview: float versus critical work ──────────────────────────────── */
check("preview: moving the flexible work clears Monday without moving the milestone", () => {
  const result = preview({ task_id: IDS.review, to_date: TUESDAY });
  assert.strictEqual(result.status, "feasible");
  assert.strictEqual(result.feasible, true);
  assert.strictEqual(result.load.before.total, 2);
  assert.strictEqual(result.load.after.total, 0);
  assert.strictEqual(result.milestone.before.date, NEXT_MONDAY);
  assert.strictEqual(result.milestone.after.date, NEXT_MONDAY);
  assert.strictEqual(result.milestone.delayed, false);
  assert.deepStrictEqual(result.move.from_date, MONDAY);
  assert.deepStrictEqual(result.move.to_date, TUESDAY);
  const impacted = result.impacted_tasks.find((task) => task.id === IDS.review);
  assert(impacted, "Review must be identified as impacted");
  assert.strictEqual(impacted.before.earlyStart, MONDAY);
  assert.strictEqual(impacted.after.earlyStart, TUESDAY);
  assert(impacted.before.totalFloat >= 2, "fixture gives Review two days of float");
  assert(impacted.after.totalFloat >= 1, "the move stays inside the remaining float");
  assert.strictEqual(result.critical_changed, false);
});

check("preview: moving the critical work clears the overload but delays the milestone", () => {
  const result = preview({ task_id: IDS.design, to_date: TUESDAY });
  assert.strictEqual(result.status, "delay");
  assert.strictEqual(result.feasible, false);
  assert.strictEqual(result.load.after.total, 0);
  assert.strictEqual(result.milestone.before.date, NEXT_MONDAY);
  assert.strictEqual(result.milestone.after.date, "2026-01-13");
  assert.strictEqual(result.milestone.delayed, true);
  const ids = result.impacted_tasks.map((task) => task.id);
  [IDS.design, IDS.build, IDS.launch].forEach((id) => {
    assert(ids.indexOf(id) !== -1, id + " must be impacted");
  });
  assert.strictEqual(result.violated_dependencies.length, 0);
});

check("preview: moving a successor before its predecessor is blocked and explained", () => {
  const result = preview({ task_id: IDS.build, to_date: MONDAY });
  assert.strictEqual(result.status, "blocked");
  assert.strictEqual(result.feasible, false);
  assert.strictEqual(result.violated_dependencies.length, 1);
  const violation = result.violated_dependencies[0];
  assert.strictEqual(violation.predecessor_id, IDS.design);
  assert.strictEqual(violation.requested, MONDAY);
  assert.strictEqual(violation.required, "2026-01-08");
});

check("preview: missing estimates make the verdict unknown, not feasible", () => {
  const assignments = fixture.assignments.concat([{
    id: "unknown",
    task_id: IDS.launch,
    resource_id: IDS.ana,
    units: 0,
    work_hours: 0,
    start_date: MONDAY,
    end_date: MONDAY,
  }]);
  const result = core.previewMove(fixture.tasks, fixture.resources, assignments,
    options(), { task_id: IDS.review, to_date: TUESDAY });
  assert.strictEqual(result.status, "unknown");
  assert.strictEqual(result.feasible, false);
});

check("preview: a dependency cycle is rejected instead of labelled feasible", () => {
  const tasks = [
    { id: "a", name: "A", start_date: MONDAY, duration_days: 2, dependencies: [
      { predecessor_id: "b", dependency_type: "finish_to_start", lag_days: 0 }] },
    { id: "b", name: "B", start_date: MONDAY, duration_days: 2, dependencies: [
      { predecessor_id: "a", dependency_type: "finish_to_start", lag_days: 0 }] },
  ];
  const assignments = [{
    id: "cycle", task_id: "a", resource_id: IDS.ana, units: 50, work_hours: 3,
    start_date: MONDAY, end_date: MONDAY,
  }];
  const result = core.previewMove(tasks, fixture.resources, assignments, options(),
    { task_id: "a", to_date: TUESDAY });
  assert.strictEqual(result.status, "cycle");
  assert.strictEqual(result.feasible, false);
});

check("preview: a non-working target is snapped and disclosed", () => {
  const result = preview({ task_id: IDS.review, to_date: "2026-01-11" });
  assert.strictEqual(result.move.snapped, true);
  assert.strictEqual(result.move.to_date, NEXT_MONDAY);
});

check("preview: the revision invalidates a stale comparison", () => {
  const result = preview({ task_id: IDS.review, to_date: TUESDAY });
  assert.strictEqual(core.isStale(result, "rev-1"), false);
  assert.strictEqual(core.isStale(result, "rev-2"), true);
  assert.strictEqual(core.isStale(null, "rev-1"), true);
});

/* ── Read-only rendering ──────────────────────────────────────────────── */
check("table: renders assigned, available and over per person and day", () => {
  const html = view.renderLoadTable(simulate());
  assert(html.indexOf("project-load-row is-over") !== -1, html);
  assert(html.indexOf("Workload by person and day") !== -1, html);
  assert(html.indexOf("6h") !== -1 && html.indexOf("4h") !== -1, html);
  assert(html.indexOf("project-load-over is-over") !== -1, html);
  assert(html.indexOf(">Design") !== -1 && html.indexOf(">Review") !== -1, html);
  assert(!/>project-load-[a-z-]+</.test(html), "a raw catalogue key leaked into the table");
});

check("table: unknown estimates and non-working days carry a badge", () => {
  const assignments = fixture.assignments.concat([{
    id: "unknown", task_id: IDS.launch, resource_id: IDS.ana, units: 0, work_hours: 0,
    start_date: MONDAY, end_date: MONDAY,
  }]);
  const html = view.renderLoadTable(simulate(fixture.tasks, fixture.resources, assignments));
  assert(html.indexOf("Missing estimate") !== -1, html);
  const holiday = view.renderLoadTable(simulate(undefined, undefined, undefined,
    { holidays: [MONDAY] }));
  assert(holiday.indexOf(">Holiday<") !== -1, holiday);
});

check("preview: renders the verdict, milestone and impacted tasks", () => {
  const html = view.renderPreview(preview({ task_id: IDS.review, to_date: TUESDAY }));
  assert(html.indexOf('data-status="feasible"') !== -1, html);
  assert(html.indexOf("Feasible") !== -1, html);
  assert(html.indexOf("Milestone") !== -1 && html.indexOf(NEXT_MONDAY) !== -1, html);
  assert(html.indexOf("Impacted tasks") !== -1 && html.indexOf("Review") !== -1, html);
  assert(html.indexOf("Total float") !== -1, html);
  assert(!/>project-load-[a-z-]+</.test(html), "a raw catalogue key leaked into the preview");
});

check("preview: the critical move says it delays the milestone", () => {
  const html = view.renderPreview(preview({ task_id: IDS.design, to_date: TUESDAY }));
  assert(html.indexOf('data-status="delay"') !== -1, html);
  assert(html.indexOf("Delays the milestone") !== -1, html);
});

check("preview: a stale result renders the discard notice, not dates", () => {
  const html = view.renderStale();
  assert(html.indexOf("discarded because the project changed") !== -1, html);
  assert(html.indexOf("2026-") === -1, html);
});

check("panel: mounts inside the resource container and previews from the controls", () => {
  const doc = createDocument();
  const container = doc.createElement("div");
  container.setAttribute("id", "resource-container");
  doc.body.appendChild(container);
  const sandbox = {
    console, Date, Math, JSON, Object, Array, String, Number, Boolean, Error,
    isFinite, isNaN, parseInt, parseFloat, setTimeout, Promise, encodeURIComponent,
    document: doc,
    gbT: (key, fallback) => fallback,
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  ["project-schedule-calendar.js", "project-schedule.js", "project-simulation.js",
    "project-simulation-preview.js", "project-simulation-view.js"].forEach((file) => {
    vm.runInContext(read("botui/ui/suite/project/" + file), sandbox, { filename: file });
  });
  const state = {
    revision: "rev-1",
    tasks: fixture.tasks,
    resources: fixture.resources,
    assignments: fixture.assignments,
    options: options(),
    model: simulate(),
  };
  sandbox.ProjectResourceSimulation.mount(container, state);
  const section = container.querySelector(".project-load");
  assert(section, "panel not mounted");
  assert.strictEqual(container.querySelectorAll(".project-load").length, 1);
  assert.strictEqual(section.querySelectorAll(".project-load-row").length, 1);
  assert.strictEqual(section.querySelectorAll(".project-load-row.is-over").length, 1);
  section.querySelector("#project-load-candidate").value = IDS.review;
  section.querySelector("#project-load-target").value = TUESDAY;
  section.querySelector("#project-load-preview-btn").click();
  const preview = section.querySelector("#project-load-preview").textContent;
  assert(preview.indexOf("Feasible") !== -1, preview);
  assert(preview.indexOf(NEXT_MONDAY) !== -1, preview);
  section.querySelector("#project-load-discard-btn").click();
  assert.strictEqual(section.querySelector("#project-load-preview").textContent, "");
});

/* ── Contract and catalogue coverage ──────────────────────────────────── */
check("read-only: the simulation core and preview never call the network", () => {
  ["project-simulation.js", "project-simulation-preview.js"].forEach((file) => {
    const source = read("botui/ui/suite/project/" + file);
    assert(!/\bfetch\s*\(/.test(source), file + " must stay pure");
    assert(!/XMLHttpRequest/.test(source), file + " must stay pure");
    assert(!/method\s*:/.test(source), file + " must not issue writes");
  });
});

check("read-only: the view only issues GET reads", () => {
  const source = read("botui/ui/suite/project/project-simulation-view.js");
  assert(!/method\s*:\s*["'](POST|PUT|PATCH|DELETE)/.test(source), "view must not write");
  assert(/fetchJson\("\/api\/tasks\//.test(source), "assignments are read per task");
});

check("shell: the panel ships its module, view and stylesheet after the state module", () => {
  const html = read("botui/ui/suite/project/project.html");
  const state = html.indexOf("project-state_a.js");
  assert(html.indexOf("project-simulation.js") > state, "core loads after the state module");
  assert(html.indexOf("project-simulation-preview.js") > state, "preview loads after the state module");
  assert(html.indexOf("project-simulation-view.js") > state, "view loads after the state module");
  assert(html.indexOf("project-simulation.css") !== -1, "stylesheet is linked");
});

check("css: the responsive grid and 44px controls use identity tokens", () => {
  const css = read("botui/ui/suite/project/project-simulation.css").replace(/\/\*[\s\S]*?\*\//g, "");
  assert(css.indexOf("repeat(auto-fit, minmax(min(100%, 18rem), 1fr))") !== -1, css);
  assert(css.indexOf("min-height: 44px") !== -1, css);
  assert(css.indexOf("overflow-x: auto") !== -1, css);
  assert(!/#[0-9a-fA-F]{3,6}\b/.test(css), "hardcoded colors are forbidden");
  assert(css.indexOf("var(--id-focus)") !== -1, css);
});

const LOAD_KEYS = [
  "project-load-title", "project-load-hint", "project-load-total-over",
  "project-load-over-days", "project-load-missing", "project-load-hours",
  "project-load-resource", "project-load-day", "project-load-assigned",
  "project-load-available", "project-load-over", "project-load-tasks",
  "project-load-empty", "project-load-table-caption", "project-load-reason-holiday",
  "project-load-reason-time-off", "project-load-reason-weekend",
  "project-load-candidate", "project-load-target", "project-load-preview-action",
  "project-load-discard", "project-load-select-empty", "project-load-status-feasible",
  "project-load-status-overload", "project-load-status-blocked", "project-load-status-delay",
  "project-load-status-unknown", "project-load-status-cycle", "project-load-status-invalid",
  "project-load-preview-title", "project-load-milestone", "project-load-load-line",
  "project-load-violation", "project-load-snapped", "project-load-critical-changed",
  "project-load-impacted", "project-load-task", "project-load-before",
  "project-load-after", "project-load-stale",
];

check("catalogues: all ten locales carry every new key", () => {
  ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach((locale) => {
    const text = read("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
    LOAD_KEYS.forEach((key) => {
      assert(new RegExp("^" + key + " = ", "m").test(text), locale + " misses " + key);
    });
  });
});

check("catalogues: English and pt-BR keep long labels and matching placeholders", () => {
  const english = read("botlib/locales/en/ui-apps-runtime.ftl");
  const portuguese = read("botlib/locales/pt-BR/ui-apps-runtime.ftl");
  assert(english.indexOf("project-load-hint = Temporary preview — nothing is saved") !== -1);
  assert(portuguese.indexOf("project-load-hint = Prévia temporária — nada é salvo") !== -1);
  [english, portuguese].forEach((text) => {
    ["$task", "$requested", "$predecessor", "$required"].forEach((token) => {
      assert(text.indexOf("{ " + token + " }") !== -1, token);
    });
    assert(text.indexOf("project-load-hours = { $hours }") !== -1, "$hours");
  });
});

console.log(`\nissue 4088: ${passed} passed, ${failed} failed`);
if (failures.length) {
  console.error("\nFailures:");
  failures.forEach((failure) => console.error(" - " + failure));
}
process.exit(failed === 0 ? 0 : 1);
