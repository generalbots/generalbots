#!/usr/bin/env node
"use strict";
/*
 * #4834 — Node runtime parity smoke for the shared sheet-validation WASM ABI.
 * Usage: node wasm_runtime_smoke.js <path/to/botsheet_validation_wasm.wasm>
 */
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const wasmPath = process.argv[2];
if (!wasmPath) {
  console.error("usage: node wasm_runtime_smoke.js <wasm-file>");
  process.exit(2);
}
const rules = require(path.resolve(__dirname,
  "../../../../../botui/ui/suite/sheet/js/sheet-validation-rules.js"));
const bytes = fs.readFileSync(wasmPath);
const wasmModule = new WebAssembly.Module(bytes);
const imports = WebAssembly.Module.imports(wasmModule);
assert.strictEqual(imports.length, 0, "validation wasm must declare no imports");
const instance = new WebAssembly.Instance(wasmModule, {});
const wasmExports = instance.exports;
assert.strictEqual(wasmExports.gb_sheet_validation_protocol_version(), 1);

function evaluate(text) {
  const input = new TextEncoder().encode(text);
  const inputPtr = wasmExports.gb_sheet_validation_alloc(input.length);
  const outputPtr = wasmExports.gb_sheet_validation_alloc(1048576);
  assert(inputPtr && outputPtr, "bounded allocations succeed");
  try {
    new Uint8Array(wasmExports.memory.buffer).set(input, inputPtr);
    const written = wasmExports.gb_sheet_validation_eval(inputPtr, input.length, outputPtr, 1048576);
    assert(written > 0, "batch evaluates");
    return new TextDecoder().decode(new Uint8Array(wasmExports.memory.buffer, outputPtr, written));
  } finally {
    wasmExports.gb_sheet_validation_free(inputPtr, input.length);
    wasmExports.gb_sheet_validation_free(outputPtr, 1048576);
  }
}

const list = { validation_type: "list", allowed_values: ["Open", "Closed"],
  list_source: "literal", allow_blank: false };
const blankList = Object.assign({}, list, { allow_blank: true });
const number = { validation_type: "number", operator: "between", value1: "1", value2: "10" };
const batch = [
  { address: "B2", value: "Open", rule: list },
  { address: "B2", value: "Pending", rule: list },
  { address: "B3", value: "", rule: list },
  { address: "B3", value: "", rule: blankList },
  { address: "C2", value: "1", rule: number },
  { address: "C2", value: "10", rule: number },
  { address: "C2", value: "11", rule: number },
  { address: "C2", value: "=5+6", rule: number },
  { address: "D2", value: "x", rule: { validation_type: "custom" } }
];
const expected = rules.evaluateBatch(batch);
const encoded = rules.encodeBatch(batch);
const output = evaluate(encoded);
assert.strictEqual(output, evaluate(encoded), "WASM evaluation is deterministic");
const actual = rules.decodeBatch(output);
assert.deepStrictEqual(actual.map((item) => [item.address, item.status, item.reason]),
  expected.map((item) => [item.address, item.status, item.reason]));
assert.strictEqual(actual[1].reason, "not_in_list");
assert.strictEqual(actual[2].reason, "blank_not_allowed");
assert.strictEqual(actual[4].status, "accepted");
assert.strictEqual(actual[5].status, "accepted");
assert.strictEqual(actual[6].reason, "out_of_range");
assert.strictEqual(actual[7].status, "unresolved");
assert.strictEqual(actual[7].reason, "formula_requires_native");
assert.strictEqual(actual[8].reason, "unsupported_rule_kind");

// Bounds: short output buffer reports required capacity; bad input returns -1.
const input = new TextEncoder().encode(encoded);
const inputPtr = wasmExports.gb_sheet_validation_alloc(input.length);
const smallPtr = wasmExports.gb_sheet_validation_alloc(8);
new Uint8Array(wasmExports.memory.buffer).set(input, inputPtr);
assert(wasmExports.gb_sheet_validation_eval(inputPtr, input.length, smallPtr, 8) < 0);
const garbage = new TextEncoder().encode("not-a-valid-batch");
const garbagePtr = wasmExports.gb_sheet_validation_alloc(garbage.length);
const outPtr = wasmExports.gb_sheet_validation_alloc(64);
new Uint8Array(wasmExports.memory.buffer).set(garbage, garbagePtr);
assert.strictEqual(wasmExports.gb_sheet_validation_eval(garbagePtr, garbage.length, outPtr, 64), -1);
wasmExports.gb_sheet_validation_free(inputPtr, input.length);
wasmExports.gb_sheet_validation_free(smallPtr, 8);
wasmExports.gb_sheet_validation_free(garbagePtr, garbage.length);
wasmExports.gb_sheet_validation_free(outPtr, 64);
assert.strictEqual(wasmExports.gb_sheet_validation_alloc(0), 0);
assert.strictEqual(wasmExports.gb_sheet_validation_alloc(2 * 1024 * 1024), 0);
console.log("#4834 WASM runtime parity smoke passed");
