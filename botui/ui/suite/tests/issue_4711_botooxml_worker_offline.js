#!/usr/bin/env node
"use strict";
/*
 * #4711 — offline Node tests for the botooxml Web Worker transport wrapper.
 * Uses a fake Worker/message harness and fake WebAssembly ABI; no real WASM
 * build, browser Worker or network is required or claimed.
 * Run: node botui/ui/suite/tests/issue_4711_botooxml_worker_offline.js
 */

const assert = require("assert");
const path = require("path");
const B = require(path.join(__dirname, "..", "js", "office-botooxml-bridge.js"));
const WT = require(path.join(__dirname, "..", "js", "office-botooxml-worker-transport.js"));
const H = require("./support/issue_4711_worker_harness");
const { id, focus } = require("./support/issue_4711_bridge_harness");

const WASM_BYTES = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]);

function encoded(operation, revision, sequence, opaqueId) {
  return H.codec.encodeEnvelope({
    opaqueId: opaqueId || id(4), documentRevision: revision || 0,
    sequence: sequence || 1, operation: operation
  });
}
async function settle() {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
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
function manualClock() {
  const items = [];
  let next = 1;
  return {
    setTimeout: function (fn, ms) {
      const timer = { id: next, fn: fn, ms: ms, cleared: false };
      next += 1;
      items.push(timer);
      return timer.id;
    },
    clearTimeout: function (idValue) {
      const timer = items.filter(function (item) { return item.id === idValue; })[0];
      if (timer) timer.cleared = true;
    },
    pending: function () {
      return items.filter(function (item) { return !item.cleared; });
    },
    tick: function (idValue) {
      const timer = items.filter(function (item) {
        return item.id === idValue && !item.cleared;
      })[0];
      assert.ok(timer, "timer exists");
      timer.cleared = true;
      timer.fn();
    }
  };
}
function initEchoWorker(clock) {
  const worker = H.createManualWorker();
  worker.onPostMessage = function (message) {
    if (message.type === "gb-bridge-init") {
      worker.emit("message", {
        type: "gb-bridge-init-ok",
        requestId: message.requestId,
        protocolVersion: 1,
        text: message.initialText,
        revision: message.expectedRevision === null ? 0 : message.expectedRevision
      });
    }
  };
  return worker;
}

const tests = [];
function test(name, fn) { tests.push({ name: name, fn: fn }); }

test("worker init aligns text/revision honestly, then host edit/rerender/undo works", async () => {
  const fake = H.createFakeWasm();
  const worker = H.createScriptWorker({ WebAssembly: fake.WebAssembly });
  const transport = WT.createWorkerTransport(worker, { timeoutMs: 1000 });
  const state = await transport.init({ wasmBytes: WASM_BYTES, text: "Draft" });
  assert.deepStrictEqual(state, { protocolVersion: 1, text: "Draft", revision: 1 });
  assert.strictEqual(transport.isInitialized(), true);
  assert.deepStrictEqual(transport.state(), state);
  assert.strictEqual(WASM_BYTES.byteLength, 8, "caller wasm bytes were copied, not detached");
  assert.strictEqual(worker.sent[0].type, "gb-bridge-init");
  assert.strictEqual(worker.sent[0].wasmBytesLength, 8);
  const initOk = worker.outgoing.filter(function (item) {
    return item.type === "gb-bridge-init-ok";
  })[0];
  assert.strictEqual(initOk.revision, 1);
  assert.strictEqual(initOk.initialEdit, true);

  const hostFocus = focus(42, 1, 3, true);
  const host = B.createClient({
    transport: transport, text: state.text, revision: state.revision, focus: hostFocus
  });
  const edited = await host.edit({
    opaqueId: id(1), startByte: 0, endByte: 5, replacement: "Final", compositionId: 7
  });
  assert.deepStrictEqual(edited.outcome, { kind: "applied", changed: true });
  assert.strictEqual(edited.text, "Final");
  assert.strictEqual(edited.documentRevision, 2);
  assert.deepStrictEqual(edited.hostFocus, hostFocus);
  assert.strictEqual(edited.saveStatus.kind, "not-saved");

  const rendered = await host.rerender({ opaqueId: id(1) });
  assert.strictEqual(rendered.outcome.kind, "rendered");
  assert.strictEqual(rendered.outcome.glyphCount, 6);
  assert.strictEqual(rendered.documentRevision, 2);
  assert.deepStrictEqual(rendered.hostFocus, hostFocus);
  assert.strictEqual(worker.sent.filter(function (item) {
    return item.type === "gb-bridge-process";
  })[1].focus.selectionStart, 1);

  const undone = await host.undo({ opaqueId: id(2) });
  assert.deepStrictEqual(undone.outcome, { kind: "applied", changed: true });
  assert.strictEqual(undone.text, "Draft");
  assert.strictEqual(undone.documentRevision, 3);
  assert.deepStrictEqual(undone.hostFocus, hostFocus);
  assert.deepStrictEqual(host.snapshot(), { text: "Draft", revision: 3, focus: hostFocus });
  assert.ok(fake.stats.processCalls >= 4, "bootstrap edit plus host commands ran");
  assert.strictEqual(fake.stats.badFrees, 0);
  assert.strictEqual(fake.stats.liveAllocations, 0);
});

test("init fails closed on mismatched revision, missing wasm or invalid source", async () => {
  const fake = H.createFakeWasm();
  const mismatch = WT.createWorkerTransport(
    H.createScriptWorker({ WebAssembly: fake.WebAssembly }), { timeoutMs: 1000 }
  );
  await rejectsCode(mismatch.init({
    wasmBytes: WASM_BYTES, text: "Draft", revision: 0
  }), "stale-revision");
  assert.strictEqual(mismatch.isInitialized(), false);
  await rejectsCode(mismatch.process(new Uint8Array(1), focus(1, 0, 0, false)),
    "worker-unavailable");

  assert.throws(function () { WT.createWorkerTransport(null); },
    function (error) { return error && error.code === "worker-unavailable"; });
  assert.throws(function () { WT.createWorkerTransport({ postMessage: function () {} }); },
    function (error) { return error && error.code === "worker-unavailable"; });
  const missing = H.createManualWorker();
  const noSource = WT.createWorkerTransport(missing, { timeoutMs: 1000 });
  await rejectsCode(noSource.init({ text: "" }), "worker-unavailable");
  assert.strictEqual(missing.sent.length, 0);
  await rejectsCode(noSource.init({
    wasmUrl: "/suite/js/botooxml.wasm", wasmBytes: WASM_BYTES
  }), "malformed-encoding");
  await rejectsCode(noSource.init({ wasmBytes: new Uint8Array(0) }), "malformed-encoding");
  await rejectsCode(noSource.init({ wasmUrl: "bad\nurl" }), "malformed-encoding");

  const empty = WT.createWorkerTransport(
    H.createScriptWorker({ WebAssembly: fake.WebAssembly }), { timeoutMs: 1000 }
  );
  assert.deepStrictEqual(await empty.init({ wasmBytes: WASM_BYTES }),
    { protocolVersion: 1, text: "", revision: 0 });
});

test("worker script fails closed on missing, uninstantiable or wrong-version wasm", async () => {
  const noWasm = H.createScriptWorker({ WebAssembly: undefined });
  await rejectsCode(
    WT.createWorkerTransport(noWasm, { timeoutMs: 1000 }).init({ wasmBytes: WASM_BYTES }),
    "worker-unavailable"
  );
  const badInstantiate = H.createFakeWasm({ instantiateError: "boom" });
  await rejectsCode(
    WT.createWorkerTransport(
      H.createScriptWorker({ WebAssembly: badInstantiate.WebAssembly }), { timeoutMs: 1000 }
    ).init({ wasmBytes: WASM_BYTES }),
    "worker-unavailable"
  );
  const missingExport = H.createFakeWasm({ missingExport: "gb_process" });
  await rejectsCode(
    WT.createWorkerTransport(
      H.createScriptWorker({ WebAssembly: missingExport.WebAssembly }), { timeoutMs: 1000 }
    ).init({ wasmBytes: WASM_BYTES }),
    "worker-unavailable"
  );
  const missingReset = H.createFakeWasm({ missingExport: "gb_reset" });
  await rejectsCode(
    WT.createWorkerTransport(
      H.createScriptWorker({ WebAssembly: missingReset.WebAssembly }), { timeoutMs: 1000 }
    ).init({ wasmBytes: WASM_BYTES }),
    "worker-unavailable"
  );
  const wrongVersion = H.createFakeWasm({ protocolVersion: 2 });
  await rejectsCode(
    WT.createWorkerTransport(
      H.createScriptWorker({ WebAssembly: wrongVersion.WebAssembly }), { timeoutMs: 1000 }
    ).init({ wasmBytes: WASM_BYTES }),
    "unsupported-protocol"
  );
  const noFetch = H.createScriptWorker({
    WebAssembly: H.createFakeWasm().WebAssembly, fetch: undefined
  });
  await rejectsCode(
    WT.createWorkerTransport(noFetch, { timeoutMs: 1000 }).init({
      wasmUrl: "/suite/js/botooxml.wasm"
    }),
    "worker-unavailable"
  );
  const failedFetch = H.createScriptWorker({
    WebAssembly: H.createFakeWasm().WebAssembly,
    fetch: function () { return Promise.resolve({ ok: false }); }
  });
  await rejectsCode(
    WT.createWorkerTransport(failedFetch, { timeoutMs: 1000 }).init({
      wasmUrl: "/suite/js/botooxml.wasm"
    }),
    "worker-unavailable"
  );
  const okFetch = H.createScriptWorker({
    WebAssembly: H.createFakeWasm().WebAssembly,
    fetch: function () {
      return Promise.resolve({
        ok: true,
        arrayBuffer: function () { return Promise.resolve(new Uint8Array(WASM_BYTES).buffer); }
      });
    }
  });
  const viaUrl = WT.createWorkerTransport(okFetch, { timeoutMs: 1000 });
  assert.deepStrictEqual(await viaUrl.init({ wasmUrl: "/suite/js/botooxml.wasm" }),
    { protocolVersion: 1, text: "", revision: 0 });
  assert.strictEqual(okFetch.sent[0].wasmUrl, "/suite/js/botooxml.wasm");
});

test("worker script validates message shape and refuses process before init", async () => {
  const fake = H.createFakeWasm();
  const worker = H.createScriptWorker({ WebAssembly: fake.WebAssembly });
  worker.postMessage({ type: "bogus" }, []);
  await settle();
  assert.strictEqual(worker.outgoing[worker.outgoing.length - 1].code, "malformed-encoding");
  worker.postMessage({
    type: "gb-bridge-process", requestId: "r1",
    input: new Uint8Array([1]).buffer, focus: focus(1, 0, 0, false)
  }, []);
  await settle();
  let last = worker.outgoing[worker.outgoing.length - 1];
  assert.strictEqual(last.type, "gb-bridge-error");
  assert.strictEqual(last.requestId, "r1");
  assert.strictEqual(last.code, "worker-unavailable");
  worker.postMessage({
    type: "gb-bridge-init", initialText: "", wasmBytes: new Uint8Array(WASM_BYTES).buffer
  }, []);
  await settle();
  last = worker.outgoing[worker.outgoing.length - 1];
  assert.strictEqual(last.code, "malformed-encoding");
  assert.strictEqual(last.requestId, null);
  worker.postMessage({
    type: "gb-bridge-init", requestId: "i2", initialText: "", expectedRevision: null
  }, []);
  await settle();
  last = worker.outgoing[worker.outgoing.length - 1];
  assert.strictEqual(last.code, "worker-unavailable");
  worker.postMessage({ type: "gb-bridge-cancel", opaqueId: "00" }, []);
  await settle();
  last = worker.outgoing[worker.outgoing.length - 1];
  assert.strictEqual(last.code, "invalid-opaque-id");
});

test("transport copies and transfers exact buffers and validates malformed responses", async () => {
  const worker = initEchoWorker();
  const transport = WT.createWorkerTransport(worker, { timeoutMs: 1000 });
  await transport.init({ wasmBytes: new Uint8Array([1]) });
  const requestBytes = encoded({ type: "edit", startByte: 0, endByte: 0, replacement: "x" });
  const originalBuffer = requestBytes.buffer;
  const originalLength = requestBytes.byteLength;
  let captured = null;
  worker.onPostMessage = function (message, transfer) {
    if (message.type !== "gb-bridge-process") return;
    assert.strictEqual(transfer.length, 1);
    assert.strictEqual(transfer[0], message.input);
    assert.strictEqual(message.input.byteLength, originalLength);
    captured = structuredClone(message, { transfer: transfer.slice() });
    assert.strictEqual(message.input.byteLength, 0, "transferred copy detached");
    const envelope = H.codec.decodeEnvelope(new Uint8Array(captured.input));
    const line = H.codec.normalizeResponse({
      opaqueId: envelope.opaqueId, sequence: envelope.sequence, documentRevision: 1,
      outcome: { kind: "applied", changed: true },
      saveStatus: { kind: "not-saved" },
      hostFocus: captured.focus, text: "x"
    });
    const responseBytes = H.wire.utf8Encode(line);
    worker.emit("message", {
      type: "gb-bridge-response", requestId: message.requestId, output: responseBytes.buffer
    });
  };
  const responseBytes = await transport.process(requestBytes, focus(1, 2, 3, false));
  assert.strictEqual(requestBytes.buffer, originalBuffer, "caller buffer was not transferred");
  assert.strictEqual(requestBytes.byteLength, originalLength);
  assert.deepStrictEqual(H.codec.decodeResponse(responseBytes).outcome,
    { kind: "applied", changed: true });
  assert.deepStrictEqual(new Uint8Array(captured.input),
    new Uint8Array(encoded({ type: "edit", startByte: 0, endByte: 0, replacement: "x" })));

  const before = worker.sent.length;
  await rejectsCode(transport.process(new Uint8Array(B.MAX_BRIDGE_MESSAGE_BYTES + 1),
    focus(1, 0, 0, false)), "too-large");
  assert.strictEqual(worker.sent.length, before, "oversized input never posted");

  const malformedWorker = initEchoWorker();
  const malformedTransport = WT.createWorkerTransport(malformedWorker, { timeoutMs: 1000 });
  await malformedTransport.init({ wasmBytes: new Uint8Array([1]) });
  malformedWorker.onPostMessage = function () {};
  const pending = malformedTransport.process(requestBytes, focus(1, 0, 0, false));
  malformedWorker.emit("message", { type: "gb-bridge-response", requestId: "wrong",
    output: new ArrayBuffer(0) });
  await rejectsCode(pending, "malformed-encoding");
  await rejectsCode(malformedTransport.process(requestBytes, focus(1, 0, 0, false)),
    "malformed-encoding");
});

test("transport timeout cancels and faults closed", async () => {
  const initClock = manualClock();
  const silentInit = H.createManualWorker();
  const initPending = WT.createWorkerTransport(silentInit, {
    timeoutMs: 15, setTimeout: initClock.setTimeout, clearTimeout: initClock.clearTimeout
  }).init({ wasmBytes: new Uint8Array([1]) });
  await settle();
  assert.strictEqual(initClock.pending().length, 1);
  initClock.tick(initClock.pending()[0].id);
  await rejectsCode(initPending, "timeout");
  const clock = manualClock();
  const worker = initEchoWorker(clock);
  const transport = WT.createWorkerTransport(worker, {
    timeoutMs: 25, setTimeout: clock.setTimeout, clearTimeout: clock.clearTimeout
  });
  await transport.init({ wasmBytes: new Uint8Array([1]) });
  worker.onPostMessage = function () {};
  const requestBytes = encoded({ type: "undo" }, 0, 1, id(8));
  const pending = transport.process(requestBytes, focus(1, 0, 0, false));
  await settle();
  const timers = clock.pending();
  assert.strictEqual(timers.length, 1);
  assert.strictEqual(timers[0].ms, 25);
  clock.tick(timers[0].id);
  await rejectsCode(pending, "timeout");
  const cancel = worker.sent[worker.sent.length - 1].message;
  assert.strictEqual(cancel.type, "gb-bridge-cancel");
  assert.strictEqual(cancel.opaqueId, id(8));
  await rejectsCode(transport.process(requestBytes, focus(1, 0, 0, false)), "timeout");
});

test("host cancellation forwards through worker transport and ignores late replies", async () => {
  const worker = initEchoWorker();
  const transport = WT.createWorkerTransport(worker, { timeoutMs: 1000 });
  await transport.init({ wasmBytes: new Uint8Array([1]) });
  let processMessage = null;
  worker.onPostMessage = function (message) {
    if (message.type === "gb-bridge-process") processMessage = message;
  };
  const hostFocus = focus(2, 0, 1, false);
  const host = B.createClient({
    transport: transport, text: "abc", revision: 0, focus: hostFocus
  });
  const pending = host.edit({
    opaqueId: id(5), startByte: 0, endByte: 3, replacement: "xyz"
  });
  for (let i = 0; i < 10 && !processMessage; i += 1) await Promise.resolve();
  assert.ok(processMessage, "process message posted");
  host.cancel(id(5));
  const cancel = worker.sent[worker.sent.length - 1].message;
  assert.strictEqual(cancel.type, "gb-bridge-cancel");
  assert.strictEqual(cancel.opaqueId, id(5));
  const result = await pending;
  assert.deepStrictEqual(result.outcome, { kind: "cancelled" });
  assert.strictEqual(result.saveStatus.kind, "not-saved");
  assert.deepStrictEqual(host.snapshot(), { text: "abc", revision: 0, focus: hostFocus });
  const lateLine = H.codec.normalizeResponse({
    opaqueId: id(5), sequence: 1, documentRevision: 1,
    outcome: { kind: "applied", changed: true },
    saveStatus: { kind: "not-saved" },
    hostFocus: hostFocus, text: "xyz"
  });
  const lateBytes = H.wire.utf8Encode(lateLine);
  worker.emit("message", {
    type: "gb-bridge-response", requestId: processMessage.requestId, output: lateBytes.buffer
  });
  await settle();
  assert.deepStrictEqual(host.snapshot(), { text: "abc", revision: 0, focus: hostFocus });
});

test("in-flight cancel reconciles worker state before the next host edit", async () => {
  const fake = H.createFakeWasm();
  const worker = H.createScriptWorker({ WebAssembly: fake.WebAssembly });
  const transport = WT.createWorkerTransport(worker, { timeoutMs: 1000 });
  const state = await transport.init({ wasmBytes: WASM_BYTES, text: "abc" });
  assert.deepStrictEqual(state, { protocolVersion: 1, text: "abc", revision: 1 });
  const hostFocus = focus(2, 0, 1, false);
  const host = B.createClient({
    transport: transport, text: state.text, revision: state.revision, focus: hostFocus
  });
  const pending = host.edit({
    opaqueId: id(5), startByte: 0, endByte: 3, replacement: "xyz"
  });
  for (let i = 0; i < 10 && !worker.sent.some(function (item) {
    return item.type === "gb-bridge-process";
  }); i += 1) await Promise.resolve();
  host.cancel(id(5));
  const cancelled = await pending;
  assert.deepStrictEqual(cancelled.outcome, { kind: "cancelled" });
  await settle();
  assert.strictEqual(fake.engine.text, "xyz", "late worker mutation is the race");
  assert.strictEqual(fake.engine.revision, 2);
  assert.deepStrictEqual(host.snapshot(), { text: "abc", revision: 1, focus: hostFocus });
  const next = await host.edit({
    opaqueId: id(6), startByte: 0, endByte: 3, replacement: "q"
  });
  assert.deepStrictEqual(next.outcome, { kind: "applied", changed: true });
  assert.strictEqual(next.text, "q");
  assert.strictEqual(next.documentRevision, 2);
  assert.ok(fake.stats.resetCalls >= 1, "worker reset reconciled before next edit");
  assert.strictEqual(fake.engine.text, "q");
  await rejectsCode(transport.reconcile("a".repeat(B.MAX_DOCUMENT_BYTES + 1), 1), "too-large");
  await rejectsCode(transport.reconcile("abc", -1), "malformed-encoding");
});

(async function main() {
  let passed = 0;
  for (const item of tests) {
    try {
      await item.fn();
      passed += 1;
      console.log("[PASS] " + item.name);
    } catch (error) {
      console.error("[FAIL] " + item.name + " :: " + (error && error.stack ? error.stack : error));
      process.exitCode = 1;
    }
  }
  if (!process.exitCode) console.log("\nAll " + passed + " worker transport tests passed.");
})();
