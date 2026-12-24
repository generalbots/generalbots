#!/usr/bin/env node
"use strict";
/*
 * #4711 — focused reset/cancellation fail-closed proof for the botooxml worker.
 * Run: node botui/ui/suite/tests/issue_4711_botooxml_reset_offline.js
 */
const assert = require("assert");
const path = require("path");

const B = require(path.join(__dirname, "..", "js", "office-botooxml-bridge.js"));
const WT = require(path.join(__dirname, "..", "js", "office-botooxml-worker-transport.js"));
const H = require("./support/issue_4711_worker_harness");
const { id, focus } = require("./support/issue_4711_bridge_harness");

const WASM_BYTES = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]);

async function settle() {
  for (let i = 0; i < 12; i += 1) await Promise.resolve();
}

async function rejectsCode(promise, code) {
  let caught = null;
  try {
    await promise;
  } catch (error) {
    caught = error;
  }
  assert.ok(caught, "expected rejection with code " + code);
  assert.strictEqual(caught.code, code);
  return caught;
}

(async function main() {
  const failingReset = H.createFakeWasm({ resetError: true });
  const resetWorker = H.createScriptWorker({ WebAssembly: failingReset.WebAssembly });
  const resetTransport = WT.createWorkerTransport(resetWorker, { timeoutMs: 1000 });
  const initialState = await resetTransport.init({ wasmBytes: WASM_BYTES, text: "abc" });
  assert.deepStrictEqual(initialState, { protocolVersion: 1, text: "abc", revision: 1 });
  await rejectsCode(resetTransport.reconcile("q", 2), "worker-unavailable");
  assert.strictEqual(
    resetWorker.outgoing.some(function (item) { return item.type === "gb-bridge-reset-ok"; }),
    false,
    "failed gb_reset must never acknowledge a reset"
  );
  assert.strictEqual(failingReset.engine.text, "abc");
  assert.strictEqual(failingReset.engine.revision, 1);

  const raceFake = H.createFakeWasm({ resetError: true });
  const raceWorker = H.createScriptWorker({ WebAssembly: raceFake.WebAssembly });
  const raceTransport = WT.createWorkerTransport(raceWorker, { timeoutMs: 1000 });
  const state = await raceTransport.init({ wasmBytes: WASM_BYTES, text: "abc" });
  const hostFocus = focus(2, 0, 1, false);
  const host = B.createClient({
    transport: raceTransport,
    text: state.text,
    revision: state.revision,
    focus: hostFocus
  });
  const pending = host.edit({
    opaqueId: id(5), startByte: 0, endByte: 3, replacement: "xyz"
  });
  for (let i = 0; i < 12 && !raceWorker.sent.some(function (item) {
    return item.type === "gb-bridge-process";
  }); i += 1) await Promise.resolve();
  host.cancel(id(5));
  const cancelled = await pending;
  assert.deepStrictEqual(cancelled.outcome, { kind: "cancelled" });
  assert.strictEqual(cancelled.saveStatus.kind, "not-saved");
  await settle();
  assert.strictEqual(raceFake.engine.text, "xyz", "late worker mutation is the race");
  assert.deepStrictEqual(host.snapshot(), { text: "abc", revision: 1, focus: hostFocus });

  const next = await host.edit({
    opaqueId: id(6), startByte: 0, endByte: 3, replacement: "q"
  });
  assert.deepStrictEqual(next.outcome, { kind: "rejected", code: "worker-unavailable" });
  assert.strictEqual(next.saveStatus.kind, "not-saved");
  assert.deepStrictEqual(host.snapshot(), { text: "abc", revision: 1, focus: hostFocus });
  assert.ok(raceFake.stats.resetCalls >= 1, "reset reconciliation was attempted");
  assert.strictEqual(raceFake.engine.text, "xyz", "failed reset leaves worker state unreconciled, not silently accepted");

  const shapeFake = H.createFakeWasm();
  const shapeWorker = H.createScriptWorker({ WebAssembly: shapeFake.WebAssembly });
  const shapeTransport = WT.createWorkerTransport(shapeWorker, { timeoutMs: 1000 });
  await shapeTransport.init({ wasmBytes: WASM_BYTES });
  shapeWorker.postMessage({
    type: "gb-bridge-reset", requestId: "reset-bad", text: 123, revision: 1
  }, []);
  await settle();
  const last = shapeWorker.outgoing[shapeWorker.outgoing.length - 1];
  assert.strictEqual(last.type, "gb-bridge-error");
  assert.strictEqual(last.requestId, "reset-bad");
  assert.strictEqual(last.code, "malformed-encoding");
  assert.strictEqual(shapeFake.stats.resetCalls, 0);

  console.log("#4711 reset cancellation/failure offline checks: PASS");
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
