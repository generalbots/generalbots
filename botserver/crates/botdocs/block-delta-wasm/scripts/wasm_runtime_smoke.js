#!/usr/bin/env node
"use strict";
/*
 * #4833 — real wasm32 runtime proof for the bounded block-delta ABI.
 * Usage: node botserver/crates/botdocs/block-delta-wasm/scripts/wasm_runtime_smoke.js <docs-block-delta.wasm>
 */
const fs = require("fs");
const path = require("path");

const wasmPath = process.argv[2] || path.join(
  process.cwd(),
  "target/office-wasm/botdocs-block-delta-wasm/wasm32-unknown-unknown/release/botdocs_block_delta_wasm.wasm"
);
const bytes = fs.readFileSync(wasmPath);
const encoder = new TextEncoder();
const decoder = new TextDecoder();
const MAX = 4 * 1024 * 1024;

function call(exports, input) {
  const inputBytes = encoder.encode(input);
  const inputPtr = exports.gb_docs_block_delta_alloc(inputBytes.length);
  const outputPtr = exports.gb_docs_block_delta_alloc(MAX);
  if (!inputPtr || !outputPtr) throw new Error("alloc failed");
  try {
    new Uint8Array(exports.memory.buffer).set(inputBytes, inputPtr);
    const written = exports.gb_docs_block_delta_eval(inputPtr, inputBytes.length, outputPtr, MAX);
    if (written <= 0) throw new Error("eval failed: " + written);
    return decoder.decode(new Uint8Array(exports.memory.buffer, outputPtr, written));
  } finally {
    exports.gb_docs_block_delta_free(inputPtr, inputBytes.length);
    exports.gb_docs_block_delta_free(outputPtr, MAX);
  }
}

function request(size) {
  const mid = size / 2;
  const last = size - 1;
  return [
    "gb-docs-block-delta-v1",
    "META\talice\t1\t3",
    "ENTRY\tblock-" + mid + "\talice\t1\t1\t<p>m1</p>",
    "ENTRY\tblock-" + mid + "\talice\t1\t2\t<p>mid</p>",
    "ENTRY\tblock-" + last + "\talice\t1\t1\t<p>last</p>",
  ].join("\n") + "\n";
}

(async () => {
  const { instance } = await WebAssembly.instantiate(bytes, {});
  const exports = instance.exports;
  if (exports.gb_docs_block_delta_protocol_version() !== 1) throw new Error("protocol version");
  for (const size of [2000, 10000]) {
    const output = call(exports, request(size));
    const mid = size / 2;
    const last = size - 1;
    if (!output.startsWith("gb-docs-block-delta-response-v1\nSTATUS\tok\talice\t1\n")) {
      throw new Error("response header mismatch: " + output);
    }
    if (!output.includes("DELTA\tblock-" + mid + "\t2\talice\t1\t<p>mid</p>\t1,2")) {
      throw new Error("coalesced delta missing: " + output);
    }
    if (!output.includes("DELTA\tblock-" + last + "\t1\talice\t1\t<p>last</p>\t1")) {
      throw new Error("second block delta missing: " + output);
    }
    if (!output.includes("COVERED\t1\nCOVERED\t2\n")) {
      throw new Error("covered sequences missing: " + output);
    }
  }
  const bad = [
    "gb-docs-block-delta-v1",
    "META\talice\t1\t1",
    "ENTRY\t\talice\t1\t1\t<p>x</p>",
  ].join("\n") + "\n";
  const refused = call(exports, bad);
  if (!refused.includes("STATUS\tok\talice\t1") ||
      !refused.includes("REJECTED\t\t1\tinvalid-block-id")) {
    throw new Error("invalid entry not rejected: " + refused);
  }
  console.log("#4833 Docs block-delta WASM smoke passed");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
