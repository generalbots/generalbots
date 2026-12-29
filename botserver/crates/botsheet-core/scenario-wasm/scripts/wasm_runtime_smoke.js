#!/usr/bin/env node
"use strict";
/*
 * #4840 — real wasm32 runtime parity smoke for the shared scenario planner.
 * Usage: node botserver/crates/botsheet-core/scenario-wasm/scripts/wasm_runtime_smoke.js <scenario.wasm>
 */
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const wasmPath = process.argv[2] || path.join(
  process.cwd(), "target/wasm32-unknown-unknown/release/botsheet_scenario_wasm.wasm"
);
const bytes = fs.readFileSync(wasmPath);
const planApi = require(path.resolve(__dirname,
  "../../../../../botui/ui/suite/sheet/js/sheet-scenario-plan.js"));
const wasmModule = new WebAssembly.Module(bytes);
assert.strictEqual(WebAssembly.Module.imports(wasmModule).length, 0, "scenario wasm declares no imports");
const instance = new WebAssembly.Instance(wasmModule, {});
const wasmExports = instance.exports;
assert.strictEqual(wasmExports.gb_sheet_scenario_protocol_version(), 1);
assert.strictEqual(typeof wasmExports.gb_sheet_scenario_alloc, "function");
assert.strictEqual(typeof wasmExports.gb_sheet_scenario_free, "function");
assert.strictEqual(typeof wasmExports.gb_sheet_scenario_eval, "function");

function call(requestText) {
  const input = new TextEncoder().encode(requestText);
  const inputPtr = wasmExports.gb_sheet_scenario_alloc(input.length);
  const outputPtr = wasmExports.gb_sheet_scenario_alloc(1048576);
  assert(inputPtr && outputPtr, "bounded allocations succeed");
  try {
    new Uint8Array(wasmExports.memory.buffer).set(input, inputPtr);
    const written = wasmExports.gb_sheet_scenario_eval(inputPtr, input.length, outputPtr, 1048576);
    assert(written > 0, "request evaluates: " + written);
    return new TextDecoder().decode(new Uint8Array(wasmExports.memory.buffer, outputPtr, written));
  } finally {
    wasmExports.gb_sheet_scenario_free(inputPtr, input.length);
    wasmExports.gb_sheet_scenario_free(outputPtr, 1048576);
  }
}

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
const expanded = planApi.encodeRequest(base);
const output = call(expanded);
assert.strictEqual(output, call(expanded), "plan is deterministic");
const outcome = planApi.decodeResponse(output);
assert.strictEqual(outcome.ok, true, "plan accepted");
assert.deepStrictEqual(outcome.plan, planApi.stageScenario(base).plan, "WASM/JS plan parity");
assert.deepStrictEqual(outcome.plan.changes.map((change) => change.address), ["B2", "B3"]);
assert.strictEqual(outcome.plan.changes[0].before, "2");
assert.strictEqual(outcome.plan.changes[0].after, "4");
const inverseRequest = {
  base_revision: "8",
  snapshot_revision: "8",
  cells: [
    { sheet_id: "sheet-1", address: "B2", value: "4" },
    { sheet_id: "sheet-1", address: "B3", value: "6" },
  ],
  edits: [
    { sheet_id: "sheet-1", address: "B2", value: "2" },
    { sheet_id: "sheet-1", address: "B3", value: "5" },
  ],
  protected: [],
};
const inverseOutcome = planApi.decodeResponse(call(planApi.encodeRequest(inverseRequest)));
assert.strictEqual(inverseOutcome.ok, true, "inverse plan accepted");
assert.deepStrictEqual(inverseOutcome.plan, planApi.stageScenario(inverseRequest).plan, "inverse WASM/JS parity");
assert.deepStrictEqual(inverseOutcome.plan.changes.map((change) => [change.before, change.after]), [["4", "2"], ["6", "5"]]);
const stale = planApi.decodeResponse(call(planApi.encodeRequest(Object.assign({}, base, { base_revision: "6" }))));
assert.strictEqual(stale.ok, false);
assert.strictEqual(stale.code, "stale-revision");
const blocked = planApi.decodeResponse(call(planApi.encodeRequest(Object.assign({}, base, {
  protected: [{ sheet_id: "sheet-1", address: "B3" }],
}))));
assert.strictEqual(blocked.ok, false);
assert.strictEqual(blocked.code, "protected-cell");
const missing = planApi.decodeResponse(call(planApi.encodeRequest(Object.assign({}, base, {
  cells: [{ sheet_id: "sheet-1", address: "B2", value: "2" }],
}))));
assert.strictEqual(missing.ok, false);
assert.strictEqual(missing.code, "missing-cell");

const small = wasmExports.gb_sheet_scenario_alloc(8);
const input = new TextEncoder().encode(planApi.encodeRequest(base));
const inputPtr = wasmExports.gb_sheet_scenario_alloc(input.length);
new Uint8Array(wasmExports.memory.buffer).set(input, inputPtr);
assert(wasmExports.gb_sheet_scenario_eval(inputPtr, input.length, small, 8) < 0, "short output reports capacity");
wasmExports.gb_sheet_scenario_free(small, 8);
wasmExports.gb_sheet_scenario_free(inputPtr, input.length);
assert.strictEqual(wasmExports.gb_sheet_scenario_alloc(0), 0);
assert.strictEqual(wasmExports.gb_sheet_scenario_alloc(2 * 1024 * 1024), 0);
console.log("#4840 scenario WASM runtime parity smoke passed");
