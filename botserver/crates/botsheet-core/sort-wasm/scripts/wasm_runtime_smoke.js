#!/usr/bin/env node
"use strict";
/*
 * #4835 — real wasm32 runtime proof for the bounded sort planner ABI.
 * Usage: node botserver/crates/botsheet-core/sort-wasm/scripts/wasm_runtime_smoke.js <sort.wasm>
 */
const fs = require("fs");
const path = require("path");

const wasmPath = process.argv[2] || path.join(
  process.cwd(), "target/wasm32-unknown-unknown/release/botsheet_sort_wasm.wasm"
);
const bytes = fs.readFileSync(wasmPath);
const encoder = new TextEncoder();
const decoder = new TextDecoder();
const MAX = 1024 * 1024;

function call(exports, input) {
  const inputBytes = encoder.encode(input);
  const inputPtr = exports.gb_sheet_sort_alloc(inputBytes.length);
  const outputPtr = exports.gb_sheet_sort_alloc(MAX);
  if (!inputPtr || !outputPtr) throw new Error("alloc failed");
  try {
    new Uint8Array(exports.memory.buffer).set(inputBytes, inputPtr);
    const written = exports.gb_sheet_sort_eval(inputPtr, inputBytes.length, outputPtr, MAX);
    if (written <= 0) throw new Error("eval failed: " + written);
    return decoder.decode(new Uint8Array(exports.memory.buffer, outputPtr, written));
  } finally {
    exports.gb_sheet_sort_free(inputPtr, inputBytes.length);
    exports.gb_sheet_sort_free(outputPtr, MAX);
  }
}

function request(mode, formulas) {
  return [
    "gb-sheet-sort-v1",
    "META\tsheet-4835\tData\t1\t0\t2\t2\t0\tasc\t" + mode,
    "ROW\t1\t-\tZ",
    "ROW\t2\t-\tA",
  ].concat(formulas.map((formula) => "FORMULA\t" + formula)).join("\n") + "\n";
}

const base = [
  "Data\t1\t2\t=B2*2",
  "Data\t2\t2\t=B3*2",
  "Data\t0\t4\t=B2",
  "Summary\t0\t0\t=Data!B2",
  "Data\t1\t4\t=SUM(B2:B3)",
];

(async () => {
  const { instance } = await WebAssembly.instantiate(bytes, {});
  const exports = instance.exports;
  if (exports.gb_sheet_sort_protocol_version() !== 1) throw new Error("protocol version");
  const address = call(exports, request("address", base));
  if (!address.includes("PERM\t2\t1") || !address.includes("PERM\t1\t2")) {
    throw new Error("permutation mismatch: " + address);
  }
  if (!address.includes("EDIT\tData\t1\t2\t=B3*2") || !address.includes("EDIT\tData\t2\t2\t=B2*2")) {
    throw new Error("moved formulas mismatch: " + address);
  }
  if (address.includes("EDIT\tSummary") || address.includes("EDIT\tData\t0\t4")) {
    throw new Error("address mode rewrote external refs: " + address);
  }
  const follow = call(exports, request("follow", base));
  if (!follow.includes("EDIT\tData\t0\t4\t=B3") ||
      !follow.includes("EDIT\tSummary\t0\t0\t=Data!B3")) {
    throw new Error("follow mode mismatch: " + follow);
  }
  if (follow.includes("EDIT\tData\t1\t4")) {
    throw new Error("whole-permutation range changed: " + follow);
  }
  const refused = call(exports, request("follow", [
    "Summary\t0\t0\t=SUM(Data!B3:B4)",
  ]));
  if (!refused.includes("STATUS\trefused\tpartial-range")) {
    throw new Error("partial range not refused: " + refused);
  }
  console.log("#4835 sort WASM smoke passed");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
