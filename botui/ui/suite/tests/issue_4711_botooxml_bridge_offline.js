#!/usr/bin/env node
"use strict";
/*
 * #4711 — offline Node tests for the botooxml browser bridge host shell.
 * Exercises GBR1 wire parity with botooxml/src/bridge*.rs, bounded codecs,
 * opaque ids, revision/sequence, cancellation, idempotent composition commit,
 * undo/focus preservation, stale-response/save-status guards and fail-closed
 * behaviour when the worker/WASM transport is absent or broken.
 * Run: node botui/ui/suite/tests/issue_4711_botooxml_bridge_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const JS = path.join(SUITE, "js");
const B = require(path.join(JS, "office-botooxml-bridge.js"));
const SOURCES = [
  path.join(JS, "office-botooxml-wire.js"),
  path.join(JS, "office-botooxml-bridge-codec.js"),
  path.join(JS, "office-botooxml-bridge.js")
];

const { id, focus, errorCode, normalize, fakeWorker } =
  require("./support/issue_4711_bridge_harness");

const tests = [];
function test(name, fn) { tests.push({ name: name, fn: fn }); }

test("GBR1 request wire matches the Rust parity fixture and round-trips", () => {
  const fixture = {
    opaqueId: id(7),
    documentRevision: 0,
    sequence: 1,
    maxMemoryBytes: B.MAX_BRIDGE_MESSAGE_BYTES,
    operation: {
      type: "edit", startByte: 0, endByte: 5,
      replacement: "Final", compositionId: 42
    }
  };
  const expected = [
    "GBR1", "version=1", "id=07070707070707070707070707070707",
    "revision=0", "sequence=1", "budget=1048576",
    "op=edit", "range=0:5", "text=46696e616c", "composition=42"
  ].join("\n");
  assert.strictEqual(B.encodeEnvelopeText(fixture), expected);
  const bytes = B.encodeEnvelope(fixture);
  assert.strictEqual(Buffer.from(bytes).toString("utf8"), expected);
  assert.deepStrictEqual(B.decodeEnvelope(bytes), {
    protocolVersion: 1, opaqueId: id(7), documentRevision: 0,
    sequence: 1, maxMemoryBytes: 1048576, operation: fixture.operation
  });
  assert.deepStrictEqual(B.decodeEnvelope(expected), B.decodeEnvelope(bytes));

  for (const op of [{ type: "undo" }, { type: "rerender" }]) {
    const env = {
      opaqueId: id(2), documentRevision: 3, sequence: 9,
      maxMemoryBytes: 128, operation: op
    };
    assert.deepStrictEqual(B.decodeEnvelope(B.encodeEnvelope(env)), {
      protocolVersion: 1, opaqueId: id(2), documentRevision: 3,
      sequence: 9, maxMemoryBytes: 128, operation: op
    });
  }
  const unicode = {
    opaqueId: id(3), documentRevision: 1, sequence: 2,
    operation: { type: "edit", startByte: 0, endByte: 2, replacement: "é😀" }
  };
  const text = B.encodeEnvelopeText(unicode);
  assert.ok(text.includes("\ntext=c3a9f09f9880"));
  assert.deepStrictEqual(B.decodeEnvelope(text).operation.replacement, "é😀");
});

test("codec rejects malformed, invalid UTF-8, unsafe numbers and oversized input", () => {
  assert.strictEqual(errorCode(() => B.decodeEnvelope("not-a-command")), "malformed-encoding");
  assert.strictEqual(errorCode(() => B.decodeEnvelope("GBR1\nversion=1")), "malformed-encoding");
  assert.strictEqual(errorCode(() => B.hexDecode("abc")), "malformed-encoding");
  assert.strictEqual(errorCode(() => B.hexDecode("zz")), "malformed-encoding");
  const base = B.encodeEnvelopeText({
    opaqueId: id(1), documentRevision: 0, sequence: 1,
    operation: { type: "undo" }
  });
  assert.strictEqual(errorCode(() => B.decodeEnvelope(base.replace(id(1), "00".repeat(15)))), "invalid-opaque-id");
  assert.strictEqual(errorCode(() => B.decodeEnvelope(base.replace("op=undo", "op=delete"))), "unsupported-operation");
  assert.strictEqual(errorCode(() => B.decodeEnvelope(base + "\nextra=1")), "malformed-encoding");
  assert.strictEqual(errorCode(() => B.decodeEnvelope(base.replace("sequence=1", "sequence=9007199254740992"))), "malformed-encoding");
  assert.strictEqual(errorCode(() => B.decodeEnvelope(new Uint8Array([0xff]))), "malformed-encoding");
  assert.strictEqual(errorCode(() => B.decodeEnvelope(new Uint8Array(B.MAX_BRIDGE_MESSAGE_BYTES + 1))), "too-large");
  assert.strictEqual(errorCode(() => B.utf8Encode("\ud800")), "malformed-encoding");
  assert.strictEqual(errorCode(() => B.encodeEnvelope({
    opaqueId: id(1), documentRevision: 0, sequence: 1,
    operation: { type: "edit", startByte: 0, endByte: 1, replacement: "a".repeat(600 * 1024) }
  })), "too-large");

  assert.strictEqual(B.applyTextEditToText("é", 0, 2, "x"), "x");
  assert.strictEqual(errorCode(() => B.applyTextEditToText("é", 1, 2, "x")), "not-a-char-boundary");
  assert.strictEqual(errorCode(() => B.applyTextEditToText("é", 0, 99, "x")), "invalid-text-range");
  assert.strictEqual(errorCode(() => B.applyTextEditToText("abc", 2, 1, "x")), "invalid-text-range");
});

test("normalized response codec matches normalize_response() and rejects tampering", () => {
  const env = {
    opaqueId: id(7), sequence: 1, documentRevision: 0,
    operation: { type: "edit", startByte: 0, endByte: 3, replacement: "xyz" }
  };
  const line = B.normalizeResponse({
    opaqueId: id(7), sequence: 1, documentRevision: 1,
    outcome: { kind: "applied", changed: true },
    saveStatus: { kind: "not-saved" },
    hostFocus: focus(9, 0, 5, false),
    text: "Final"
  });
  assert.strictEqual(
    line,
    "GBR1|id=07070707070707070707070707070707|seq=1|rev=1|outcome=applied:true|save=not-saved|focus=9:0-5:false|text=46696e616c"
  );
  const decoded = B.decodeResponse(line);
  assert.deepStrictEqual(decoded.outcome, { kind: "applied", changed: true });
  assert.deepStrictEqual(decoded.hostFocus, focus(9, 0, 5, false));
  assert.strictEqual(decoded.text, "Final");
  assert.strictEqual(decoded.protocolVersion, 1);
  assert.strictEqual(errorCode(() => B.decodeResponse("GBR1|broken")), "malformed-encoding");
  assert.strictEqual(errorCode(() => B.decodeResponse(line.replace("text=46696e616c", "text=ff"))), "malformed-encoding");
  assert.strictEqual(errorCode(() => B.decodeResponse(line.replace("focus=9:0-5:false", "focus=9:5-0:false"))), "malformed-encoding");

  assert.deepStrictEqual(B.revalidateResponse("abc", env, {
    protocolVersion: 1, opaqueId: id(7), sequence: 1, documentRevision: 1,
    outcome: { kind: "applied", changed: true },
    saveStatus: { kind: "not-saved" }, hostFocus: decoded.hostFocus, text: "xyz"
  }), { ok: true });
  assert.strictEqual(B.revalidateResponse("abc", env, {
    protocolVersion: 1, opaqueId: id(8), sequence: 1, documentRevision: 1,
    outcome: { kind: "applied", changed: true },
    saveStatus: { kind: "not-saved" }, hostFocus: decoded.hostFocus, text: "xyz"
  }).code, "stale-response");
  assert.strictEqual(B.revalidateResponse("abc", env, {
    protocolVersion: 1, opaqueId: id(7), sequence: 1, documentRevision: 1,
    outcome: { kind: "applied", changed: true },
    saveStatus: { kind: "saved-verified" }, hostFocus: decoded.hostFocus, text: "xyz"
  }).code, "revalidation-failed");
  assert.strictEqual(B.revalidateResponse("abc", env, {
    protocolVersion: 1, opaqueId: id(7), sequence: 1, documentRevision: 1,
    outcome: { kind: "applied", changed: true },
    saveStatus: { kind: "not-saved" }, hostFocus: decoded.hostFocus, text: "tampered"
  }).code, "revalidation-failed");
  assert.deepStrictEqual(B.revalidateResponse("abc", env, {
    protocolVersion: 1, opaqueId: id(7), sequence: 1, documentRevision: 0,
    outcome: { kind: "applied", changed: false },
    saveStatus: { kind: "not-saved" }, hostFocus: decoded.hostFocus, text: "abc"
  }), { ok: true });
  assert.deepStrictEqual(B.revalidateResponse("abc", {
    opaqueId: id(7), sequence: 1, documentRevision: 1, operation: { type: "undo" }
  }, {
    protocolVersion: 1, opaqueId: id(7), sequence: 1, documentRevision: 2,
    outcome: { kind: "applied", changed: true },
    saveStatus: { kind: "not-saved" }, hostFocus: decoded.hostFocus, text: "prior"
  }), { ok: true });
});

test("host edit, rerender and undo preserve focus and update state", async () => {
  const initialFocus = focus(42, 1, 3, true);
  let revision = 0;
  let text = "Draft";
  const worker = fakeWorker(function (envelope, sentFocus) {
    if (envelope.operation.type === "edit") {
      assert.strictEqual(envelope.documentRevision, revision);
      assert.strictEqual(envelope.operation.compositionId, 77);
      text = B.applyTextEditToText(text,
        envelope.operation.startByte, envelope.operation.endByte, envelope.operation.replacement);
      revision = envelope.documentRevision + 1;
      return normalize(envelope, { kind: "applied", changed: true }, sentFocus, text, revision);
    }
    if (envelope.operation.type === "rerender") {
      return normalize(envelope, { kind: "rendered", glyphCount: 3 }, sentFocus, text, revision);
    }
    text = "Draft";
    revision = envelope.documentRevision + 1;
    return normalize(envelope, { kind: "applied", changed: true }, sentFocus, text, revision);
  });
  const host = B.createClient({
    transport: worker.transport, text: "Draft", revision: 0, focus: initialFocus
  });
  assert.strictEqual(host.isWorkerAvailable(), true);
  const edited = await host.edit({
    opaqueId: id(1), startByte: 0, endByte: 5, replacement: "Final", compositionId: 77
  });
  assert.deepStrictEqual(edited.outcome, { kind: "applied", changed: true });
  assert.deepStrictEqual(edited.saveStatus, { kind: "not-saved" });
  assert.deepStrictEqual(edited.hostFocus, initialFocus);
  assert.strictEqual(edited.text, "Final");
  assert.strictEqual(edited.documentRevision, 1);
  assert.deepStrictEqual(host.snapshot(), { text: "Final", revision: 1, focus: initialFocus });
  assert.strictEqual(worker.calls[0].envelope.sequence, 1);

  const nextFocus = focus(7, 0, 5, false);
  const rendered = await host.rerender({ opaqueId: id(1), focus: nextFocus });
  assert.deepStrictEqual(rendered.outcome, { kind: "rendered", glyphCount: 3 });
  assert.strictEqual(rendered.saveStatus.kind, "not-saved");
  assert.deepStrictEqual(rendered.hostFocus, nextFocus);
  assert.deepStrictEqual(worker.calls[1].focus, nextFocus);
  assert.strictEqual(worker.calls[1].envelope.sequence, 2);
  assert.deepStrictEqual(host.snapshot(), { text: "Final", revision: 1, focus: nextFocus });

  const undone = await host.undo({ opaqueId: id(3) });
  assert.deepStrictEqual(undone.outcome, { kind: "applied", changed: true });
  assert.strictEqual(undone.text, "Draft");
  assert.strictEqual(undone.documentRevision, 2);
  assert.deepStrictEqual(undone.hostFocus, nextFocus);
  assert.deepStrictEqual(host.snapshot(), { text: "Draft", revision: 2, focus: nextFocus });
  assert.strictEqual(worker.calls[2].envelope.sequence, 1);
});

test("host cancels pre-send and in-flight commands without mutating state", async () => {
  const worker = fakeWorker(function () {
    throw new Error("must not be called for a pre-cancelled opaque id");
  });
  const host = B.createClient({
    transport: worker.transport, text: "abc", revision: 4, focus: focus(1, 0, 2, false)
  });
  host.cancel(id(5));
  const cancelled = await host.edit({
    opaqueId: id(5), startByte: 0, endByte: 3, replacement: "xyz"
  });
  assert.deepStrictEqual(cancelled.outcome, { kind: "cancelled" });
  assert.deepStrictEqual(cancelled.saveStatus, { kind: "not-saved" });
  assert.strictEqual(worker.calls.length, 0);
  assert.deepStrictEqual(host.snapshot(), { text: "abc", revision: 4, focus: focus(1, 0, 2, false) });

  let release = null;
  let started = false;
  const pendingHost = B.createClient({
    text: "abc", revision: 4, focus: focus(3, 1, 1, true),
    transport: {
      process: function (bytes, sentFocus) {
        started = true;
        return new Promise(function (resolve) {
          release = function () {
            const env = B.decodeEnvelope(bytes);
            resolve(normalize(env, { kind: "applied", changed: true }, sentFocus, "xyz", 5));
          };
        });
      }
    }
  });
  const pending = pendingHost.edit({
    opaqueId: id(6), startByte: 0, endByte: 3, replacement: "xyz"
  });
  for (let i = 0; i < 8 && !started; i += 1) await Promise.resolve();
  assert.ok(started, "worker call started");
  pendingHost.cancel(id(6));
  release();
  const late = await pending;
  assert.deepStrictEqual(late.outcome, { kind: "cancelled" });
  assert.strictEqual(late.saveStatus.kind, "not-saved");
  assert.deepStrictEqual(pendingHost.snapshot(), { text: "abc", revision: 4, focus: focus(3, 1, 1, true) });
});

test("host makes composition commits and duplicate envelopes idempotent", async () => {
  const worker = fakeWorker(function (envelope, sentFocus) {
    return normalize(envelope, { kind: "applied", changed: true }, sentFocus, "Final", 1);
  });
  const host = B.createClient({
    transport: worker.transport, text: "Draft", revision: 0, focus: focus(2, 0, 1, false)
  });
  const first = await host.edit({
    opaqueId: id(7), startByte: 0, endByte: 5, replacement: "Final", compositionId: 9
  });
  assert.deepStrictEqual(first.outcome, { kind: "applied", changed: true });
  assert.strictEqual(worker.calls.length, 1);

  const replay = await host.edit({
    opaqueId: id(7), sequence: 1, startByte: 0, endByte: 5,
    replacement: "Final", compositionId: 9
  });
  assert.deepStrictEqual(replay.outcome, { kind: "duplicate", alreadyApplied: true });
  assert.strictEqual(replay.saveStatus.kind, "not-saved");
  assert.strictEqual(worker.calls.length, 1);
  assert.deepStrictEqual(host.snapshot(), { text: "Final", revision: 1, focus: focus(2, 0, 1, false) });

  const duplicateComposition = await host.edit({
    opaqueId: id(8), startByte: 0, endByte: 5, replacement: "Other", compositionId: 9
  });
  assert.deepStrictEqual(duplicateComposition.outcome,
    { kind: "duplicate-composition", compositionId: 9 });
  assert.strictEqual(duplicateComposition.documentRevision, 1);
  assert.strictEqual(duplicateComposition.text, "Final");
  assert.strictEqual(duplicateComposition.saveStatus.kind, "not-saved");
  assert.strictEqual(worker.calls.length, 1);
  assert.deepStrictEqual(host.snapshot(), { text: "Final", revision: 1, focus: focus(2, 0, 1, false) });
});

test("host guards stale sequence, protocol, budget and worker responses", async () => {
  const local = fakeWorker(function (envelope, sentFocus) {
    return normalize(envelope, { kind: "applied", changed: false }, sentFocus, "abc", 1);
  });
  const host = B.createClient({
    transport: local.transport, text: "abc", revision: 1, focus: focus(4, 0, 3, false)
  });
  const unchanged = await host.edit({
    opaqueId: id(1), sequence: 1, startByte: 0, endByte: 3, replacement: "xyz"
  });
  assert.deepStrictEqual(unchanged.outcome, { kind: "applied", changed: false });
  assert.strictEqual(local.calls.length, 1);
  const staleLower = await host.edit({
    opaqueId: id(1), sequence: 0, startByte: 0, endByte: 3, replacement: "xyz"
  });
  assert.deepStrictEqual(staleLower.outcome, { kind: "rejected", code: "stale-sequence" });
  assert.strictEqual(local.calls.length, 1);
  const badProtocol = await host.undo({ opaqueId: id(2), protocolVersion: 2 });
  assert.deepStrictEqual(badProtocol.outcome, { kind: "rejected", code: "unsupported-protocol" });
  const zeroBudget = await host.undo({ opaqueId: id(3), maxMemoryBytes: 0 });
  assert.deepStrictEqual(zeroBudget.outcome, { kind: "rejected", code: "invalid-memory-budget" });
  assert.strictEqual(local.calls.length, 1);
  assert.deepStrictEqual(host.snapshot(), { text: "abc", revision: 1, focus: focus(4, 0, 3, false) });

  const staleResponse = fakeWorker(function (envelope, sentFocus) {
    return normalize({ opaqueId: id(99), sequence: envelope.sequence },
      { kind: "applied", changed: true }, sentFocus, "xyz", 2);
  });
  const forgedSave = fakeWorker(function (envelope, sentFocus) {
    return B.normalizeResponse({
      opaqueId: envelope.opaqueId, sequence: envelope.sequence, documentRevision: 2,
      outcome: { kind: "applied", changed: true },
      saveStatus: { kind: "saved-verified" }, hostFocus: sentFocus, text: "xyz"
    });
  });
  const wrongText = fakeWorker(function (envelope, sentFocus) {
    return normalize(envelope, { kind: "applied", changed: true }, sentFocus, "tampered", 2);
  });
  const wrongFocus = fakeWorker(function (envelope) {
    return normalize(envelope, { kind: "applied", changed: true },
      focus(999, 0, 3, false), "xyz", 2);
  });
  const malformed = fakeWorker(function () { return "not-a-gbr1-response"; });
  for (const [index, worker, code] of [
    [4, staleResponse, "stale-response"],
    [5, forgedSave, "revalidation-failed"],
    [6, wrongText, "revalidation-failed"],
    [7, wrongFocus, "revalidation-failed"],
    [8, malformed, "revalidation-failed"]
  ]) {
    const client = B.createClient({
      transport: worker.transport, text: "abc", revision: 1, focus: focus(4, 0, 3, false)
    });
    const result = await client.edit({
      opaqueId: id(index), startByte: 0, endByte: 3, replacement: "xyz"
    });
    assert.deepStrictEqual(result.outcome, { kind: "rejected", code: code });
    assert.strictEqual(result.saveStatus.kind, "not-saved");
    assert.deepStrictEqual(client.snapshot(),
      { text: "abc", revision: 1, focus: focus(4, 0, 3, false) });
  }
});

test("host fails closed when the wasm/worker transport is unavailable or broken", async () => {
  const base = { text: "Draft", revision: 0, focus: focus(1, 0, 1, false) };
  const cases = [
    { host: B.createClient(base), available: false },
    { host: B.createClient(Object.assign({ transport: {} }, base)), available: false },
    {
      host: B.createClient(Object.assign({
        transport: { process: function () { throw new Error("worker missing"); } }
      }, base)),
      available: true
    },
    {
      host: B.createClient(Object.assign({
        transport: { process: function () { return Promise.reject(new Error("worker offline")); } }
      }, base)),
      available: true
    }
  ];
  for (const entry of cases) {
    assert.strictEqual(entry.host.isWorkerAvailable(), entry.available);
    const result = await entry.host.edit({
      opaqueId: id(11), startByte: 0, endByte: 5, replacement: "Final"
    });
    assert.deepStrictEqual(result.outcome, { kind: "rejected", code: "worker-unavailable" });
    assert.strictEqual(result.saveStatus.kind, "not-saved");
    assert.deepStrictEqual(entry.host.snapshot(),
      { text: "Draft", revision: 0, focus: focus(1, 0, 1, false) });
  }
  const recovered = B.createClient({
    text: "Draft", revision: 0,
    transport: {
      process: function (bytes, sentFocus) {
        const env = B.decodeEnvelope(bytes);
        return normalize(env, { kind: "applied", changed: true }, sentFocus, "Final", 1);
      }
    }
  });
  const ok = await recovered.edit({
    opaqueId: id(12), startByte: 0, endByte: 5, replacement: "Final"
  });
  assert.deepStrictEqual(ok.outcome, { kind: "applied", changed: true });
  assert.strictEqual(recovered.isWorkerAvailable(), true);
  assert.throws(() => B.createClient({ text: "a".repeat(B.MAX_DOCUMENT_BYTES + 1) }),
    (error) => error && error.code === "too-large");
  for (const sourceFile of SOURCES) {
    const source = fs.readFileSync(sourceFile, "utf8");
    assert.ok(!/\bnew WebAssembly\b|instantiateStreaming|fetch\(|\.wasm["'?]/i.test(source),
      path.basename(sourceFile) + " does not invent or fetch a WASM binary");
  }
});

test("browser globals load in order and generated opaque ids stay bounded", async () => {
  const vm = require("vm");
  const context = { console: console };
  vm.createContext(context);
  for (const sourceFile of SOURCES) {
    vm.runInContext(fs.readFileSync(sourceFile, "utf8"), context, { filename: sourceFile });
  }
  assert.strictEqual(typeof context.GBBotooxmlBridge.createClient, "function");
  const worker = fakeWorker(function (envelope, sentFocus) {
    return normalize(envelope, { kind: "applied", changed: true }, sentFocus, "restored", 1);
  });
  const host = context.GBBotooxmlBridge.createClient({
    text: "", revision: 0,
    createOpaqueId: function () { return new Uint8Array(16).fill(9); },
    transport: worker.transport
  });
  const result = await host.undo();
  assert.strictEqual(result.outcome.kind, "applied");
  assert.strictEqual(result.outcome.changed, true);
  assert.strictEqual(worker.calls[0].envelope.opaqueId, id(9));
  assert.strictEqual(worker.calls[0].envelope.sequence, 1);
  const state = host.snapshot();
  assert.strictEqual(state.text, "restored");
  assert.strictEqual(state.revision, 1);
  assert.strictEqual(state.focus.nodeId, 0);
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
  if (!process.exitCode) console.log("\nAll " + passed + " bridge tests passed.");
})();
