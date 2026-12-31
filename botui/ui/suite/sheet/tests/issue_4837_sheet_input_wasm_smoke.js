#!/usr/bin/env node
"use strict";
/*
 * #4837 — prove the built sheet-input.wasm is actually instantiated and used
 * by the shipped input worker. Unlike the repo-path fixture test, this fails
 * when the worker silently falls back to the JS mirror.
 *
 * Usage: node botui/ui/suite/sheet/tests/issue_4837_sheet_input_wasm_smoke.js <sheet-input.wasm>
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const wasmPath = path.resolve(process.argv[2] ||
  path.join(ROOT, "botui/ui/suite/sheet/js/sheet-input.wasm"));
const workerPath = path.join(ROOT, "botui/ui/suite/sheet/js/sheet-input-worker.js");

async function main() {
  const wasmBytes = fs.readFileSync(wasmPath);
  assert.ok(wasmBytes.length >= 8 && wasmBytes[0] === 0x00 &&
    wasmBytes[1] === 0x61 && wasmBytes[2] === 0x73 && wasmBytes[3] === 0x6d,
    "sheet-input.wasm has a WebAssembly header");

  let instantiated = 0;
  let wasmCalls = 0;
  const realWasm = WebAssembly;
  const wrapped = Object.create(realWasm);
  wrapped.instantiate = async (bytes) => {
    const module = await realWasm.instantiate(bytes);
    instantiated += 1;
    const exports = {};
    Object.keys(module.instance.exports).forEach((name) => {
      const value = module.instance.exports[name];
      if (typeof value !== "function") {
        exports[name] = value;
        return;
      }
      exports[name] = function (...args) {
        wasmCalls += 1;
        return value.apply(module.instance.exports, args);
      };
    });
    return { instance: { exports } };
  };

  const context = {
    console, Promise, RangeError, Number, String, Array, Object, Error, Boolean,
    Uint16Array, WebAssembly: wrapped,
    fetch: async () => ({
      ok: true,
      arrayBuffer: () => wasmBytes.buffer.slice(
        wasmBytes.byteOffset, wasmBytes.byteOffset + wasmBytes.byteLength
      )
    }),
    posted: []
  };
  context.self = context;
  context.postMessage = (message) => { context.posted.push(message); };
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(workerPath, "utf8"), context,
    { filename: "sheet-input-worker.js" });

  async function edit(text, start, end = start, command = 0) {
    const before = context.posted.length;
    await context.onmessage({ data: { id: 9, text, start, end, command } });
    assert.equal(context.posted.length, before + 1, "one reply per request");
    return context.posted[context.posted.length - 1];
  }

  const first = await edit('=SUM(B2:C5)+"B2"', 6);
  assert.deepEqual(JSON.parse(JSON.stringify(first)), {
    id: 9, changed: true, start: 7, end: 7,
    text: '=SUM($B$2:C5)+"B2"'
  });
  const line = await edit("first second", 5, 6, 1);
  assert.deepEqual(JSON.parse(JSON.stringify(line)), {
    id: 9, changed: true, start: 6, end: 6, text: "first\nsecond"
  });
  assert.equal(instantiated, 1, "worker instantiated the shipped WASM module");
  assert.ok(wasmCalls >= 4, "worker executed WASM exports, not the JS fallback");
  console.log("issue_4837_sheet_input_wasm_smoke: OK (" +
    wasmCalls + " WASM calls)");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
