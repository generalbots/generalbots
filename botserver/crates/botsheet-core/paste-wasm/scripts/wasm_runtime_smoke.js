#!/usr/bin/env node
"use strict";
/*
 * #4836 — real wasm32 runtime parity smoke for the shared tabular-text decoder
 * and rectangular-paste planner ABI.
 * Usage: node botserver/crates/botsheet-core/paste-wasm/scripts/wasm_runtime_smoke.js <paste.wasm>
 */
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const wasmPath = process.argv[2] || path.join(
  process.cwd(), "target/wasm32-unknown-unknown/release/botsheet_paste_wasm.wasm"
);
const bytes = fs.readFileSync(wasmPath);
const planApi = require(path.resolve(__dirname,
  "../../../../../botui/ui/suite/sheet/js/sheet-paste-plan.js"));
const codec = require(path.resolve(__dirname,
  "../../../../../botui/ui/suite/sheet/js/sheet-paste-codec.js"));
const fixture = JSON.parse(fs.readFileSync(path.join(__dirname, "../fixtures/issue_4836_paste_special.json"), "utf8"));
const module = new WebAssembly.Module(bytes);
assert.strictEqual(WebAssembly.Module.imports(module).length, 0, "paste wasm declares no imports");
const instance = new WebAssembly.Instance(module, {});
const exports = instance.exports;
assert.strictEqual(exports.gb_sheet_paste_protocol_version(), 1);

function call(requestText) {
  const input = new TextEncoder().encode(requestText);
  const inputPtr = exports.gb_sheet_paste_alloc(input.length);
  const outputPtr = exports.gb_sheet_paste_alloc(1048576);
  assert(inputPtr && outputPtr, "bounded allocations succeed");
  try {
    new Uint8Array(exports.memory.buffer).set(input, inputPtr);
    const written = exports.gb_sheet_paste_eval(inputPtr, input.length, outputPtr, 1048576);
    assert(written > 0, "request evaluates: " + written);
    return new TextDecoder().decode(new Uint8Array(exports.memory.buffer, outputPtr, written));
  } finally {
    exports.gb_sheet_paste_free(inputPtr, input.length);
    exports.gb_sheet_paste_free(outputPtr, 1048576);
  }
}

for (const sample of fixture.decoder) {
  const encoded = codec.encodeDecodeRequest(sample.text);
  const output = call(encoded);
  assert.strictEqual(output, call(encoded), "decode is deterministic");
  const outcome = codec.decodeDecodeResponseText(output);
  assert.strictEqual(outcome.status, "ok", "decode accepted");
  assert.deepStrictEqual(outcome.rows, sample.rows, "decoder parity");
  assert.deepStrictEqual(planApi.decodeText(sample.text), sample.rows, "JS decoder parity");
  assert.notStrictEqual(output, null);
}

for (const mode of ["values", "formulas", "formats", "all"]) {
  const request = planApi.buildPlanRequest(Object.assign({}, fixture.plan, { mode }));
  const encoded = codec.encodePlanRequest(request);
  const output = call(encoded);
  assert.strictEqual(output, call(encoded), "plan is deterministic");
  const outcome = codec.decodePlanResponseText(output);
  assert.strictEqual(outcome.status, "ok", "plan accepted");
  assert.deepStrictEqual(outcome.plan, planApi.planRectangularPaste(request), "WASM/JS plan parity");
  const expected = fixture.expected[mode];
  assert.strictEqual(outcome.plan.cells.length, 1, "one destination cell");
  const cell = outcome.plan.cells[0];
  assert.strictEqual(cell.address, expected.address);
  assert.deepStrictEqual(cell.value, expected.value);
  assert.deepStrictEqual(cell.formula, expected.formula);
  assert.deepStrictEqual(cell.style, expected.style);
}

const bogus = codec.encodePlanRequest(planApi.buildPlanRequest(Object.assign({}, fixture.plan, { mode: "all" })))
  .replace("META\tall", "META\tbogus");
const refused = codec.decodePlanResponseText(call(bogus));
assert.strictEqual(refused.status, "refused");
assert.strictEqual(refused.code, "unknown-mode");

const overBudget = codec.encodePlanRequest({ mode: "values", source_start_row: 0, source_start_col: 0,
  dest_start_row: 0, dest_start_col: 0, rows: 101, cols: 100, cells: [] });
const overRefused = codec.decodePlanResponseText(call(overBudget));
assert.strictEqual(overRefused.status, "refused");
assert.strictEqual(overRefused.code, "over-budget");

const small = exports.gb_sheet_paste_alloc(8);
const input = new TextEncoder().encode(codec.encodeDecodeRequest("a"));
const inputPtr = exports.gb_sheet_paste_alloc(input.length);
new Uint8Array(exports.memory.buffer).set(input, inputPtr);
assert(exports.gb_sheet_paste_eval(inputPtr, input.length, small, 8) < 0, "short output reports capacity");
exports.gb_sheet_paste_free(small, 8);
exports.gb_sheet_paste_free(inputPtr, input.length);
assert.strictEqual(exports.gb_sheet_paste_alloc(0), 0);
assert.strictEqual(exports.gb_sheet_paste_alloc(2 * 1024 * 1024), 0);
console.log("#4836 paste WASM runtime parity smoke passed");
