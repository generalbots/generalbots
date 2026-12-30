#!/usr/bin/env node
"use strict";
/*
 * #4828 — offline parity for Project task-sheet paste and Gantt drag preview.
 *
 * 1. Project clipboard paste delegates to the shared #4836 GBTabularText
 *    decoder (no unbounded duplicate parser) and refuses safely when the
 *    decoder is missing or an input exceeds #4836 bounds.
 * 2. TSV/CSV rectangles decode identically through GBTabularText, the Sheet
 *    paste plan fallback and Project parseClipboardText/handlePaste.
 * 3. Refused paste/predecessor edits send no task update payloads and leave
 *    task dates, actuals and baselines untouched.
 * 4. Gantt drag preview matches the Rust PreviewRefusal codes for standard
 *    calendar days, holidays, reversed ranges and unsupported constraints.
 *
 * Run: node botui/ui/suite/tests/issue_4828_project_paste_gantt_parity_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const PROJECT = path.join(SUITE, "project");
const TABULAR = require(path.join(SUITE, "js", "tabular-text.js"));
const PLAN = require(path.join(SUITE, "sheet", "js", "sheet-paste-plan.js"));

const script = (dir, name) => fs.readFileSync(path.join(dir, name), "utf8");
const plain = (value) => JSON.parse(JSON.stringify(value));

function makeProjectContext(options) {
  options = options || {};
  const tasks = options.tasks ? plain(options.tasks) : [];
  const statuses = [];
  const renders = [];
  const requests = [];
  const state = {
    tasks: tasks,
    selected: { row: options.selectedRow || 0, col: options.selectedCol || 0 },
    selectedTaskId: null,
    selectedIds: {},
    collapsed: {},
    editing: null,
    cellErrors: {},
    undo: [],
    redo: []
  };
  const context = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number, Error,
    isFinite, isNaN, parseInt, parseFloat, encodeURIComponent, decodeURIComponent,
    setTimeout, clearTimeout
  };
  context.window = context;
  context.globalThis = context;
  context.document = {
    readyState: "loading",
    cookie: "",
    addEventListener() {},
    getElementById() { return null; },
    createElement() {
      const attrs = Object.create(null);
      return {
        className: "", textContent: "", innerHTML: "", style: {},
        classList: { add() {}, remove() {} },
        setAttribute(k, v) { attrs[k] = String(v); },
        removeAttribute(k) { delete attrs[k]; },
        getAttribute(k) { return attrs[k] == null ? null : attrs[k]; },
        appendChild() {}, querySelector() { return null; }
      };
    }
  };
  context.ProjectTaskSheet = {
    COLUMNS: ["id", "indicators", "mode", "wbs", "name", "duration",
      "start", "finish", "predecessors", "resources", "progress"],
    EDITABLE: {
      wbs: true, name: true, duration: true, start: true,
      finish: true, predecessors: true, progress: true
    },
    state: state,
    visibleRows() {
      return tasks.map((task, index) => ({
        task, index, displayId: index + 1, level: 1, isSummary: false
      }));
    },
    selectedTask() { return tasks[state.selected.row] || null; },
    setStatus(message, tone) { statuses.push({ message: String(message), tone: tone || "" }); },
    cellKey(taskId, field) { return String(taskId) + ":" + String(field); },
    render(list) { renders.push(plain(list)); },
    focusSelected() {},
    moveSelection() {},
    bind() {},
    predecessorText() { return ""; }
  };
  context.currentProjectId = options.projectId || "project-4828";
  context.currentTasks = tasks;
  context.currentProjectData = {
    revision: 1,
    settings: { hours_per_day: 8 },
    status_date: "2026-09-09"
  };
  context.projectToday = () => "2026-09-07";
  if (options.decoder !== false) context.GBTabularText = TABULAR;
  context.GBSheetPastePlan = PLAN;
  context.fetch = function (url, init) {
    const method = String((init && init.method) || "GET");
    const body = init && init.body ? JSON.parse(init.body) : null;
    requests.push({ url: String(url), method, body });
    let data = { ok: true };
    if (method === "POST" && /\/tasks$/.test(String(url))) {
      data = Object.assign({ id: "created-4828" }, body || {});
    } else if (method === "PUT" && /\/tasks\//.test(String(url))) {
      const id = decodeURIComponent(String(url).split("/tasks/")[1]);
      data = Object.assign({ id }, body || {});
    }
    return Promise.resolve({
      ok: true,
      status: 200,
      text: () => Promise.resolve(JSON.stringify(data))
    });
  };
  vm.createContext(context);
  vm.runInContext(script(PROJECT, "project-schedule-calendar.js"), context,
    { filename: "project-schedule-calendar.js" });
  vm.runInContext(script(PROJECT, "project-schedule.js"), context,
    { filename: "project-schedule.js" });
  vm.runInContext(script(PROJECT, "project-task-sheet-edit.js"), context,
    { filename: "project-task-sheet-edit.js" });
  return { context, tasks, statuses, requests, renders, state };
}

function pasteEvent(text) {
  let prevented = false;
  return {
    clipboardData: {
      getData(type) {
        if (type === "text/plain" || type === "Text") return text;
        return "";
      }
    },
    preventDefault() { prevented = true; },
    get prevented() { return prevented; }
  };
}

function task(id, name, extra) {
  return Object.assign({
    id: id,
    name: name,
    wbs: id,
    start_date: "2026-09-07",
    end_date: "2026-09-08",
    startDate: "2026-09-07",
    endDate: "2026-09-08",
    duration_days: 2,
    percent_complete: 10,
    outline_level: 1,
    is_milestone: false,
    is_summary: false,
    dependencies: [],
    actual_start_date: "2026-09-07",
    actual_end_date: "2026-09-08",
    baseline_start_date: "2026-09-07",
    baseline_end_date: "2026-09-08"
  }, extra || {});
}

function updateRequests(requests) {
  return requests.filter((request) => request.method === "PUT" || request.method === "POST");
}

function withoutRevision(body) {
  const copy = Object.assign({}, body);
  delete copy.base_revision;
  return copy;
}

function testDecoderParityAndBounds() {
  assert.strictEqual(TABULAR.MAX_BYTES, 512 * 1024);
  assert.strictEqual(TABULAR.MAX_CELLS, 10000);
  assert.strictEqual(TABULAR.MAX_DIMENSION, 10000);
  assert.strictEqual(PLAN.MAX_CELLS, 10000);
  assert.strictEqual(PLAN.MAX_DIMENSION, 10000);

  const samples = [
    {
      name: "TSV empty middle and trailing cells with CRLF",
      text: "a\t\tb\r\nc\t",
      rows: [["a", "", "b"], ["c", ""]]
    },
    {
      name: "CSV quoted commas/quotes and empty trailing cell",
      text: "\"a,b\",\"c\"\"d\",\r\nx,y,\r\n\"line1\nline2\",z",
      rows: [["a,b", "c\"d", ""], ["x", "y", ""], ["line1\nline2", "z"]]
    },
    {
      name: "ragged widths",
      text: "a\tb\tc\nx\ny\tz",
      rows: [["a", "b", "c"], ["x"], ["y", "z"]]
    },
    {
      name: "quoted tabs and quotes",
      text: "\"a\tb\"\t\"say \"\"hi\"\"\"",
      rows: [["a\tb", "say \"hi\""]]
    },
    {
      name: "one trailing empty row ignored",
      text: "x\ty\n\n",
      rows: [["x", "y"]]
    }
  ];
  samples.forEach((sample) => {
    const expected = sample.rows;
    assert.deepStrictEqual(TABULAR.decode(sample.text), expected, sample.name + " shared decoder");
    assert.deepStrictEqual(PLAN.decodeText(sample.text), expected, sample.name + " sheet mirror");
    const outcome = PLAN.decodeTextOutcome(sample.text);
    assert.strictEqual(outcome.status, "ok", sample.name + " outcome status");
    assert.deepStrictEqual(outcome.rows, expected, sample.name + " outcome rows");
    const harness = makeProjectContext();
    const edit = harness.context.ProjectTaskSheetEdit;
    assert.deepStrictEqual(plain(edit.parseClipboardText(sample.text)), expected, sample.name + " project parse");
    assert.strictEqual(harness.statuses.length, 0, sample.name + " accepted without error status");
  });

  const tooLarge = "a".repeat(TABULAR.MAX_BYTES + 1);
  const tooLargeSafe = TABULAR.decodeSafe(tooLarge);
  assert.strictEqual(tooLargeSafe.ok, false);
  assert.strictEqual(tooLargeSafe.code, "too-large");
  assert.deepStrictEqual(tooLargeSafe.rows, []);
  const tooLargePlan = PLAN.decodeTextOutcome(tooLarge);
  assert.strictEqual(tooLargePlan.status, "refused");
  assert.strictEqual(tooLargePlan.code, "too-large");
  assert.strictEqual(tooLargePlan.detail, tooLargeSafe.message);
  let harness = makeProjectContext();
  assert.deepStrictEqual(plain(harness.context.ProjectTaskSheetEdit.parseClipboardText(tooLarge)), []);
  assert.strictEqual(harness.statuses.length, 1);
  assert.strictEqual(harness.statuses[0].tone, "error");
  assert.strictEqual(harness.statuses[0].message, tooLargeSafe.message);

  const tooManyCells = "a\t".repeat(TABULAR.MAX_CELLS) + "a";
  const cellsSafe = TABULAR.decodeSafe(tooManyCells);
  assert.strictEqual(cellsSafe.ok, false);
  assert.strictEqual(cellsSafe.code, "over-budget");
  const cellsPlan = PLAN.decodeTextOutcome(tooManyCells);
  assert.strictEqual(cellsPlan.status, "refused");
  assert.strictEqual(cellsPlan.code, "over-budget");
  assert.strictEqual(cellsPlan.detail, cellsSafe.message);
  harness = makeProjectContext();
  assert.deepStrictEqual(plain(harness.context.ProjectTaskSheetEdit.parseClipboardText(tooManyCells)), []);
  assert.strictEqual(harness.statuses[0].message, cellsSafe.message);

  const tooManyRows = "a\n".repeat(TABULAR.MAX_DIMENSION + 1);
  assert.strictEqual(TABULAR.decodeSafe(tooManyRows).code, "over-budget");
  assert.strictEqual(PLAN.decodeTextOutcome(tooManyRows).code, "over-budget");

  // Missing shared decoder: safe refusal, never an unbounded local parser.
  harness = makeProjectContext({ tasks: [task("task-1", "One")], decoder: false });
  const edit = harness.context.ProjectTaskSheetEdit;
  assert.deepStrictEqual(plain(edit.parseClipboardText("Alpha\tBeta")), []);
  assert.strictEqual(harness.statuses.length, 1);
  assert.strictEqual(harness.statuses[0].tone, "error");
  assert.match(harness.statuses[0].message, /decoder/i);
  const before = JSON.stringify(harness.tasks);
  const missingEvent = pasteEvent("Alpha\tBeta");
  edit.handlePaste(missingEvent);
  assert.strictEqual(missingEvent.prevented, true);
  assert.strictEqual(JSON.stringify(harness.tasks), before);
  assert.strictEqual(harness.requests.length, 0);
}

async function testHandlePasteParity() {
  const tsv = "1\tAlpha\t3\t2026-09-07\t2026-09-09\t\t40\r\n" +
    "2\tBeta\r\n" +
    "\"3\"\t\"Gamma \"\"G\"\"\"\t1\t2026-09-07\t2026-09-07\t\t0";
  const tsvRows = [
    ["1", "Alpha", "3", "2026-09-07", "2026-09-09", "", "40"],
    ["2", "Beta"],
    ["3", "Gamma \"G\"", "1", "2026-09-07", "2026-09-07", "", "0"]
  ];
  assert.deepStrictEqual(TABULAR.decode(tsv), tsvRows);
  assert.deepStrictEqual(PLAN.decodeText(tsv), tsvRows);

  const tasks = [
    task("task-1", "Original A", { wbs: "1", percent_complete: 10 }),
    task("task-2", "Original B", { wbs: "2", duration_days: 1, end_date: "2026-09-07", endDate: "2026-09-07", percent_complete: 20 }),
    task("task-3", "Original C", { wbs: "3", duration_days: 1, end_date: "2026-09-07", endDate: "2026-09-07", percent_complete: 30 })
  ];
  let harness = makeProjectContext({ tasks: tasks, selectedCol: 0 });
  assert.deepStrictEqual(plain(harness.context.ProjectTaskSheetEdit.parseClipboardText(tsv)), tsvRows);
  const event = pasteEvent(tsv);
  harness.context.ProjectTaskSheetEdit.handlePaste(event);
  assert.strictEqual(event.prevented, true);
  await new Promise((resolve) => setTimeout(resolve, 20));
  const updates = updateRequests(harness.requests);
  assert.strictEqual(updates.length, 3);
  const byUrl = {};
  updates.forEach((request) => {
    const id = decodeURIComponent(request.url.split("/tasks/")[1]);
    byUrl[id] = withoutRevision(request.body);
  });
  assert.deepStrictEqual(byUrl["task-1"], {
    name: "Alpha", duration_days: 3, end_date: "2026-09-09", percent_complete: 40
  });
  assert.deepStrictEqual(byUrl["task-2"], { name: "Beta" });
  assert.deepStrictEqual(byUrl["task-3"], { name: "Gamma \"G\"", percent_complete: 0 });
  assert.strictEqual(typeof byUrl["task-1"].duration_days, "number");
  assert.strictEqual(typeof byUrl["task-1"].percent_complete, "number");
  assert.strictEqual(harness.tasks[0].actual_start_date, "2026-09-07");
  assert.strictEqual(harness.tasks[0].baseline_end_date, "2026-09-08");

  const csv = "\"4\",\"Delta, \"\"D\"\"\",2,2026-09-07,2026-09-08,,";
  const csvRows = [["4", "Delta, \"D\"", "2", "2026-09-07", "2026-09-08", "", ""]];
  assert.deepStrictEqual(TABULAR.decode(csv), csvRows);
  assert.deepStrictEqual(PLAN.decodeText(csv), csvRows);
  harness = makeProjectContext({
    tasks: [task("task-4", "Original D", {
      wbs: "4", duration_days: 1, end_date: "2026-09-07", endDate: "2026-09-07"
    })],
    selectedCol: 0
  });
  assert.deepStrictEqual(plain(harness.context.ProjectTaskSheetEdit.parseClipboardText(csv)), csvRows);
  harness.context.ProjectTaskSheetEdit.handlePaste(pasteEvent(csv));
  await new Promise((resolve) => setTimeout(resolve, 20));
  const csvUpdates = updateRequests(harness.requests);
  assert.strictEqual(csvUpdates.length, 1);
  assert.deepStrictEqual(withoutRevision(csvUpdates[0].body), {
    name: "Delta, \"D\"", duration_days: 2, end_date: "2026-09-08", percent_complete: 0
  });

  const refusal = "a\t".repeat(TABULAR.MAX_CELLS) + "a";
  harness = makeProjectContext({
    tasks: [task("task-1", "One")],
    selectedCol: 0
  });
  const before = JSON.stringify(harness.tasks);
  harness.context.ProjectTaskSheetEdit.handlePaste(pasteEvent(refusal));
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.strictEqual(harness.requests.length, 0);
  assert.strictEqual(JSON.stringify(harness.tasks), before);
  assert.strictEqual(harness.statuses.length, 1);
  assert.strictEqual(harness.statuses[0].tone, "error");
}

function testPredecessorValidationAndRefusals() {
  let harness = makeProjectContext({
    tasks: [task("task-1", "One"), task("task-2", "Two")]
  });
  const edit = harness.context.ProjectTaskSheetEdit;

  const parsed = edit.parsePredecessorExpression("2FS+2d, 1SS-4h", harness.tasks, 8);
  assert.strictEqual(parsed.errors.length, 0);
  assert.deepStrictEqual(plain(parsed.dependencies.map((dep) => ({
    predecessor_id: dep.predecessor_id,
    dependency_type: dep.dependency_type,
    lag_days: dep.lag_days,
    lag_working_ticks: dep.lag_working_ticks
  }))), [
    { predecessor_id: "task-2", dependency_type: "finish_to_start", lag_days: 2, lag_working_ticks: 9600 },
    { predecessor_id: "task-1", dependency_type: "start_to_start", lag_days: 0, lag_working_ticks: -2400 }
  ]);

  const invalidExpressions = ["nope", "99FS", "2FS,2SS", "2FS+"];
  invalidExpressions.forEach((expression) => {
    const result = edit.parsePredecessorExpression(expression, harness.tasks, 8);
    assert.ok(result.errors.length > 0, "invalid predecessor expression must report an error: " + expression);
  });

  const validDateTask = task("task-1", "One");
  assert.deepStrictEqual(plain(edit.validateSimple("duration", "4", validDateTask)), { patch: { duration_days: 4 } });
  assert.deepStrictEqual(plain(edit.validateSimple("progress", "55", validDateTask)), { patch: { percent_complete: 55 } });
  assert.deepStrictEqual(plain(edit.validateSimple("start", "2026-09-07", validDateTask)), { patch: { start_date: "2026-09-07" } });
  [
    ["name", ""],
    ["duration", "1.5"],
    ["duration", "-1"],
    ["duration", "abc"],
    ["progress", "101"],
    ["progress", "1.5"],
    ["start", "2026/09/07"],
    ["finish", "not-a-date"],
    ["finish", "2026-09-01"]
  ].forEach((pair) => {
    const validation = edit.validateSimple(pair[0], pair[1], validDateTask);
    assert.ok(validation.error, "invalid field must be refused: " + pair.join("="));
    assert.strictEqual(validation.patch, undefined, "refused field must not produce a patch");
  });

  function runPredecessorPaste(tasks, selectedRow, text) {
    const target = makeProjectContext({
      tasks,
      selectedCol: 8,
      selectedRow
    });
    const before = JSON.stringify(target.tasks);
    target.context.ProjectTaskSheetEdit.handlePaste(pasteEvent(text));
    return new Promise((resolve) => setTimeout(() => {
      resolve({ target, before });
    }, 20));
  }

  return (async () => {
    // Self dependency.
    let outcome = await runPredecessorPaste([
      task("task-1", "One"), task("task-2", "Two")
    ], 0, "1FS");
    assert.strictEqual(outcome.target.requests.length, 0);
    assert.strictEqual(JSON.stringify(outcome.target.tasks), outcome.before);
    assert.strictEqual(outcome.target.statuses[0].tone, "error");
    assert.match(outcome.target.statuses[0].message, /depend on itself/i);

    // Cycle: task 1 -> depends on task 2, pasting task 2 -> depends on task 1.
    outcome = await runPredecessorPaste([
      task("task-1", "One", {
        dependencies: [{ predecessor_id: "task-2", dependency_type: "finish_to_start", lag_days: 0 }]
      }),
      task("task-2", "Two")
    ], 1, "1FS");
    assert.strictEqual(outcome.target.requests.length, 0);
    assert.strictEqual(JSON.stringify(outcome.target.tasks), outcome.before);
    assert.strictEqual(outcome.target.statuses[0].tone, "error");
    assert.match(outcome.target.statuses[0].message, /cycle/i);
    assert.ok(outcome.target.state.cellErrors["task-2:predecessors"]);

    // Invalid row reference and malformed expression.
    for (const expression of ["99FS", "nope"]) {
      outcome = await runPredecessorPaste([
        task("task-1", "One"), task("task-2", "Two")
      ], 1, expression);
      assert.strictEqual(outcome.target.requests.length, 0, expression + " sends no payload");
      assert.strictEqual(JSON.stringify(outcome.target.tasks), outcome.before, expression + " leaves tasks unchanged");
      assert.strictEqual(outcome.target.statuses[0].tone, "error");
    }

    // Valid predecessor paste keeps normalized numeric lag payload.
    outcome = await runPredecessorPaste([
      task("task-1", "One"), task("task-2", "Two")
    ], 1, "1SS+2d");
    const dependencyWrites = outcome.target.requests.filter((request) =>
      /\/dependencies$/.test(request.url));
    assert.strictEqual(dependencyWrites.length, 1);
    assert.strictEqual(dependencyWrites[0].method, "POST");
    assert.deepStrictEqual(withoutRevision(dependencyWrites[0].body), {
      predecessor_id: "task-1",
      dependency_type: "start_to_start",
      lag_days: 2,
      lag_working_ticks: 9600
    });
  })();
}

function testGanttGeometryParity() {
  const support = require("./fixtures/project/project_gantt_geometry_support.js");
  const ctx = support.makeSandbox();
  const G = ctx.ProjectGanttGeometry;
  const standardCalendar = {
    working_weekdays: [true, true, true, true, true, false, false],
    holidays: []
  };
  const holidayCalendar = {
    working_weekdays: [true, true, true, true, true, false, false],
    holidays: [0]
  };
  const withActualsAndBaseline = support.task(
    "00000000-0000-0000-0000-000000000021", "Tracked", "2026-09-07", "2026-09-08", {
      actual_start_date: "2026-09-07",
      actual_end_date: "2026-09-08",
      actual_start_day: 0,
      actual_end_day: 1,
      baseline: { start_day: 0, end_day: 1 },
      baseline_start_date: "2026-09-07",
      baseline_end_date: "2026-09-08"
    }
  );
  const original = JSON.stringify(withActualsAndBaseline);

  // Rust WorkCalendar::standard(): Monday-first, days 0-4 working, 5-6 weekend.
  for (const day of [0, 1, 2]) {
    const preview = G.previewDrag(withActualsAndBaseline, day, day + 1, {
      uid: 7, calendar: standardCalendar
    });
    assert.strictEqual(preview.ok, true);
    assert.strictEqual(preview.refused, false);
    assert.strictEqual(preview.applied, false);
    assert.strictEqual(preview.preview_only, true);
    assert.strictEqual(preview.requires_explicit_commit, true);
    assert.strictEqual(preview.start_day, day);
    assert.strictEqual(preview.end_day, day + 1);
    assert.strictEqual(JSON.stringify(withActualsAndBaseline), original,
      "accepted preview must not mutate dates, actuals or baseline");
  }

  // Rust PreviewRefusal::NonWorkingStart — weekend day 5 and holiday day 0.
  const weekend = G.previewDrag(withActualsAndBaseline, 5, 6, {
    uid: 7, calendar: standardCalendar
  });
  assert.strictEqual(weekend.ok, false);
  assert.strictEqual(weekend.refused, true);
  assert.strictEqual(weekend.code, "non_working_start");
  assert.strictEqual(weekend.refusal.kind, "non_working_start");
  assert.strictEqual(weekend.applied, false);
  assert.strictEqual(weekend.preview_only, true);
  assert.strictEqual(weekend.requires_explicit_commit, true);
  assert.match(weekend.reason, /non-working/i);

  const holiday = G.previewDrag(withActualsAndBaseline, 0, 1, {
    uid: 7, calendar: holidayCalendar
  });
  assert.strictEqual(holiday.ok, false);
  assert.strictEqual(holiday.refused, true);
  assert.strictEqual(holiday.code, "non_working_start");
  assert.strictEqual(holiday.refusal.kind, "non_working_start");
  assert.strictEqual(holiday.applied, false);
  assert.match(G.refusalMessage(holiday), /No dates were changed/);
  assert.strictEqual(JSON.stringify(withActualsAndBaseline), original,
    "non-working refusal must not mutate dates, actuals or baseline");

  // Rust PreviewRefusal::InvalidRange — reversed span.
  const reversed = G.previewDrag(withActualsAndBaseline, 3, 2, {
    uid: 7, calendar: standardCalendar
  });
  assert.strictEqual(reversed.ok, false);
  assert.strictEqual(reversed.refused, true);
  assert.strictEqual(reversed.code, "invalid_range");
  assert.strictEqual(reversed.refusal.kind, "invalid_range");
  assert.strictEqual(reversed.start_day, 3);
  assert.strictEqual(reversed.end_day, 2);
  assert.strictEqual(reversed.applied, false);
  assert.strictEqual(JSON.stringify(withActualsAndBaseline), original,
    "invalid range refusal must not mutate dates, actuals or baseline");

  // Rust PreviewRefusal::UnsupportedConstraint variants and accepted ASAP.
  const asap = support.task("00000000-0000-0000-0000-000000000022", "ASAP",
    "2026-09-07", "2026-09-08", { constraint_type: "as_soon_as_possible" });
  assert.strictEqual(G.previewDrag(asap, 1, 2, {
    uid: 8, calendar: standardCalendar
  }).ok, true);
  for (const constraint of [
    "start_no_earlier_than",
    "finish_no_later_than",
    "must_finish_on",
    "start_no_later_than"
  ]) {
    const unsupported = support.task(
      "00000000-0000-0000-0000-000000000023", "Constrained", "2026-09-07", "2026-09-08", {
        constraint_type: constraint,
        constraint_date: "2026-09-07",
        actual_start_date: "2026-09-07",
        baseline: { start_day: 0, end_day: 0 }
      }
    );
    const snapshot = JSON.stringify(unsupported);
    const refused = G.previewDrag(unsupported, 1, 2, {
      uid: 9, calendar: standardCalendar
    });
    assert.strictEqual(refused.ok, false);
    assert.strictEqual(refused.refused, true);
    assert.strictEqual(refused.code, "unsupported_constraint");
    assert.strictEqual(refused.refusal.kind, "unsupported_constraint");
    assert.strictEqual(refused.applied, false);
    assert.match(refused.reason, new RegExp(constraint));
    assert.match(G.refusalMessage(refused), /No dates were changed/);
    assert.strictEqual(JSON.stringify(unsupported), snapshot,
      "unsupported constraint refusal must not mutate dates, actuals or baseline");
  }

  // Stable code mapping matches botooxml::gantt::PreviewRefusal variants.
  assert.strictEqual(weekend.code, "non_working_start");
  assert.strictEqual(reversed.code, "invalid_range");
  const missingConstraintDate = G.previewDrag(
    support.task("00000000-0000-0000-0000-000000000024", "Gate",
      "2026-09-07", "2026-09-07", { constraint_type: "must_start_on" }),
    2, 2, { uid: 10, calendar: standardCalendar }
  );
  assert.strictEqual(missingConstraintDate.code, "unsupported_constraint");
}

async function main() {
  testDecoderParityAndBounds();
  await testHandlePasteParity();
  await testPredecessorValidationAndRefusals();
  testGanttGeometryParity();
  console.log("#4828 project paste and Gantt geometry parity offline checks: PASS");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
