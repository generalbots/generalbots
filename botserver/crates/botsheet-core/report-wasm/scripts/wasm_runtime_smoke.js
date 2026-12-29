#!/usr/bin/env node
"use strict";
/*
 * #4841 — real wasm32 runtime parity smoke for the shared report-schedule
 * time rules. Usage:
 *   node botserver/crates/botsheet-core/report-wasm/scripts/wasm_runtime_smoke.js <sheet-report.wasm>
 */
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const wasmPath = process.argv[2] || path.join(
  process.cwd(), "target/wasm32-unknown-unknown/release/botsheet_report_wasm.wasm"
);
const bytes = fs.readFileSync(wasmPath);
const rules = require(path.resolve(__dirname,
  "../../../../../botui/ui/suite/sheet/js/sheet-report-rules.js"));
const wasmModule = new WebAssembly.Module(bytes);
assert.strictEqual(WebAssembly.Module.imports(wasmModule).length, 0, "report wasm declares no imports");
const instance = new WebAssembly.Instance(wasmModule, {});
const wasmExports = instance.exports;
assert.strictEqual(wasmExports.gb_sheet_report_protocol_version(), 1);
assert.strictEqual(typeof wasmExports.gb_sheet_report_alloc, "function");
assert.strictEqual(typeof wasmExports.gb_sheet_report_free, "function");
assert.strictEqual(typeof wasmExports.gb_sheet_report_preview, "function");
assert.strictEqual(typeof wasmExports.preview_report_occurrence, "function");

function call(requestText) {
  const input = new TextEncoder().encode(requestText);
  const inputPtr = wasmExports.gb_sheet_report_alloc(input.length);
  const outputPtr = wasmExports.gb_sheet_report_alloc(8192);
  assert(inputPtr && outputPtr, "bounded allocations succeed");
  try {
    new Uint8Array(wasmExports.memory.buffer).set(input, inputPtr);
    const written = wasmExports.gb_sheet_report_preview(inputPtr, input.length, outputPtr, 8192);
    assert(written > 0, "request evaluates: " + written);
    return new TextDecoder().decode(new Uint8Array(wasmExports.memory.buffer, outputPtr, written));
  } finally {
    wasmExports.gb_sheet_report_free(inputPtr, input.length);
    wasmExports.gb_sheet_report_free(outputPtr, 8192);
  }
}

const policy = {
  frequency: "daily",
  time_of_day: "09:00",
  day_of_week: 1,
  day_of_month: 1,
  timezone: "America/Sao_Paulo",
  skipped_policy: "skip",
  repeated_policy: "first"
};
const now = Date.UTC(2026, 5, 27, 8, 30, 0);
const request = rules.encodeRequest(policy, now);
const output = call(request);
assert.strictEqual(output, call(request), "preview is deterministic");
const rustResult = rules.decodeResponse(output);
const jsResult = rules.previewOccurrence(policy, now);
assert.strictEqual(rustResult.ok, true, "Rust preview accepted");
assert.strictEqual(jsResult.ok, true, "rules preview accepted");
assert.strictEqual(rustResult.next_ms, jsResult.next_ms, "WASM/JS next_ms parity");
assert.strictEqual(rustResult.next_local, jsResult.next_local, "WASM/JS local parity");

// Spring-forward gap: 2026-03-08 02:30 America/New_York.
const gapNow = Date.UTC(2026, 2, 8, 6, 0, 0);
for (const skippedPolicy of ["skip", "next"]) {
  const gapPolicy = Object.assign({}, policy, {
    time_of_day: "02:30",
    timezone: "America/New_York",
    skipped_policy: skippedPolicy
  });
  const fromWasm = rules.decodeResponse(call(rules.encodeRequest(gapPolicy, gapNow)));
  const fromJs = rules.previewOccurrence(gapPolicy, gapNow);
  assert.strictEqual(fromWasm.ok, true);
  assert.strictEqual(fromWasm.next_ms, fromJs.next_ms, "gap parity " + skippedPolicy);
  assert.strictEqual(fromWasm.next_local, fromJs.next_local);
}

// Fall-back repeated time: 2026-11-01 01:30 America/New_York.
const overlapNow = Date.UTC(2026, 10, 1, 4, 0, 0);
for (const repeatedPolicy of ["first", "second"]) {
  const overlapPolicy = Object.assign({}, policy, {
    time_of_day: "01:30",
    timezone: "America/New_York",
    repeated_policy: repeatedPolicy
  });
  const fromWasm = rules.decodeResponse(call(rules.encodeRequest(overlapPolicy, overlapNow)));
  const fromJs = rules.previewOccurrence(overlapPolicy, overlapNow);
  assert.strictEqual(fromWasm.ok, true);
  assert.strictEqual(fromWasm.next_ms, fromJs.next_ms, "overlap parity " + repeatedPolicy);
}

const small = wasmExports.gb_sheet_report_alloc(8);
const input = new TextEncoder().encode(request);
const inputPtr = wasmExports.gb_sheet_report_alloc(input.length);
new Uint8Array(wasmExports.memory.buffer).set(input, inputPtr);
assert(wasmExports.gb_sheet_report_preview(inputPtr, input.length, small, 8) < 0, "short output reports capacity");
wasmExports.gb_sheet_report_free(small, 8);
wasmExports.gb_sheet_report_free(inputPtr, input.length);
console.log("sheet report time wasm runtime smoke: PASS");
