#!/usr/bin/env node
"use strict";
/*
 * #4838 — offline regression for typed pivot-cache planning, native/WASM
 * protocol parity, worker fallback/late-response safety and preview wiring.
 * Run: node botui/ui/suite/sheet/tests/issue_4838_pivot_cache_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SHEET = path.resolve(__dirname, "..");
const ROOT = path.resolve(SHEET, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const plain = (value) => JSON.parse(JSON.stringify(value));
const planner = require(path.join(SHEET, "js/pivot-cache-plan.js"));
const clientApi = require(path.join(SHEET, "js/pivot-cache-client.js"));
const fixture = JSON.parse(read(
  "botserver/crates/botsheet-core/pivot-wasm/fixtures/issue_4838_pivot_cache.json"));

const v = {
  text: (value) => ({ kind: "text", value }),
  num: (value) => ({ kind: "number", value }),
  bool: (value) => ({ kind: "boolean", value }),
  err: (value) => ({ kind: "error", value }),
  blank: { kind: "blank" }
};
const textIdsRequest = {
  columns: 2,
  rows: [
    [v.text("001"), v.num(10)],
    [v.text("1"), v.num(20)],
    [v.text("001"), v.num(5)]
  ]
};
const mixedRequest = {
  columns: 4,
  rows: [
    [v.text("001"), v.num(10), v.bool(true), v.err("#DIV/0!")],
    [v.text("1"), v.num(0), v.bool(false), v.text("")],
    [v.num(1), v.blank, v.text("TRUE"), v.blank],
    [v.num(0), v.num(2), v.blank, v.text(" ")]
  ]
};

// --- shared typed identity and legacy classification ---
assert.deepStrictEqual(planner.fromUntypedText("001"), v.text("001"));
assert.deepStrictEqual(planner.fromUntypedText("1"), v.num(1));
assert.deepStrictEqual(planner.fromUntypedText(""), v.text(""));
assert.deepStrictEqual(planner.fromUntypedText("  "), v.text("  "));
assert.deepStrictEqual(planner.fromUntypedText("#div/0!"), v.err("#DIV/0!"));
assert.deepStrictEqual(planner.fromUntypedText("TRUE"), v.bool(true));
assert.deepStrictEqual(planner.fromCell(null, null), v.blank);
assert.deepStrictEqual(planner.fromCell({ t: "empty", v: "" }, "xlsx"), v.blank);
assert.deepStrictEqual(planner.fromCell({ t: "text", v: "1" }, "1"), v.text("1"));
assert.deepStrictEqual(planner.fromCell({ t: "number", v: 0 }, "0"), v.num(0));
assert.deepStrictEqual(planner.fromCell({ t: "number", v: NaN }, null), v.err("#NUM!"));
assert.deepStrictEqual(planner.valueFromCell({ value: "001" }), v.text("001"));
assert.deepStrictEqual(planner.valueFromCell({ value: "1", typed: { t: "text", v: "1" } }), v.text("1"));
assert.deepStrictEqual(planner.valueFromCell({ value: "1", typed: { t: "number", v: 1 } }), v.num(1));
assert.deepStrictEqual(planner.valueFromCell({ value: "", typed: { t: "text", v: "" } }), v.text(""));
assert.deepStrictEqual(planner.valueFromCell({ value: "", typed: { t: "empty" } }), v.blank);
assert.deepStrictEqual(planner.valueFromCell({ value: "TRUE", typed: { t: "bool", v: true } }), v.bool(true));
assert.deepStrictEqual(planner.valueFromCell({ value: "TRUE", typed: { t: "text", v: "TRUE" } }), v.text("TRUE"));
assert.deepStrictEqual(planner.valueFromCell(null), v.blank);

// --- text-ID groups: item order, record indexes, metadata, determinism ---
const textIds = planner.planPivot(textIdsRequest);
assert.strictEqual(textIds.ok, true);
assert.strictEqual(textIds.plan.columns, 2);
assert.deepStrictEqual(textIds.plan.fields[0].sharedItems, [v.text("001"), v.text("1")]);
assert.deepStrictEqual(textIds.plan.fields[1].sharedItems, [v.num(10), v.num(20), v.num(5)]);
assert.deepStrictEqual(textIds.plan.records.map((record) => record.cells),
  [[0, 0], [1, 1], [0, 2]]);
assert.strictEqual(textIds.plan.fields[0].containsString, true);
assert.strictEqual(textIds.plan.fields[0].containsNumber, false);
assert.strictEqual(textIds.plan.fields[0].containsMixedTypes, false);
assert.strictEqual(textIds.plan.fields[1].containsNumber, true);
assert.strictEqual(textIds.plan.fields[1].containsInteger, true);
assert.deepStrictEqual(planner.planPivot(textIdsRequest), textIds, "planning is deterministic");
const groups = {};
let total = 0;
for (const record of textIds.plan.records) {
  const label = textIds.plan.fields[0].sharedItems[record.cells[0]].value;
  const amount = textIds.plan.fields[1].sharedItems[record.cells[1]].value;
  groups[label] = (groups[label] || 0) + amount;
  total += amount;
}
assert.strictEqual(groups["001"], 15);
assert.strictEqual(groups["1"], 20);
assert.strictEqual(total, 35);

// --- mixed fixture: numeric 1, zero, blank/missing, empty text, bools,
// errors, whitespace and formula-cached numeric result ---
const mixed = planner.planPivot(mixedRequest);
assert.strictEqual(mixed.ok, true);
assert.deepStrictEqual(mixed.plan.fields[0].sharedItems,
  [v.text("001"), v.text("1"), v.num(1), v.num(0)]);
assert.strictEqual(mixed.plan.fields[0].containsString, true);
assert.strictEqual(mixed.plan.fields[0].containsNumber, true);
assert.strictEqual(mixed.plan.fields[0].containsInteger, true);
assert.strictEqual(mixed.plan.fields[0].containsMixedTypes, true);
assert.strictEqual(mixed.plan.fields[1].containsBlank, true);
assert.deepStrictEqual(mixed.plan.fields[1].sharedItems, [v.num(10), v.num(0), v.num(2)]);
assert.strictEqual(mixed.plan.fields[2].containsBoolean, true);
assert.strictEqual(mixed.plan.fields[2].containsString, true);
assert.strictEqual(mixed.plan.fields[2].containsBlank, true);
assert.deepStrictEqual(mixed.plan.fields[3].sharedItems,
  [v.err("#DIV/0!"), v.text(""), v.text(" ")]);
assert.strictEqual(mixed.plan.fields[3].containsError, true);
assert.strictEqual(mixed.plan.fields[3].containsString, true);
assert.strictEqual(mixed.plan.fields[3].containsBlank, true);
assert.deepStrictEqual(mixed.plan.records.map((record) => record.cells), [
  [0, 0, 0, 0],
  [1, 1, 1, 1],
  [2, null, 2, null],
  [3, 2, null, 2]
]);
assert.deepStrictEqual(planner.planPivot(mixedRequest), mixed, "mixed plan deterministic");

// --- protocol bytes match the shared native/WASM fixture ---
for (const [name, request, requestObj] of [
  ["text_ids", fixture.text_ids.request, textIdsRequest],
  ["mixed_types", fixture.mixed_types.request, mixedRequest]
]) {
  assert.strictEqual(planner.encodePlanRequest(requestObj), request, name + " request bytes");
  const response = planner.planPivotText(request);
  assert.strictEqual(response, fixture[name].response, name + " response bytes");
  assert.strictEqual(planner.encodeResponse(planner.planPivot(requestObj)), response);
  const decoded = planner.decodeResponse(response);
  assert.strictEqual(decoded.ok, true);
  assert.deepStrictEqual(decoded.plan, planner.planPivot(requestObj).plan);
}
assert.ok(fixture.bad_index.response.includes("STATUS\trefused\tunresolved-item-index\t"));
assert.strictEqual(planner.planPivotText(fixture.bad_index.request), fixture.bad_index.response);
assert.throws(() => planner.planPivotText(fixture.malformed), /malformed-encoding/);
assert.throws(() => planner.decodeRequestText("gb-pivot-cache-v1\nOP\tplan\nCOLS\t0\n"));
assert.strictEqual(planner.planPivot({
  columns: 1,
  rows: [[v.text("a")], [v.text("a"), v.text("b")]]
}).code, "width-mismatch");
assert.strictEqual(planner.planPivot({
  columns: 1,
  rows: [[v.num(NaN)]]
}).code, "non-finite-input");

// --- bad index / duplicate / blank rejection on the JS mirror ---
const badPlan = {
  columns: 1,
  fields: [{ sharedItems: [v.text("001")] }],
  records: [{ cells: [9] }]
};
const badCheck = planner.validatePlan(badPlan);
assert.strictEqual(badCheck.ok, false);
assert.strictEqual(badCheck.code, "unresolved-item-index");
assert.strictEqual(
  planner.planPivotText(planner.encodeValidateRequest(badPlan)),
  fixture.bad_index.response
);
const duplicatePlan = {
  columns: 1,
  fields: [{ sharedItems: [v.text("001"), v.text("001")] }],
  records: []
};
assert.strictEqual(planner.validatePlan(duplicatePlan).code, "duplicate-shared-item");
const blankItemPlan = {
  columns: 1,
  fields: [{ sharedItems: [v.blank] }],
  records: []
};
assert.strictEqual(planner.validatePlan(blankItemPlan).code, "blank-shared-item");
const widthPlan = {
  columns: 2,
  fields: [{ sharedItems: [] }, { sharedItems: [] }],
  records: [{ cells: [null] }]
};
assert.strictEqual(planner.validatePlan(widthPlan).code, "record-width-mismatch");

// --- client fallback preserves input and never reports a saved write ---
const disabledClient = clientApi.createClient({ disabled: true });
let fallbackCalls = 0;
const fallbackRecord = disabledClient.plan(textIdsRequest, 2, () => { fallbackCalls += 1; });
assert.strictEqual(fallbackRecord.done, true);
assert.strictEqual(fallbackRecord.source, "fallback");
assert.strictEqual(fallbackRecord.saved, false);
assert.strictEqual(fallbackRecord.error, "worker-disabled");
assert.deepStrictEqual(fallbackRecord.input, textIdsRequest, "fallback preserves typed input");
assert.deepStrictEqual(fallbackRecord.outcome, textIds);
assert.strictEqual(fallbackCalls, 1);

function fakeWorker() {
  return {
    messages: [],
    listeners: {},
    postMessage(message) { this.messages.push(message); },
    addEventListener(type, fn) { this.listeners[type] = fn; }
  };
}
const fake = fakeWorker();
const workerClient = clientApi.createClient({ worker: fake, revision: 5 });
let doneCalls = 0;
const liveRecord = workerClient.plan(textIdsRequest, 5, () => { doneCalls += 1; });
assert.strictEqual(fake.messages.length, 1);
assert.strictEqual(fake.messages[0].type, "gb-pivot-cache-plan");
assert.strictEqual(fake.messages[0].revision, 5);
assert.strictEqual(liveRecord.done, false);
assert.strictEqual(liveRecord.saved, false);
assert.deepStrictEqual(liveRecord.input, textIdsRequest);
const received = workerClient.receive({
  type: "gb-pivot-cache-response",
  requestId: liveRecord.requestId,
  revision: 5,
  outcome: textIds,
  mode: "wasm",
  saved: true
});
assert.strictEqual(received, liveRecord);
assert.strictEqual(liveRecord.done, true);
assert.strictEqual(liveRecord.source, "wasm");
assert.strictEqual(liveRecord.saved, false, "worker response cannot claim a save");
assert.deepStrictEqual(liveRecord.outcome, textIds);
assert.strictEqual(doneCalls, 1);

// Late/stale response is discarded.
const stalePending = workerClient.plan(textIdsRequest, 6);
const staleReply = workerClient.receive({
  type: "gb-pivot-cache-response",
  requestId: stalePending.requestId,
  revision: 5,
  outcome: textIds,
  mode: "wasm",
  saved: true
});
assert.strictEqual(staleReply, null, "wrong-revision reply ignored");
assert.strictEqual(stalePending.stale, true);
assert.strictEqual(stalePending.done, false);
assert.strictEqual(stalePending.saved, false);
const currentPending = workerClient.plan(textIdsRequest, 7);
const currentReply = workerClient.receive({
  type: "gb-pivot-cache-response",
  requestId: currentPending.requestId,
  revision: 7,
  outcome: textIds,
  mode: "plan",
  saved: false
});
assert.strictEqual(currentReply, currentPending);
assert.strictEqual(currentPending.source, "worker");
assert.strictEqual(currentPending.saved, false);

// Disable mid-flight: fallback preserves input and a late success is blocked.
const pendingDisable = workerClient.plan(textIdsRequest, 8);
workerClient.disable();
assert.strictEqual(pendingDisable.done, true);
assert.strictEqual(pendingDisable.source, "fallback");
assert.strictEqual(pendingDisable.saved, false);
assert.deepStrictEqual(pendingDisable.input, textIdsRequest);
assert.deepStrictEqual(pendingDisable.outcome, textIds);
const afterDisable = workerClient.receive({
  type: "gb-pivot-cache-response",
  requestId: pendingDisable.requestId,
  revision: 8,
  outcome: textIds,
  mode: "wasm",
  saved: true
});
assert.strictEqual(afterDisable, null, "late response after disable ignored");
assert.strictEqual(pendingDisable.saved, false);

// Worker error and malformed outcome fall back with the same draft.
const errorWorker = fakeWorker();
const errorClient = clientApi.createClient({ worker: errorWorker, revision: 4 });
const errored = errorClient.plan(textIdsRequest, 4);
errorClient.receive({
  type: "gb-pivot-cache-error",
  requestId: errored.requestId,
  revision: 4,
  code: "worker-unavailable"
});
assert.strictEqual(errored.source, "fallback");
assert.strictEqual(errored.done, true);
assert.strictEqual(errored.saved, false);
assert.deepStrictEqual(errored.input, textIdsRequest);
assert.strictEqual(errored.outcome.ok, true);
const malformedWorker = fakeWorker();
const malformedClient = clientApi.createClient({ worker: malformedWorker, revision: 4 });
const malformedRecord = malformedClient.plan(textIdsRequest, 4);
malformedClient.receive({
  type: "gb-pivot-cache-response",
  requestId: malformedRecord.requestId,
  revision: 4,
  outcome: { ok: true, plan: null },
  mode: "wasm",
  saved: true
});
assert.strictEqual(malformedRecord.source, "fallback");
assert.strictEqual(malformedRecord.done, true);
assert.strictEqual(malformedRecord.saved, false);
assert.strictEqual(malformedRecord.error, "malformed-response");
assert.strictEqual(malformedRecord.outcome.ok, true);

// Validation request path and fallback.
const validateWorker = fakeWorker();
const validateClient = clientApi.createClient({ worker: validateWorker, revision: 2 });
const validateRecord = validateClient.validate(badPlan, 2);
assert.strictEqual(validateWorker.messages[0].type, "gb-pivot-cache-validate");
assert.strictEqual(validateRecord.saved, false);
validateClient.receive({
  type: "gb-pivot-cache-response",
  requestId: validateRecord.requestId,
  revision: 2,
  outcome: { ok: false, code: "unresolved-item-index", detail: "bad index" },
  mode: "wasm",
  saved: true
});
assert.strictEqual(validateRecord.source, "wasm");
assert.strictEqual(validateRecord.saved, false);
assert.strictEqual(validateRecord.outcome.ok, false);
assert.strictEqual(validateRecord.outcome.code, "unresolved-item-index");
const validateFallback = clientApi.createClient({ disabled: true }).validate(badPlan, 1);
assert.strictEqual(validateFallback.source, "fallback");
assert.strictEqual(validateFallback.saved, false);
assert.strictEqual(validateFallback.outcome.code, "unresolved-item-index");

// createWorker constructs a real Worker from its URL.
const originalWorker = globalThis.Worker;
const created = [];
globalThis.Worker = function (url) {
  this.url = url;
  this.messages = [];
  this.listeners = {};
  this.postMessage = function (message) { this.messages.push(message); };
  this.addEventListener = function (type, fn) { this.listeners[type] = fn; };
  created.push(this);
};
try {
  const auto = clientApi.createWorker();
  assert(auto.worker && !auto.disabled);
  assert.strictEqual(auto.worker.url, "/suite/sheet/js/pivot-cache-worker.js");
  assert.strictEqual(created.length, 1);
} finally {
  if (originalWorker === undefined) delete globalThis.Worker;
  else globalThis.Worker = originalWorker;
}

// --- worker runtime harness (no importScripts: JS mirror mode) ---
async function testWorkerHarness() {
  const context = {
    console, Promise, Date, Math, JSON, Array, Object, String, Number,
    isFinite, RegExp, Uint8Array, TextEncoder, TextDecoder, Map, DataView,
    ArrayBuffer, parseInt, Error,
    GBSheetPivotPlan: planner,
    posted: [],
    postMessage(message) { context.posted.push(message); }
  };
  context.self = context;
  context.globalThis = context;
  vm.createContext(context);
  const workerSource = read("botui/ui/suite/sheet/js/pivot-cache-worker.js");
  assert(workerSource.includes("gb_sheet_pivot_eval") && workerSource.includes("saved: false"));
  vm.runInContext(workerSource, context, { filename: "pivot-cache-worker.js" });
  context.onmessage({ data: { type: "gb-pivot-cache-init", requestId: "init-4838" } });
  await new Promise((resolve) => setImmediate(resolve));
  assert.strictEqual(context.posted[0].type, "gb-pivot-cache-init-ok");
  assert.strictEqual(context.posted[0].mode, "plan");
  assert.strictEqual(context.posted[0].saved, false);

  context.onmessage({
    data: { type: "gb-pivot-cache-plan", requestId: "plan-4838", revision: 1, request: textIdsRequest }
  });
  const planReply = context.posted.find((message) => message.requestId === "plan-4838");
  assert.ok(planReply);
  assert.strictEqual(planReply.type, "gb-pivot-cache-response");
  assert.strictEqual(planReply.mode, "plan");
  assert.strictEqual(planReply.saved, false);
  assert.strictEqual(planReply.outcome.ok, true);
  assert.deepStrictEqual(planReply.outcome.plan.fields[0].sharedItems, [v.text("001"), v.text("1")]);
  assert.deepStrictEqual(planReply.outcome.plan.records.map((record) => record.cells),
    [[0, 0], [1, 1], [0, 2]]);

  context.onmessage({
    data: { type: "gb-pivot-cache-validate", requestId: "val-4838", revision: 2, plan: badPlan }
  });
  const validateReply = context.posted.find((message) => message.requestId === "val-4838");
  assert.ok(validateReply);
  assert.strictEqual(validateReply.saved, false);
  assert.strictEqual(validateReply.outcome.ok, false);
  assert.strictEqual(validateReply.outcome.code, "unresolved-item-index");

  context.onmessage({ data: { type: "gb-pivot-cache-cancel", requestId: "cancel-4838" } });
  const before = context.posted.length;
  context.onmessage({
    data: { type: "gb-pivot-cache-plan", requestId: "cancel-4838", revision: 3, request: mixedRequest }
  });
  assert.strictEqual(context.posted.length, before, "cancelled plan produces no reply");
  context.onmessage({
    data: { type: "gb-pivot-cache-plan", requestId: "bad-4838", revision: 4, request: { columns: 1, rows: [[{ kind: "bogus" }]] } }
  });
  const badReply = context.posted.find((message) => message.requestId === "bad-4838");
  assert.ok(badReply && badReply.type === "gb-pivot-cache-error" && badReply.saved === false);
}

(async function main() {
  await testWorkerHarness();
  console.log("#4838 offline checks passed");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
