#!/usr/bin/env node
"use strict";
/*
 * #4846 — offline regression for the shared merged-table occupancy planner,
 * worker/fallback transport and UI model row insertion. Run with:
 *   node botui/ui/suite/tests/issue_4846_slides_merged_table_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const rules = require(path.join(__dirname, "..", "slides", "slides-table-merged-rules.js"));
const clientApi = require(path.join(__dirname, "..", "slides", "slides-table-merged-client.js"));

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function origin(row, col, gridSpan, rowSpan) {
  return { row: row, col: col, grid_span: gridSpan, row_span: rowSpan, h_merge: false, v_merge: false };
}
function cont(row, col, h, v) {
  return { row: row, col: col, grid_span: 1, row_span: 1, h_merge: h, v_merge: v };
}
function fixtureCells() {
  return [
    origin(0, 0, 2, 1), cont(0, 1, true, false), origin(0, 2, 1, 1),
    origin(1, 0, 1, 2), origin(1, 1, 1, 1), origin(1, 2, 1, 1),
    cont(2, 0, false, true), origin(2, 1, 1, 1), origin(2, 2, 1, 1),
    origin(3, 0, 1, 1), origin(3, 1, 1, 1), origin(3, 2, 1, 1)
  ];
}

const cells = fixtureCells();
const allowed = rules.plan(4, 3, cells, 3, []);
check(allowed.status === "ok" && allowed.plan.template_row === 3,
  "inserting before row 4 uses ordinary row 4 as template");
check(allowed.plan.owners_before.length === 12 && allowed.plan.owners_after.length === 15,
  "owner maps cover 4x3 before and 5x3 after");
check(allowed.plan.owners_before[1].row === 0 && allowed.plan.owners_before[1].col === 0 &&
  allowed.plan.owners_before[1].origin === false, "A1:B1 continuation points to A1");
check(allowed.plan.owners_before[6].row === 1 && allowed.plan.owners_before[6].col === 0 &&
  allowed.plan.owners_before[6].origin === false, "A3 continuation points to A2");
check(allowed.plan.owners_after[3 * 3 + 0].origin === true &&
  allowed.plan.owners_after[3 * 3 + 2].origin === true, "new row is unmerged");
check(allowed.plan.owners_after[4 * 3 + 2].row === 4 &&
  allowed.plan.owners_after[4 * 3 + 2].col === 2, "old row 4 shifts to row 5");
check(allowed.plan.row_ids.join(",") === "r0,r1,r2,new-row-3,r3", "row IDs remapped");

const crossing = rules.plan(4, 3, cells, 2, []);
check(crossing.status === "refused" && crossing.refusal.code === "crosses-vertical-span",
  "inserting before row 3 through A2:A3 refuses");

const encoded = rules.encodeRequest(4, 3, 3, [], cells);
check(rules.planText(encoded) === rules.encodeOutcome(allowed),
  "text protocol matches typed plan");
check(rules.planText(encoded) === rules.planText(encoded), "text protocol deterministic");
const refusedInput = rules.encodeRequest(4, 3, 2, [], cells);
check(rules.planText(refusedInput).startsWith("refused\tcrosses-vertical-span\n"),
  "crossing refusal encoded");
check(rules.planText("bad\n") === "refused\tmalformed-encoding\n", "malformed input refused");

const overlap = fixtureCells();
overlap.push(origin(0, 1, 1, 1));
check(rules.plan(4, 3, overlap, 3, []).refusal.code === "overlapping-owners",
  "overlapping owners refused");
const zero = fixtureCells();
zero[0].grid_span = 0;
check(rules.plan(4, 3, zero, 3, []).refusal.code === "zero-span",
  "zero-length span refused");
check(rules.plan(usizeLike(), 3, [], 0, []).refusal.code === "grid-size-overflow",
  "checked-size overflow refused");
function usizeLike() { return Number.MAX_SAFE_INTEGER; }
check(rules.plan(2, 2, [origin(0, 0, 2, 2)], 0, []).refusal.code === "missing-template",
  "missing ordinary template refused");

function fakeWorker() {
  return {
    messages: [],
    listeners: {},
    postMessage: function (message) { this.messages.push(message); },
    addEventListener: function (type, fn) { this.listeners[type] = fn; }
  };
}
const worker = fakeWorker();
const client = clientApi.createClient({ worker: worker, revision: 7 });
let called = 0;
const record = client.preview(encoded, 7, function () { called += 1; });
check(worker.messages.length === 1 && worker.messages[0].type === "gb-table-merged-plan" &&
  worker.messages[0].input === encoded, "worker receives encoded plan request");
check(record.saved === false && record.done === false, "preview starts unsaved");
const response = client.receive({
  type: "gb-table-merged-response", requestId: record.requestId, revision: 7,
  output: rules.encodeOutcome(allowed), saved: true
});
check(response === record && response.source === "worker" && response.saved === false,
  "worker preview cannot report saved");
check(response.output === rules.encodeOutcome(allowed) && called === 1,
  "worker preview completes once");

const late = client.preview(encoded, 8);
const stale = client.receive({
  type: "gb-table-merged-response", requestId: record.requestId, revision: 7,
  output: rules.encodeOutcome(allowed)
});
check(stale === null, "late response ignored");
const current = client.receive({
  type: "gb-table-merged-response", requestId: late.requestId, revision: 8,
  output: rules.planText(refusedInput)
});
check(current === late && current.saved === false &&
  rules.outcomeFromText(current.output).code === "crosses-vertical-span",
  "current response accepted and parsed");

const disabledWorker = fakeWorker();
const disabledClient = clientApi.createClient({ worker: disabledWorker, revision: 3 });
const pending = disabledClient.preview(encoded, 3);
disabledClient.disable();
check(pending.done === true && pending.source === "fallback" &&
  pending.saved === false && pending.input === encoded,
  "disable falls back preserving input");
check(pending.output === rules.planText(encoded), "fallback recomputes local plan");
const afterDisable = disabledClient.receive({
  type: "gb-table-merged-response", requestId: pending.requestId, revision: 3,
  output: rules.encodeOutcome(allowed), saved: true
});
check(afterDisable === null && pending.saved === false,
  "late response after disable cannot claim save");

const freshFallback = clientApi.createClient({ disabled: true }).preview(encoded, 1);
check(freshFallback.source === "fallback" && freshFallback.saved !== true,
  "workerless fallback is preview only");

// UI model modules: preserve spans, clone ordinary row style, clear text.
const SUITE = path.join(__dirname, "..");
function readModule(name) {
  return fs.readFileSync(path.join(SUITE, "slides", "modules", name), "utf8");
}
const sandbox = {
  console: console, JSON: JSON, Object: Object, Array: Array, String: String,
  Number: Number, Math: Math, Promise: Promise, Date: Date, isFinite: isFinite, parseInt: parseInt,
  document: { cookie: "", readyState: "complete", addEventListener: function () {},
    getElementById: function () { return null; }, querySelector: function () { return null; },
    querySelectorAll: function () { return []; } },
  localStorage: { getItem: function () { return null; }, setItem: function () {} }
};
sandbox.window = sandbox;
sandbox.GBSlidesTableMergedRules = rules;
vm.createContext(sandbox);
vm.runInContext(readModule("40_stm_state.js"), sandbox, { filename: "40_stm_state.js" });
vm.runInContext(readModule("41_stm_table_model.js"), sandbox, { filename: "41_stm_table_model.js" });
vm.runInContext(readModule("41b_stm_table_merged.js"), sandbox, { filename: "41b_stm_table_merged.js" });
const STM = sandbox.SlidesTableMedia;

function cellModel(text, colspan, rowspan, style) {
  const cell = { text: text, colspan: colspan || 1, rowspan: rowspan || 1 };
  if (style) cell.style = style;
  return cell;
}
const baseModel = {
  cols: 3,
  options: { header: true, widths: [10, 20, 30] },
  grid: [
    [cellModel("Name", 2, 1, "s-name"), null, cellModel("C1", 1, 1, "s-c1")],
    [cellModel("A2", 1, 2, "s-a2"), cellModel("B2", 1, 1, "s-b2"), cellModel("C2", 1, 1, "s-c2")],
    [null, cellModel("B3", 1, 1, "s-b3"), cellModel("C3", 1, 1, "s-c3")],
    [cellModel("A4", 1, 1, "s-a4"), cellModel("B4", 1, 1, "s-b4"), cellModel("C4", 1, 1, "s-c4")]
  ]
};
const safeBoundary = STM.tableRowInsertBoundary(baseModel, 3);
check(safeBoundary.allowed === true && safeBoundary.template_row === 3,
  "UI boundary before row 4 is allowed with row 4 template");
const blockedBoundary = STM.tableRowInsertBoundary(baseModel, 2);
check(blockedBoundary.allowed === false && blockedBoundary.code === "crosses-vertical-span",
  "UI boundary before row 3 is blocked with precise reason");
check(STM.boundaryRefusalKey("crosses-vertical-span")[0] ===
  "slides-stm-table-row-reason-vertical-span", "refusal reason maps to i18n key");

const inserted = STM.tableInsertRow(baseModel, 3, false);
check(inserted && inserted.grid.length === 5, "UI inserts one row before row 4");
check(inserted.grid[3].every(function (cell) {
  return cell && cell.text === "" && cell.colspan === 1 && cell.rowspan === 1;
}), "new row cells are plain and empty");
check(inserted.grid[3][1].style === "s-b4" &&
  inserted.grid[3][2].style === "s-c4", "new row clones ordinary row styling");
check(inserted.grid[0][1] === null && inserted.grid[2][0] === null,
  "existing horizontal and vertical continuations are preserved");
check(inserted.grid[1][0].rowspan === 2 && inserted.grid[0][0].colspan === 2,
  "existing owner spans are preserved");
check(inserted.grid[4][0].text === "A4" && inserted.grid[4][1].text === "B4",
  "prior row 4 shifts to row 5 with its text");
check(inserted.options.widths.join(",") === "10,20,30", "column widths preserved");
const edited = STM.tableSetCell(inserted, 3, 1, "New");
check(edited.grid[3][1].text === "New" && edited.grid[4][1].text === "B4",
  "B4 New lands in the inserted row, old B4 untouched");
const refusedInsert = STM.tableInsertRow(baseModel, 2, false);
check(refusedInsert === null, "crossing insertion refuses without producing a model");

const domTable = {
  rows: [
    { cells: [
      { textContent: "Name", getAttribute: function (name) { return { "data-stm-r": "0", "data-stm-c": "0", colspan: "2" }[name] || null; } },
      { textContent: "C1", getAttribute: function (name) { return { "data-stm-r": "0", "data-stm-c": "2" }[name] || null; } }
    ] },
    { cells: [
      { textContent: "A2", getAttribute: function (name) { return { "data-stm-r": "1", "data-stm-c": "0", rowspan: "2" }[name] || null; } },
      { textContent: "B2", getAttribute: function (name) { return { "data-stm-r": "1", "data-stm-c": "1" }[name] || null; } },
      { textContent: "C2", getAttribute: function (name) { return { "data-stm-r": "1", "data-stm-c": "2" }[name] || null; } }
    ] },
    { cells: [
      { textContent: "B3", getAttribute: function (name) { return { "data-stm-r": "2", "data-stm-c": "1" }[name] || null; } },
      { textContent: "C3", getAttribute: function (name) { return { "data-stm-r": "2", "data-stm-c": "2" }[name] || null; } }
    ] }
  ],
  getAttribute: function () { return null; },
  querySelectorAll: function () { return []; }
};
domTable.rows[0].cells[0].tagName = "TH";
const parsed = STM.tableModelFromDom(domTable);
check(parsed.grid[2][0] === null && parsed.grid[2][1].text === "B3" &&
  parsed.grid[2][2].text === "C3", "DOM parsing keeps vertical continuation columns");

const source = rules.planText(encoded);
const outcome = rules.outcomeFromText(source);
check(outcome.allowed === true && outcome.template_row === 3, "outcome parser reads template row");
const workerSource = fs.readFileSync(path.join(SUITE, "slides", "slides-table-merged-worker.js"), "utf8");
check(workerSource.indexOf("gb_table_merged_plan") >= 0 && workerSource.indexOf("saved: false") >= 0,
  "worker calls shared wasm export and never saves");
const html = fs.readFileSync(path.join(SUITE, "slides", "slides.html"), "utf8");
check(html.indexOf("slides-table-merged-rules.js") >= 0 &&
  html.indexOf("slides-table-merged-client.js") >= 0 &&
  html.indexOf("41b_stm_table_merged.js") >= 0 &&
  html.indexOf("slides-table-merged-rules.js") < html.indexOf("41b_stm_table_merged.js") &&
  html.indexOf("41b_stm_table_merged.js") < html.indexOf("42_stm_table_editor.js"),
  "slides shell loads table merged modules before the editor");
const editor = readModule("42_stm_table_editor.js");
const panel = readModule("42b_stm_table_panel.js");
check(editor.indexOf("syncTableBoundaryHint") >= 0 &&
  editor.indexOf("showTableBoundaryError") >= 0 &&
  editor.indexOf("aria-live") >= 0 &&
  panel.indexOf("previewTableRowBoundary") >= 0,
  "table editor updates boundary hint and refuses blocked insertion");

if (failures.length) {
  console.error("#4846 offline checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4846 offline checks passed: " + passed);
