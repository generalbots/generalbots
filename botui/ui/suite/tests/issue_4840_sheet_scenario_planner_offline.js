#!/usr/bin/env node
"use strict";
/*
 * #4840 — offline regression for the shared scenario planner, shipped worker
 * and client fallback/late-response safety.
 * Run: node botui/ui/suite/tests/issue_4840_sheet_scenario_planner_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const planner = require(path.join(ROOT, "botui/ui/suite/sheet/js/sheet-scenario-plan.js"));
const clientApi = require(path.join(ROOT, "botui/ui/suite/sheet/js/sheet-scenario-client.js"));

function fixture(overrides) {
  const base = {
    base_revision: "7",
    snapshot_revision: "7",
    cells: [
      { sheet_id: "sheet-1", address: "B2", value: "2" },
      { sheet_id: "sheet-1", address: "B3", value: "5" },
    ],
    edits: [
      { sheet_id: "sheet-1", address: "B3", value: "6" },
      { sheet_id: "sheet-1", address: "B2", value: "4" },
    ],
    protected: [],
  };
  return Object.assign({}, base, overrides || {});
}

// --- planner: ordered all-or-nothing change set and inverse ---
const original = fixture();
const beforeSnapshot = JSON.stringify(original);
const plan = planner.stageScenario(original);
assert.strictEqual(JSON.stringify(original), beforeSnapshot, "planner never mutates input");
assert.strictEqual(plan.ok, true);
assert.deepStrictEqual(plan.plan.changes.map((c) => c.address), ["B2", "B3"]);
assert.deepStrictEqual(plan.plan.changes[0], {
  sheet_id: "sheet-1", address: "B2", before: "2", after: "4",
});
assert.strictEqual(plan.plan.changes[1].before, "5");
assert.strictEqual(plan.plan.changes[1].after, "6");
const unchanged = planner.stageScenario(fixture({
  edits: [
    { sheet_id: "sheet-1", address: "B2", value: "2" },
    { sheet_id: "sheet-1", address: "B3", value: "5" },
  ],
}));
assert.strictEqual(unchanged.ok, true);
assert.strictEqual(unchanged.plan.changes.length, 0);

const inverse = planner.stageScenario(fixture({
  snapshot_revision: "8",
  base_revision: "8",
  cells: [
    { sheet_id: "sheet-1", address: "B2", value: "4" },
    { sheet_id: "sheet-1", address: "B3", value: "6" },
  ],
  edits: [
    { sheet_id: "sheet-1", address: "B2", value: "2" },
    { sheet_id: "sheet-1", address: "B3", value: "5" },
  ],
}));
assert.strictEqual(inverse.ok, true);
assert.deepStrictEqual(inverse.plan.changes.map((c) => [c.address, c.before, c.after]), [
  ["B2", "4", "2"], ["B3", "6", "5"],
]);

// Matching refusals: stale revision, protected B3 and missing target.
const stale = planner.stageScenario(fixture({ base_revision: "6" }));
assert.strictEqual(stale.ok, false);
assert.strictEqual(stale.code, "stale-revision");
const blocked = planner.stageScenario(fixture({ protected: [{ sheet_id: "sheet-1", address: "B3" }] }));
assert.strictEqual(blocked.ok, false);
assert.strictEqual(blocked.code, "protected-cell");
assert.ok(blocked.detail.includes("B3"));
const missing = planner.stageScenario(fixture({
  cells: [{ sheet_id: "sheet-1", address: "B2", value: "2" }],
}));
assert.strictEqual(missing.ok, false);
assert.strictEqual(missing.code, "missing-cell");

// --- deterministic text protocol matching scenario_codec.rs ---
const encoded = planner.encodeRequest(original);
const decoded = planner.decodeRequest(encoded);
assert.deepStrictEqual(decoded.cells.map((c) => [c.address, c.value]), [["B2", "2"], ["B3", "5"]]);
assert.strictEqual(encoded,
  "gb-sheet-scenario-v1\nBASE\t7\nSNAPSHOT\t7\n" +
  "CELL\tsheet-1\tB2\t2\nCELL\tsheet-1\tB3\t5\n" +
  "EDIT\tsheet-1\tB3\t6\nEDIT\tsheet-1\tB2\t4\n");
assert.strictEqual(planner.planScenarioText(encoded),
  "gb-sheet-scenario-response-v1\nSTATUS\tok\nPLAN\t7\n" +
  "CHANGE\tsheet-1\tB2\t2\t4\nCHANGE\tsheet-1\tB3\t5\t6\n");
assert.deepStrictEqual(planner.decodeResponse(planner.planScenarioText(encoded)).plan, plan.plan);
const escaped = fixture({
  edits: [{ sheet_id: "sheet-1", address: "B2", value: "a\tb\nc\\d" }],
});
assert.strictEqual(planner.decodeRequest(planner.encodeRequest(escaped)).edits[0].value, "a\tb\nc\\d");
assert.throws(() => planner.decodeRequest("bogus\n"), /malformed-encoding/);
assert.throws(() => planner.decodeResponse("bogus\n"), /malformed-encoding/);

// --- shipped worker harness: rules fallback, saved:false, cancellation ---
function workerHarness(extra) {
  const context = Object.assign({
    console, Promise, Date, Math, JSON, Array, Object, String, Number, isFinite, RegExp,
    Uint8Array, TextEncoder, TextDecoder,
    GBSheetScenarioPlan: planner,
    postMessage(message) { context.posted.push(message); },
    posted: [],
  }, extra || {});
  context.self = context;
  context.globalThis = context;
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/sheet/js/sheet-scenario-worker.js"), context,
    { filename: "sheet-scenario-worker.js" });
  return context;
}

(async function run() {
  const worker = workerHarness();
  worker.onmessage({ data: { type: "gb-sheet-scenario-init", requestId: "init-1" } });
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.strictEqual(worker.posted[0].type, "gb-sheet-scenario-init-ok");
  assert.strictEqual(worker.posted[0].mode, "rules");
  assert.strictEqual(worker.posted[0].saved, false);

  worker.onmessage({
    data: { type: "gb-sheet-scenario-plan", requestId: "p1", revision: 3, request: fixture() },
  });
  const response = worker.posted.find((m) => m.requestId === "p1");
  assert.ok(response && response.type === "gb-sheet-scenario-response");
  assert.strictEqual(response.saved, false, "worker plan never claims a save");
  assert.strictEqual(response.mode, "rules");
  assert.strictEqual(response.outcome.ok, true);
  assert.strictEqual(response.outcome.plan.changes.length, 2);

  worker.onmessage({
    data: { type: "gb-sheet-scenario-plan", requestId: "p2", revision: 4,
      request: fixture({ protected: [{ sheet_id: "sheet-1", address: "B3" }] }) },
  });
  const refused = worker.posted.find((m) => m.requestId === "p2");
  assert.strictEqual(refused.saved, false);
  assert.strictEqual(refused.outcome.ok, false);
  assert.strictEqual(refused.outcome.code, "protected-cell");

  const beforeCancel = worker.posted.length;
  worker.onmessage({ data: { type: "gb-sheet-scenario-cancel", requestId: "p3" } });
  worker.onmessage({
    data: { type: "gb-sheet-scenario-plan", requestId: "p3", revision: 5, request: fixture() },
  });
  assert.strictEqual(worker.posted.length, beforeCancel, "cancelled plan produces no response");

  // --- client: worker, late/stale discard, disable fallback, createWorker URL ---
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
  const record = client.plan(fixture(), 7, () => { calls += 1; });
  assert.strictEqual(fake.messages.length, 1);
  assert.strictEqual(fake.messages[0].type, "gb-sheet-scenario-plan");
  assert.strictEqual(fake.messages[0].revision, 7);
  assert.strictEqual(record.saved, false);
  assert.strictEqual(record.done, false);
  const received = client.receive({
    type: "gb-sheet-scenario-response",
    requestId: record.requestId,
    revision: 7,
    outcome: planner.stageScenario(fixture()),
    mode: "wasm",
    saved: true,
  });
  assert.strictEqual(received, record);
  assert.strictEqual(record.source, "wasm");
  assert.strictEqual(record.saved, false, "worker response cannot report a saved write");
  assert.strictEqual(record.done, true);
  assert.strictEqual(record.outcome.ok, true);
  assert.strictEqual(calls, 1);

  // Late or revision-stale response is discarded.
  const late = client.plan(fixture(), 8);
  const ignored = client.receive({
    type: "gb-sheet-scenario-response", requestId: record.requestId, revision: 7,
    outcome: planner.stageScenario(fixture()), mode: "wasm", saved: true,
  });
  assert.strictEqual(ignored, null, "late/unknown response ignored");
  const staleRevision = client.receive({
    type: "gb-sheet-scenario-response", requestId: late.requestId, revision: 7,
    outcome: planner.stageScenario(fixture()), mode: "wasm", saved: true,
  });
  assert.strictEqual(staleRevision, null, "stale revision ignored");
  assert.strictEqual(late.stale, true);
  assert.strictEqual(late.done, false);
  const current = client.plan(fixture(), 9);
  assert.strictEqual(client.receive({
    type: "gb-sheet-scenario-response", requestId: current.requestId, revision: 9,
    outcome: planner.stageScenario(fixture()), mode: "rules", saved: false,
  }), current);
  assert.strictEqual(current.saved, false);
  assert.strictEqual(current.source, "worker");

  // Disable mid-flight: fallback preserves input, never claims a write, late answer ignored.
  const pending = client.plan(fixture({
    edits: [{ sheet_id: "sheet-1", address: "B2", value: "9" }],
  }), 10);
  client.disable();
  assert.strictEqual(pending.done, true);
  assert.strictEqual(pending.source, "fallback");
  assert.strictEqual(pending.saved, false);
  assert.strictEqual(pending.error, "worker-disabled");
  assert.strictEqual(pending.input.edits[0].value, "9", "fallback preserves user input");
  assert.strictEqual(pending.outcome.ok, true);
  assert.strictEqual(pending.outcome.plan.changes[0].after, "9");
  const afterDisable = client.receive({
    type: "gb-sheet-scenario-response", requestId: pending.requestId, revision: 10,
    outcome: planner.stageScenario(fixture()), mode: "wasm", saved: true,
  });
  assert.strictEqual(afterDisable, null, "late response after disable is ignored");
  assert.strictEqual(pending.saved, false);
  assert.strictEqual(pending.outcome.plan.changes[0].after, "9");

  // Worker error/malformed outcome falls back with the same draft.
  const errorWorker = fakeWorker();
  const errorClient = clientApi.createClient({ worker: errorWorker, revision: 4 });
  const errored = errorClient.plan(fixture(), 4);
  errorClient.receive({
    type: "gb-sheet-scenario-error", requestId: errored.requestId, revision: 4,
    code: "worker-unavailable",
  });
  assert.strictEqual(errored.source, "fallback");
  assert.strictEqual(errored.done, true);
  assert.strictEqual(errored.saved, false);
  assert.strictEqual(errored.outcome.ok, true);
  const workerless = clientApi.createClient({ disabled: true }).plan(fixture(), 1);
  assert.strictEqual(workerless.source, "fallback");
  assert.strictEqual(workerless.saved, false);
  assert.strictEqual(workerless.outcome.ok, true);

  // createWorker builds a real URL-backed Worker and wires listeners.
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
    const auto = clientApi.createWorker({ workerUrl: "/suite/sheet/js/sheet-scenario-worker.js" });
    assert.strictEqual(auto.disabled, false, "createWorker enables URL-backed worker");
    assert.ok(auto.worker instanceof FakeWorker);
    assert.strictEqual(createdUrl, "/suite/sheet/js/sheet-scenario-worker.js");
    const autoRecord = auto.plan(fixture(), 3);
    assert.strictEqual(autoRecord.done, false);
    assert.strictEqual(autoRecord.saved, false);
    assert.strictEqual(auto.worker.messages[0].type, "gb-sheet-scenario-plan");
    assert.strictEqual(typeof auto.worker.listeners.message, "function");
    assert.strictEqual(typeof auto.worker.listeners.error, "function");
    auto.worker.listeners.message({
      data: {
        type: "gb-sheet-scenario-response", requestId: autoRecord.requestId, revision: 3,
        outcome: planner.stageScenario(fixture()), mode: "wasm", saved: false,
      },
    });
    assert.strictEqual(autoRecord.done, true);
    assert.strictEqual(autoRecord.source, "wasm");
    assert.strictEqual(auto.worker.listeners.error(), undefined);
    assert.strictEqual(auto.disabled, true, "worker error disables future requests");
    const afterError = auto.plan(fixture(), 4);
    assert.strictEqual(afterError.source, "fallback");
    assert.strictEqual(afterError.saved, false);
  } finally {
    if (originalWorker === undefined) delete global.Worker;
    else global.Worker = originalWorker;
  }

  // --- source/UI wiring checks ---
  const workerSource = read("botui/ui/suite/sheet/js/sheet-scenario-worker.js");
  assert.ok(workerSource.includes("gb_sheet_scenario_eval") && workerSource.includes("saved: false"));
  const clientSource = read("botui/ui/suite/sheet/js/sheet-scenario-client.js");
  assert.ok(clientSource.includes("saved: false") && clientSource.includes("never"));
  const html = read("botui/ui/suite/sheet/sheet.html");
  for (const needle of [
    'meta name="gb-sheet-scenario-wasm-url"',
    "GB_SHEET_SCENARIO_WASM_URL",
    "GBSheetScenarioWorkerUrl",
    "sheet-scenario-plan.js", "sheet-scenario-wasm.js", "sheet-scenario-client.js",
    "42b_structured_scenarios_preview.js", "42_structured_scenarios.js",
  ]) assert.ok(html.includes(needle), "sheet.html missing " + needle);
  assert.ok(html.indexOf("sheet-scenario-plan.js") < html.indexOf("sheet-scenario-client.js"));
  assert.ok(html.indexOf("sheet-scenario-client.js") < html.indexOf("42b_structured_scenarios_preview.js"));
  assert.ok(html.indexOf("42b_structured_scenarios_preview.js") < html.indexOf("42_structured_scenarios.js"));
  assert.ok(read("botui/ui/suite/sheet/js/modules-sheet-advanced/38a_structured_commit.js").includes("writeValues"));
  const batchSource = read("botui/ui/suite/sheet/js/constants/05a4_sheet_api_batch.js");
  assert.ok(batchSource.includes("applyScenario") && batchSource.includes("applyCells"));
  assert.ok(batchSource.includes("/api/sheet/cells/batch"));
  const previewSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/42b_structured_scenarios_preview.js");
  assert.ok(previewSource.includes("GBSheetScenarioClient") &&
    previewSource.includes("invalidate") && previewSource.includes("disableWorker"));
  const scenesSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/42_structured_scenarios.js");
  assert.ok(scenesSource.includes("SheetStructuredScenariosPreview") && scenesSource.includes("previewScenario"));
  const commitSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/38a_structured_commit.js");
  assert.ok(!commitSource.includes("SheetAPI.applyCells"), "commit must keep timeout/undo/reconcile path");
  assert.ok(commitSource.includes("timedBatchRequest") && commitSource.includes("updateCells"));
  const undoSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js");
  assert.ok(undoSource.includes("requestRange(null, { force: true })"),
    "undo refreshes recalculated dependents from the server");

  // Preview keys exist in all ten locale catalogs.
  const keys = [
    "sheet-structured-scenario-preview-refused",
    "sheet-structured-scenario-preview-unchanged",
    "sheet-structured-scenario-preview-ready",
  ];
  for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
    const catalog = read("botlib/locales/" + locale + "/sheet-structured.ftl");
    for (const key of keys) assert.ok(catalog.includes(key + " ="), "missing " + key + " in " + locale);
  }

  console.log("issue 4840 sheet scenario planner/worker offline: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
