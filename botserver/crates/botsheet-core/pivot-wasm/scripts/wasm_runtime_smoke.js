#!/usr/bin/env node
"use strict";
/*
 * #4838 — real wasm32 runtime parity proof for the typed pivot-cache planner.
 * Usage: node botserver/crates/botsheet-core/pivot-wasm/scripts/wasm_runtime_smoke.js <pivot.wasm>
 */
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const wasmPath = process.argv[2] || path.join(
  process.cwd(), "target/office-wasm/botsheet-pivot-wasm/wasm32-unknown-unknown/release/botsheet_pivot_wasm.wasm"
);
const plan = require(path.resolve(__dirname,
  "../../../../../botui/ui/suite/sheet/js/pivot-cache-plan.js"));
const fixture = JSON.parse(fs.readFileSync(path.resolve(__dirname,
  "../fixtures/issue_4838_pivot_cache.json"), "utf8"));
const bytes = fs.readFileSync(wasmPath);
const wasmModule = new WebAssembly.Module(bytes);
const imports = WebAssembly.Module.imports(wasmModule);
assert.strictEqual(imports.length, 0, "pivot wasm must declare no imports");
const instance = new WebAssembly.Instance(wasmModule, {});
const wasmExports = instance.exports;
assert.strictEqual(wasmExports.gb_sheet_pivot_protocol_version(), 1);
const encoder = new TextEncoder();
const decoder = new TextDecoder();
const MAX_OUTPUT_BYTES = 1048576;

function evaluate(text) {
  const input = encoder.encode(text);
  const inputPtr = wasmExports.gb_sheet_pivot_alloc(input.length);
  const outputPtr = wasmExports.gb_sheet_pivot_alloc(MAX_OUTPUT_BYTES);
  assert(inputPtr && outputPtr, "bounded allocations succeed");
  try {
    new Uint8Array(wasmExports.memory.buffer).set(input, inputPtr);
    const written = wasmExports.gb_sheet_pivot_eval(
      inputPtr, input.length, outputPtr, MAX_OUTPUT_BYTES
    );
    if (written <= 0) throw new Error("pivot eval failed: " + written);
    return decoder.decode(
      new Uint8Array(wasmExports.memory.buffer, outputPtr, written).slice()
    );
  } finally {
    wasmExports.gb_sheet_pivot_free(inputPtr, input.length);
    wasmExports.gb_sheet_pivot_free(outputPtr, MAX_OUTPUT_BYTES);
  }
}

for (const name of ["text_ids", "mixed_types", "bad_index"]) {
  const request = fixture[name].request;
  const expected = fixture[name].response;
  const fromJs = plan.planPivotText(request);
  assert.strictEqual(fromJs, expected, name + " JS mirror matches fixture");
  const fromWasm = evaluate(request);
  assert.strictEqual(fromWasm, expected, name + " WASM matches native fixture bytes");
  assert.strictEqual(fromWasm, fromJs, name + " WASM and JS parity");
}

// The text-ID fixture keeps text 001 distinct from text 1 and orders items stably.
const textPlan = plan.decodeResponse(evaluate(fixture.text_ids.request));
assert.strictEqual(textPlan.ok, true);
assert.deepStrictEqual(textPlan.plan.fields[0].sharedItems, [
  { kind: "text", value: "001" },
  { kind: "text", value: "1" },
]);
assert.deepStrictEqual(textPlan.plan.records.map((record) => record.cells),
  [[0, 0], [1, 1], [0, 2]]);

// Bad record index reaches the shared Rust validate() and is refused, not crashed.
const refused = plan.decodeResponse(evaluate(fixture.bad_index.request));
assert.strictEqual(refused.ok, false);
assert.strictEqual(refused.code, "unresolved-item-index");

// Malformed protocol returns -1; short output reports required capacity.
const malformed = encoder.encode(fixture.malformed);
const malformedPtr = wasmExports.gb_sheet_pivot_alloc(malformed.length);
const scratchPtr = wasmExports.gb_sheet_pivot_alloc(8);
new Uint8Array(wasmExports.memory.buffer).set(malformed, malformedPtr);
assert.strictEqual(wasmExports.gb_sheet_pivot_eval(malformedPtr, malformed.length, scratchPtr, 8), -1);
const valid = encoder.encode(fixture.text_ids.request);
const validPtr = wasmExports.gb_sheet_pivot_alloc(valid.length);
new Uint8Array(wasmExports.memory.buffer).set(valid, validPtr);
assert(wasmExports.gb_sheet_pivot_eval(validPtr, valid.length, scratchPtr, 8) < 0);
wasmExports.gb_sheet_pivot_free(malformedPtr, malformed.length);
wasmExports.gb_sheet_pivot_free(validPtr, valid.length);
wasmExports.gb_sheet_pivot_free(scratchPtr, 8);
assert.strictEqual(wasmExports.gb_sheet_pivot_alloc(0), 0);
assert.strictEqual(wasmExports.gb_sheet_pivot_alloc(2 * 1024 * 1024), 0);
console.log("#4838 pivot WASM runtime parity smoke passed");
