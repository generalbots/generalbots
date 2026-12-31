#!/usr/bin/env node
"use strict";
/*
 * #4835 — offline regression for shared row-sort planning, worker/client
 * fallback safety, UI wiring and locale catalogs.
 * Run: node botui/ui/suite/sheet/tests/issue_4835_sheet_sort_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SHEET = path.resolve(__dirname, "..");
const ROOT = path.resolve(SHEET, "../../../..");
const planner = require(path.join(SHEET, "js/sheet-sort-plan.js"));
const clientApi = require(path.join(SHEET, "js/sheet-sort-client.js"));
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function fixture(mode, overrides) {
  const base = {
    sheet_id: "sheet-4835",
    sheet_name: "Data",
    start_row: 1,
    start_col: 0,
    end_row: 2,
    end_col: 2,
    sort_col: 0,
    ascending: true,
    mode: mode,
    rows: [
      { row: 1, typed_number: null, text: "Z" },
      { row: 2, typed_number: null, text: "A" },
    ],
    formulas: [
      { sheet: "Data", row: 1, col: 2, formula: "=B2*2" },
      { sheet: "Data", row: 2, col: 2, formula: "=B3*2" },
      { sheet: "Data", row: 0, col: 4, formula: "=B2" },
      { sheet: "Summary", row: 0, col: 0, formula: "=Data!B2" },
      { sheet: "Data", row: 1, col: 4, formula: "=SUM(B2:B3)" },
    ],
  };
  return Object.assign(base, overrides || {});
}
function editOf(outcome, sheet, row, col) {
  const found = outcome.plan.edits.find((edit) =>
    edit.sheet === sheet && edit.row === row && edit.col === col);
  return found ? found.formula : null;
}

// --- native/WASM parity fixture: rows [2,3] map to [3,2] ---
const addressText = planner.planRowSortText(planner.encodeRequest(fixture("address")));
const address = planner.decodeResponse(addressText);
assert.strictEqual(address.ok, true);
assert.deepStrictEqual(address.plan.permutation.map((m) => m.dest_row + 1), [2, 3]);
assert.deepStrictEqual(
  [address.plan.permutation.find((m) => m.source_row === 1).dest_row + 1,
   address.plan.permutation.find((m) => m.source_row === 2).dest_row + 1],
  [3, 2], "source rows 2,3 map to destinations 3,2"
);
assert.strictEqual(address.plan.edits.length, 2);
assert.strictEqual(planner.asciiLower("DataÉ"), "dataÉ", "sheet matching lowercases ASCII only like Rust");
assert.strictEqual(planner.planRowSort(fixture("follow", { start_row: -1 })).ok, false,
  "malformed negative bounds are refused");
assert.strictEqual(editOf(address, "Data", 1, 2), "=B3*2");
assert.strictEqual(editOf(address, "Data", 2, 2), "=B2*2");
assert.strictEqual(editOf(address, "Data", 0, 4), null);
assert.strictEqual(editOf(address, "Summary", 0, 0), null);
assert.strictEqual(editOf(address, "Data", 1, 4), null);

const followText = planner.planRowSortText(planner.encodeRequest(fixture("follow")));
assert.strictEqual(followText,
  "gb-sheet-sort-response-v1\nSTATUS\tok\nPERM\t2\t1\nPERM\t1\t2\n" +
  "EDIT\tData\t0\t4\t=B3\nEDIT\tData\t1\t2\t=B3*2\n" +
  "EDIT\tData\t2\t2\t=B2*2\nEDIT\tSummary\t0\t0\t=Data!B3\n",
  "JS planner bytes match the native/WASM response fixture");
const follow = planner.decodeResponse(followText);
assert.strictEqual(follow.ok, true);
assert.strictEqual(editOf(follow, "Data", 1, 2), "=B3*2");
assert.strictEqual(editOf(follow, "Data", 2, 2), "=B2*2");
assert.strictEqual(editOf(follow, "Data", 0, 4), "=B3", "external cell gives 10 in follow mode");
assert.strictEqual(editOf(follow, "Summary", 0, 0), "=Data!B3");
assert.strictEqual(editOf(follow, "Data", 1, 4), null, "whole-permutation range stays 40");
// In address mode E1/Summary still read B2 (30); follow reads B3 (10).
assert.strictEqual(address.plan.edits.some((e) => e.formula === "=B3"), false);
assert.strictEqual(follow.plan.edits.some((e) => e.formula === "=B3"), true);

// ties stay stable in both directions; quoted literals and quoted sheet names survive
const tie = planner.planRowSort(fixture("follow", {
  rows: [
    { row: 1, typed_number: null, text: "dup" },
    { row: 2, typed_number: null, text: "dup" },
  ],
  formulas: [],
}));
assert.deepStrictEqual(tie.plan.permutation.map((m) => m.dest_row), [1, 2]);
const stringLiteral = planner.planRowSort(fixture("follow", {
  formulas: [
    { sheet: "Data", row: 0, col: 4, formula: "=\"B2\"&B2" },
  ],
}));
assert.strictEqual(editOf(stringLiteral, "Data", 0, 4), "=\"B2\"&B3");
const quoted = planner.planRowSort(fixture("follow", {
  sheet_name: "Bob's Data",
  formulas: [
    { sheet: "Summary", row: 0, col: 0, formula: "='Bob''s Data'!B2" },
    { sheet: "Bob's Data", row: 0, col: 4, formula: "=$B$2" },
  ],
}));
assert.strictEqual(editOf(quoted, "Summary", 0, 0), "='Bob''s Data'!B3");
assert.strictEqual(editOf(quoted, "Bob's Data", 0, 4), "=$B$3");
// partial-range refusal before commit
const partial = planner.planRowSort(fixture("follow", {
  formulas: [{ sheet: "Summary", row: 0, col: 0, formula: "=SUM(Data!B3:B4)" }],
}));
assert.strictEqual(partial.ok, false);
assert.strictEqual(partial.code, "partial-range");
assert.ok(partial.detail.includes("Data!B3:B4"));
const partialText = planner.planRowSortText(planner.encodeRequest(fixture("follow", {
  formulas: [{ sheet: "Summary", row: 0, col: 0, formula: "=SUM(Data!B3:B4)" }],
})));
assert.ok(partialText.includes("STATUS\trefused\tpartial-range"));

// --- shipped worker: rules fallback, saved:false, cancellation ---
function workerHarness() {
  const context = {
    console, Promise, Date, Math, JSON, Array, Object, String, Number, isFinite, RegExp,
    Uint8Array, TextEncoder, TextDecoder,
    GBSheetSortPlan: planner,
    postMessage(message) { context.posted.push(message); },
    posted: [],
  };
  context.self = context;
  context.globalThis = context;
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/sheet/js/sheet-sort-worker.js"), context,
    { filename: "sheet-sort-worker.js" });
  return context;
}
const worker = workerHarness();
worker.onmessage({ data: { type: "gb-sheet-sort-init", requestId: "init-1" } });
Promise.resolve().then(() => {
  assert.strictEqual(worker.posted[0].type, "gb-sheet-sort-init-ok");
  assert.strictEqual(worker.posted[0].mode, "rules");
  assert.strictEqual(worker.posted[0].saved, false);
  worker.onmessage({
    data: { type: "gb-sheet-sort-plan", requestId: "p1", revision: 3, request: fixture("follow") },
  });
  const response = worker.posted.find((message) => message.requestId === "p1");
  assert.ok(response);
  assert.strictEqual(response.type, "gb-sheet-sort-response");
  assert.strictEqual(response.saved, false, "worker plan never claims a save");
  assert.strictEqual(response.outcome.ok, true);
  assert.strictEqual(editOf(response.outcome, "Data", 0, 4), "=B3");
  worker.onmessage({
    data: { type: "gb-sheet-sort-plan", requestId: "p2", revision: 4,
      request: fixture("follow", { formulas: [{ sheet: "Summary", row: 0, col: 0, formula: "=SUM(Data!B3:B4)" }] }) },
  });
  const refused = worker.posted.find((message) => message.requestId === "p2");
  assert.strictEqual(refused.saved, false);
  assert.strictEqual(refused.outcome.ok, false);
  assert.strictEqual(refused.outcome.code, "partial-range");
  const before = worker.posted.length;
  worker.onmessage({ data: { type: "gb-sheet-sort-cancel", requestId: "p3" } });
  worker.onmessage({
    data: { type: "gb-sheet-sort-plan", requestId: "p3", revision: 5, request: fixture("address") },
  });
  assert.strictEqual(worker.posted.length, before, "cancelled plan produces no response");
  return runClientChecks();
}).then(() => {
  return runSortRangeBehaviorChecks();
}).then(() => {
  return runSourceChecks();
}).then(() => {
  console.log("#4835 offline checks passed");
}).catch((error) => {
  console.error(error);
  process.exit(1);
});

function runClientChecks() {
  function fakeWorker() {
    return {
      messages: [],
      listeners: {},
      postMessage(message) { this.messages.push(message); },
      addEventListener(type, fn) { this.listeners[type] = fn; },
    };
  }
  const fake = fakeWorker();
  const client = clientApi.createClient({ worker: fake, revision: 7 });
  let calls = 0;
  const input = fixture("follow");
  const record = client.plan(input, 7, () => { calls += 1; });
  assert.strictEqual(fake.messages.length, 1);
  assert.strictEqual(fake.messages[0].type, "gb-sheet-sort-plan");
  assert.strictEqual(fake.messages[0].revision, 7);
  assert.strictEqual(record.saved, false);
  assert.strictEqual(record.done, false);
  const workerOutcome = planner.planRowSort(input);
  const received = client.receive({
    type: "gb-sheet-sort-response",
    requestId: record.requestId,
    revision: 7,
    outcome: workerOutcome,
    mode: "wasm",
    saved: true,
  });
  assert.strictEqual(received, record);
  assert.strictEqual(record.source, "wasm");
  assert.strictEqual(record.saved, false, "worker response cannot report a saved write");
  assert.strictEqual(record.done, true);
  assert.strictEqual(record.outcome.ok, true);
  assert.strictEqual(editOf(record.outcome, "Data", 0, 4), "=B3");
  assert.strictEqual(calls, 1);

  // Late/stale response ignored.
  const late = client.plan(input, 8);
  const ignored = client.receive({
    type: "gb-sheet-sort-response", requestId: record.requestId, revision: 7,
    outcome: workerOutcome, mode: "wasm", saved: true,
  });
  assert.strictEqual(ignored, null, "late/unknown response ignored");
  const current = client.receive({
    type: "gb-sheet-sort-response", requestId: late.requestId, revision: 8,
    outcome: workerOutcome, mode: "rules", saved: false,
  });
  assert.strictEqual(current, late);
  assert.strictEqual(current.saved, false);

  // Disable mid-flight: fallback preserves input and blocks late worker success.
  const pending = client.plan(input, 9);
  client.disable();
  assert.strictEqual(pending.done, true);
  assert.strictEqual(pending.source, "fallback");
  assert.strictEqual(pending.saved, false);
  assert.strictEqual(pending.input.mode, "follow");
  assert.strictEqual(pending.input.formulas[3].formula, "=Data!B2", "fallback preserves user input");
  assert.strictEqual(pending.outcome.ok, true);
  assert.strictEqual(editOf(pending.outcome, "Data", 0, 4), "=B3");
  const afterDisable = client.receive({
    type: "gb-sheet-sort-response", requestId: pending.requestId, revision: 9,
    outcome: workerOutcome, mode: "wasm", saved: true,
  });
  assert.strictEqual(afterDisable, null, "late response after disable is ignored");
  assert.strictEqual(pending.saved, false);

  // Worker error/malformed outcome falls back with the same draft.
  const errorWorker = fakeWorker();
  const errorClient = clientApi.createClient({ worker: errorWorker, revision: 4 });
  const errored = errorClient.plan(input, 4);
  errorClient.receive({
    type: "gb-sheet-sort-error", requestId: errored.requestId, revision: 4,
    code: "worker-unavailable",
  });
  assert.strictEqual(errored.source, "fallback");
  assert.strictEqual(errored.done, true);
  assert.strictEqual(errored.saved, false);
  assert.strictEqual(errored.input.formulas[3].formula, "=Data!B2");
  assert.strictEqual(editOf(errored.outcome, "Data", 0, 4), "=B3");
  const workerless = clientApi.createClient({ disabled: true }).plan(input, 1);
  assert.strictEqual(workerless.source, "fallback");
  assert.strictEqual(workerless.saved, false);
  assert.strictEqual(workerless.outcome.ok, true);

  // createWorker must construct a real Worker from its URL instead of
  // silently disabling itself before trying.
  const originalWorker = global.Worker;
  let createdUrl = null;
  function FakeWorker(url) {
    createdUrl = url;
    this.messages = [];
    this.listeners = {};
    this.postMessage = function (message) { this.messages.push(message); };
    this.addEventListener = function (type, fn) { this.listeners[type] = fn; };
  }
  global.Worker = FakeWorker;
  try {
    const auto = clientApi.createWorker({ workerUrl: "/suite/sheet/js/sheet-sort-worker.js" });
    assert.strictEqual(auto.disabled, false, "createWorker enables URL-backed worker");
    assert.ok(auto.worker instanceof FakeWorker);
    assert.strictEqual(createdUrl, "/suite/sheet/js/sheet-sort-worker.js");
    const autoRecord = auto.plan(input, 3);
    assert.strictEqual(autoRecord.done, false);
    assert.strictEqual(autoRecord.saved, false);
    assert.strictEqual(auto.worker.messages.length, 1);
    assert.strictEqual(auto.worker.messages[0].type, "gb-sheet-sort-plan");
    assert.strictEqual(typeof auto.worker.listeners.message, "function");
    assert.strictEqual(typeof auto.worker.listeners.error, "function");
    auto.worker.listeners.message({
      data: {
        type: "gb-sheet-sort-response",
        requestId: autoRecord.requestId,
        revision: 3,
        outcome: planner.planRowSort(input),
        mode: "rules",
        saved: false,
      },
    });
    assert.strictEqual(autoRecord.done, true);
    assert.strictEqual(autoRecord.source, "worker");
    assert.strictEqual(editOf(autoRecord.outcome, "Data", 0, 4), "=B3");
    const disabledAuto = clientApi.createWorker({
      workerUrl: "/suite/sheet/js/sheet-sort-worker.js",
      disabled: true,
    });
    assert.strictEqual(disabledAuto.disabled, true);
  } finally {
    if (originalWorker === undefined) delete global.Worker;
    else global.Worker = originalWorker;
  }
  return Promise.resolve();
}

function runSortRangeBehaviorChecks() {
  const cells = new Map();
  function put(row, col, value, extra) {
    cells.set(row + "," + col, Object.assign({ value }, extra || {}));
  }
  // Live #4828 fixture: F4:H6 has a text header row and two data rows.
  put(3, 5, "Code");
  put(3, 6, "Amt");
  put(3, 7, "Double");
  put(4, 5, "Z");
  put(4, 6, "10", { typed: { t: "number", v: 10 } });
  put(4, 7, "20", { formula: "=G5*2" });
  put(5, 5, "A");
  put(5, 6, "30", { typed: { t: "number", v: 30 } });
  put(5, 7, "60", { formula: "=G6*2" });
  const requests = [];
  const previews = [];
  const context = {
    console, Promise, JSON, Math, Number, String, Object, Array, Set, isFinite,
    __LOADED_SHEET: {
      id: "sheet-4828",
      worksheets: [{ name: "Data", data: {}, tables: [] }],
    },
    SheetAdvanced: {
      getSelection: () => ({ startRow: 4, startCol: 5, endRow: 4, endCol: 5 }),
    },
    SheetCore: {
      wsIndex: () => 0,
      currentSheetId: () => "sheet-4828",
      colName: (col) => String.fromCharCode(65 + col),
      getGrid: () => ({
        cells,
        totalRows: 100,
        totalCols: 20,
        headerRow: null,
        bodyInner: {},
        lastRenderedRange: null,
        requestRange() {},
      }),
      filterColumns: () => new Set(),
      rehydrateGrid() {},
    },
    SheetSortPreview: {
      preview(range, col, ascending, follow) {
        previews.push({ range: Object.assign({}, range), col, ascending, follow });
      },
      appendFollowControls: () => null,
    },
    fetch: (url, init) => {
      requests.push({ url, body: JSON.parse(init.body) });
      return Promise.resolve({
        json: () => Promise.resolve({ success: true, message: "Range sorted" }),
      });
    },
    setTimeout: () => 0,
  };
  context.window = context;
  context.globalThis = context;
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/11a_sort_range.js"), context,
    { filename: "11a_sort_range.js" });
  vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/11_sort.js"), context,
    { filename: "11_sort.js" });
  const range = context.SheetSortRange.resolve(5);
  assert.ok(range, "the record range resolves");
  assert.strictEqual(range.range.start_row, 4,
    "the F4 header row is excluded from the sorted range");
  assert.strictEqual(range.range.end_row, 5);
  assert.strictEqual(range.range.start_col, 5);
  assert.strictEqual(range.range.end_col, 7);

  assert.strictEqual(context.SheetSort.buildRequest(range.range, 5, true).follow_references, false,
    "follow mode defaults to off");
  assert.strictEqual(
    context.SheetSort.buildRequest(range.range, 5, true, { follow_references: true }).follow_references,
    true, "an explicit follow_references option is honored");
  assert.strictEqual(
    context.SheetSort.buildRequest(range.range, 5, true, { follow_references: false }).follow_references,
    false, "an explicit false option overrides the range toggle");
  context.SheetSortRange.setFollowReferences(true);
  assert.strictEqual(context.SheetSort.buildRequest(range.range, 5, true).follow_references, true,
    "the range follow toggle still drives the default");
  context.SheetSortRange.setFollowReferences(false);

  return context.SheetSort.sortRange(5, true, { follow_references: true }).then(() => {
    assert.strictEqual(requests.length, 1);
    assert.strictEqual(requests[0].url, "/api/sheet/sort");
    assert.strictEqual(requests[0].body.start_row, 4);
    assert.strictEqual(requests[0].body.end_row, 5);
    assert.strictEqual(requests[0].body.sort_col, 5);
    assert.strictEqual(requests[0].body.follow_references, true,
      "sortRange passes the requested follow_references to the server request");
    assert.strictEqual(previews.length, 1);
    assert.strictEqual(previews[0].follow, true);
    assert.strictEqual(previews[0].range.start_row, 4);
  });
}

function runSourceChecks() {
  const workerSource = read("botui/ui/suite/sheet/js/sheet-sort-worker.js");
  assert.ok(workerSource.includes("gb_sheet_sort_eval") && workerSource.includes("saved: false"));
  const clientSource = read("botui/ui/suite/sheet/js/sheet-sort-client.js");
  assert.ok(clientSource.includes("saved: false") && clientSource.includes("never"));
  const html = read("botui/ui/suite/sheet/sheet.html");
  assert.ok(html.indexOf("sheet-sort-refs.js") >= 0 &&
    html.indexOf("sheet-sort-plan.js") >= 0 &&
    html.indexOf("sheet-sort-client.js") >= 0 &&
    html.indexOf("11b_sort_preview.js") >= 0);
  assert.ok(html.indexOf("sheet-sort-refs.js") < html.indexOf("sheet-sort-plan.js"));
  assert.ok(html.indexOf("sheet-sort-plan.js") < html.indexOf("11b_sort_preview.js"));
  assert.ok(html.indexOf("11b_sort_preview.js") < html.indexOf("11_sort.js"));
  const sortSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/11_sort.js");
  assert.ok(sortSource.includes("follow_references") &&
    sortSource.includes("SheetSortPreview"));
  const rangeSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/11a_sort_range.js");
  assert.ok(rangeSource.includes("followReferences") &&
    rangeSource.includes("setFollowReferences"));
  assert.strictEqual(planner.planRowSort(fixture("address")).ok, true);
  const previewSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/11b_sort_preview.js");
  assert.ok(previewSource.includes("MAX_PREVIEW_ROWS") &&
    previewSource.includes("lastPreview") &&
    previewSource.includes("sheet-sort-follow-label") &&
    previewSource.includes("sheet-sort-preview-ready"));
  const locales = ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"];
  const sortKeys = [
    "sheet-sort-menu-label", "sheet-sort-column", "sheet-sort-resolved-range",
    "sheet-sort-no-range", "sheet-sort-ascending", "sheet-sort-descending",
    "sheet-sort-partial-warning", "sheet-sort-partial-ascending",
    "sheet-sort-partial-descending", "sheet-sort-clear-filters",
    "sheet-sort-follow-label", "sheet-sort-follow-hint",
    "sheet-sort-preview-pending", "sheet-sort-preview-ready",
    "sheet-sort-preview-refused", "sheet-sort-preview-native",
    "sheet-sort-open", "sheet-filter-open",
  ];
  for (const locale of locales) {
    const ftl = read("botlib/locales/" + locale + "/sheet-filter.ftl");
    for (const key of sortKeys) {
      assert.ok(ftl.includes(key), "missing " + key + " in " + locale);
    }
  }
  // Preview request is bounded and never mutates cells.
  const cells = new Map([
    ["1,0", { value: "Z" }], ["2,0", { value: "A" }],
    ["1,1", { value: "10", typed: { t: "number", v: 10 } }],
    ["2,1", { value: "30", typed: { t: "number", v: 30 } }],
  ]);
  let plannedRequest = null;
  const previewContext = {
    console, Promise, Date, Math, JSON, Array, Object, String, Number, isFinite, RegExp,
    __LOADED_SHEET: {
      id: "sheet-4835",
      worksheets: [{
        name: "Data",
        data: { "1,2": { formula: "=B2*2" }, "2,2": { formula: "=B3*2" } },
      }],
    },
    SheetCore: { wsIndex: () => 0, currentSheetId: () => "sheet-4835",
      getGrid: () => ({ cells, bodyInner: { querySelector: () => null } }) },
    GBSheetSortClient: {
      createWorker() {
        return {
          plan(request, revision, onDone) {
            plannedRequest = request;
            return { requestId: "ss-1", revision, input: request, source: "worker",
              done: false, saved: false, onDone };
          },
          postMessage() {},
        };
      },
    },
  };
  previewContext.window = previewContext;
  previewContext.globalThis = previewContext;
  vm.createContext(previewContext);
  vm.runInContext(previewSource, previewContext, { filename: "11b_sort_preview.js" });
  const preview = previewContext.SheetSortPreview.preview(
    { start_row: 1, start_col: 0, end_row: 2, end_col: 2 }, 0, true, true
  );
  assert.ok(preview);
  assert.strictEqual(plannedRequest.mode, "follow");
  assert.strictEqual(plannedRequest.rows.length, 2);
  assert.strictEqual(plannedRequest.rows[0].typed_number, null);
  assert.strictEqual(plannedRequest.rows[1].text, "A");
  assert.strictEqual(plannedRequest.formulas.length, 2);
  assert.strictEqual(cells.get("1,0").value, "Z", "preview never mutates cells");
  assert.strictEqual(preview.saved, false);
  // An invalid or oversized selection resolves to the native-server status
  // instead of leaving the menu stuck on its pending preview copy.
  let nullRecord = "unset";
  const skipped = previewContext.SheetSortPreview.preview(null, 0, true, false, (record) => {
    nullRecord = record;
  });
  assert.strictEqual(skipped, null);
  assert.strictEqual(nullRecord, null, "skipped preview notifies the status callback");
  const oversized = previewContext.SheetSortPreview.preview(
    { start_row: 0, start_col: 0, end_row: 500, end_col: 1 }, 0, true, false, () => {}
  );
  assert.strictEqual(oversized, null, "oversized selection skips the local preview");
  return Promise.resolve();
}
