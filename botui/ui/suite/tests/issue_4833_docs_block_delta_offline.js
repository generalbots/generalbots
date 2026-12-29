#!/usr/bin/env node
"use strict";
/*
 * #4833 — shared Docs block-delta normalizer, WASM/worker fallback, queue
 * acknowledgement and virtualized save regression.
 * Run: node botui/ui/suite/tests/issue_4833_docs_block_delta_offline.js
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const DOCS = path.join(SUITE, "docs");
const planner = require(path.join(DOCS, "docs-block-delta-plan.js"));
const clientApi = require(path.join(DOCS, "docs-block-delta-client.js"));
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function edit(blockId, seq, html, actor, base) {
  return {
    block_id: blockId,
    actor: actor || "alice",
    base_version: base == null ? 1 : base,
    seq: seq,
    html: html
  };
}

const batch = {
  actor: "alice",
  base_version: 1,
  entries: [
    edit("block-5000", 1, "<p>mid-1</p>"),
    edit("block-5000", 2, "<p>mid</p>"),
    edit("block-9999", 1, "<p>last</p>")
  ]
};
const nativeFixture = planner.normalizeBlockDelta(batch);
assert.equal(nativeFixture.ok, true);
assert.deepEqual(nativeFixture.delta.map((item) => [item.block_id, item.seq, item.html]),
  [["block-5000", 2, "<p>mid</p>"], ["block-9999", 1, "<p>last</p>"]]);
assert.deepEqual(Array.from(nativeFixture.delta[0].covered_sequences), [1, 2]);
assert.deepEqual(Array.from(nativeFixture.covered), [1, 2]);
assert.equal(nativeFixture.rejected.length, 0);

const followText = planner.normalizeBlockDeltaText(planner.encodeRequest(batch));
assert.ok(followText.startsWith("gb-docs-block-delta-response-v1\nSTATUS\tok\talice\t1\n"));
assert.ok(followText.includes("DELTA\tblock-5000\t2\talice\t1\t<p>mid</p>\t1,2"));
assert.deepEqual(planner.decodeResponse(followText), nativeFixture,
  "planner response bytes match the native/WASM protocol fixture");

const mixed = planner.normalizeBlockDelta({
  actor: "alice", base_version: 7,
  entries: [
    edit("block-1", 1, "<p>a</p>", "alice", 7),
    edit("block-1", 2, "<p>b</p>", "bob", 7),
    edit("block-1", 3, "<p>c</p>", "alice", 6)
  ]
});
assert.equal(mixed.ok, true);
assert.deepEqual(Array.from(mixed.rejected.map((item) => item.code)),
  ["actor-mismatch", "base-mismatch"]);
assert.deepEqual(Array.from(mixed.covered), [1]);
const oversized = planner.normalizeBlockDelta({
  actor: "alice", base_version: 7,
  entries: [edit("block-2", 1, "x".repeat((2 * 1024 * 1024) + 1), "alice", 7)]
});
assert.equal(oversized.ok, false);
assert.equal(oversized.code, "too-large");

// 2,000 and 10,000 paragraph fixtures: only the two changed blocks transfer.
function fixtureSize(size) {
  const mid = size / 2;
  const last = size - 1;
  const request = {
    actor: "alice", base_version: 1,
    entries: [
      edit("block-" + mid, 1, "mid"),
      edit("block-" + mid, 2, "mid2"),
      edit("block-" + last, 1, "last")
    ]
  };
  const outcome = planner.normalizeBlockDelta(request);
  assert.equal(outcome.ok, true);
  assert.equal(outcome.delta.length, 2);
  assert.equal(outcome.delta[0].seq, 2);
  assert.deepEqual(Array.from(outcome.delta[0].covered_sequences), [1, 2]);
  const bytes = Buffer.byteLength(JSON.stringify(request), "utf8");
  assert.ok(bytes < 600, size + " edit batch is bounded: " + bytes);
  const text = planner.normalizeBlockDeltaText(planner.encodeRequest(request));
  const decoded = planner.decodeResponse(text);
  assert.deepEqual(decoded.delta, outcome.delta);
  assert.deepEqual(Array.from(decoded.covered), [1, 2]);
  return bytes;
}
fixtureSize(2000);
fixtureSize(10000);

// Delayed acknowledgement keeps the second edit on block 5000 pending.
const pending = [[5000, 1], [5000, 2], [9999, 1]];
assert.deepEqual(planner.acknowledgeBlockDelta(pending, 5000, 1),
  [[5000, 2], [9999, 1]]);

// Shipped worker rules fallback, cancellation and never claiming a save.
function workerHarness() {
  const context = {
    console, Promise, Date, Math, JSON, Array, Object, String, Number, isFinite,
    RegExp, Uint8Array, TextEncoder, TextDecoder, WebAssembly,
    GBDocsBlockDeltaPlan: planner,
    postMessage(message) { context.posted.push(message); },
    posted: []
  };
  context.self = context;
  context.globalThis = context;
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/docs/docs-block-delta-worker.js"), context,
    { filename: "docs-block-delta-worker.js" });
  return context;
}

function runWorkerChecks() {
  const worker = workerHarness();
  worker.onmessage({ data: { type: "gb-docs-block-delta-init", requestId: "init-1" } });
  return Promise.resolve().then(() => {
    assert.equal(worker.posted[0].type, "gb-docs-block-delta-init-ok");
    assert.equal(worker.posted[0].mode, "rules");
    assert.equal(worker.posted[0].saved, false);
    worker.onmessage({
      data: { type: "gb-docs-block-delta-normalize", requestId: "n1", revision: 3, input: batch }
    });
    return Promise.resolve();
  }).then(() => {
    const response = worker.posted.find((item) => item.requestId === "n1");
    assert.ok(response);
    assert.equal(response.type, "gb-docs-block-delta-response");
    assert.equal(response.saved, false, "worker normalization never reports a saved write");
    assert.equal(response.outcome.ok, true);
    assert.deepEqual(Array.from(response.outcome.covered), [1, 2]);
    const before = worker.posted.length;
    worker.onmessage({ data: { type: "gb-docs-block-delta-cancel", requestId: "n2" } });
    worker.onmessage({
      data: { type: "gb-docs-block-delta-normalize", requestId: "n2", revision: 4, input: batch }
    });
    return Promise.resolve().then(() => {
      assert.equal(worker.posted.length, before, "cancelled batch produces no response");
    });
  });
}

function runClientChecks() {
  function fakeWorker() {
    return {
      messages: [],
      listeners: {},
      postMessage(message) { this.messages.push(message); },
      addEventListener(type, fn) { this.listeners[type] = fn; }
    };
  }
  const fake = fakeWorker();
  const client = clientApi.createClient({ worker: fake, revision: 7 });
  let calls = 0;
  const record = client.normalize(batch, 7, () => { calls += 1; });
  assert.equal(fake.messages.length, 1);
  assert.equal(fake.messages[0].type, "gb-docs-block-delta-normalize");
  assert.equal(record.saved, false);
  assert.equal(record.done, false);
  const received = client.receive({
    type: "gb-docs-block-delta-response",
    requestId: record.requestId,
    revision: 7,
    outcome: nativeFixture,
    mode: "wasm",
    saved: true
  });
  assert.equal(received, record);
  assert.equal(record.source, "wasm");
  assert.equal(record.saved, false, "worker response cannot report a saved write");
  assert.equal(record.done, true);
  assert.equal(calls, 1);

  const late = client.normalize(batch, 8);
  assert.equal(client.receive({
    type: "gb-docs-block-delta-response", requestId: record.requestId, revision: 7,
    outcome: nativeFixture, mode: "wasm", saved: true
  }), null, "late/unknown response ignored");
  const current = client.receive({
    type: "gb-docs-block-delta-response", requestId: late.requestId, revision: 8,
    outcome: nativeFixture, mode: "rules", saved: false
  });
  assert.equal(current, late);
  assert.equal(current.saved, false);

  // Disable mid-flight: local fallback preserves input, late worker success is ignored.
  const pendingRecord = client.normalize(batch, 9);
  client.disable();
  assert.equal(pendingRecord.done, true);
  assert.equal(pendingRecord.source, "fallback");
  assert.equal(pendingRecord.saved, false);
  assert.equal(pendingRecord.input.entries[0].block_id, "block-5000");
  assert.equal(pendingRecord.outcome.ok, true);
  assert.equal(client.receive({
    type: "gb-docs-block-delta-response", requestId: pendingRecord.requestId, revision: 9,
    outcome: nativeFixture, mode: "wasm", saved: true
  }), null, "late response after disable is ignored");
  assert.equal(pendingRecord.saved, false);

  const errorWorker = fakeWorker();
  const errorClient = clientApi.createClient({ worker: errorWorker, revision: 4 });
  const errored = errorClient.normalize(batch, 4);
  errorClient.receive({
    type: "gb-docs-block-delta-error", requestId: errored.requestId, revision: 4,
    code: "worker-unavailable"
  });
  assert.equal(errored.source, "fallback");
  assert.equal(errored.done, true);
  assert.equal(errored.saved, false);
  assert.equal(errored.input.entries[0].html, "<p>mid-1</p>");
  assert.equal(errored.outcome.ok, true);
  const workerless = clientApi.createClient({ disabled: true }).normalize(batch, 1);
  assert.equal(workerless.source, "fallback");
  assert.equal(workerless.saved, false);

  // Warm-up starts the worker/WASM before the first edit without sending a save.
  const warmFake = fakeWorker();
  const warmClient = clientApi.createClient({ worker: warmFake, revision: 2 });
  assert.equal(warmClient.warm(), true);
  assert.equal(warmFake.messages.length, 1);
  assert.equal(warmFake.messages[0].type, "gb-docs-block-delta-init");
  assert.equal(warmFake.messages[0].saved, false);
  assert.equal(warmClient.warm(), true);
  assert.equal(warmFake.messages.length, 1, "warm-up is sent once");

  const queued = clientApi.createClient({ disabled: true });
  queued.enqueueEdit(edit("block-5000", 1, "m1"));
  queued.enqueueEdit(edit("block-5000", 2, "m2"));
  queued.enqueueEdit(edit("block-9999", 1, "last"));
  const inFlight = queued.beginBatch();
  assert.equal(inFlight.entries.length, 3);
  queued.enqueueEdit(edit("block-9999", 2, "last2"));
  const acked = queued.acknowledge("block-5000", 1);
  assert.equal(acked.unsent.length, 1, "newer work remains unsent");
  assert.equal(acked.inFlight.length, 2, "block 5000 seq 2 and block 9999 stay in flight");
  assert.deepEqual(acked.inFlight.map((item) => [item.block_id, item.seq]),
    [["block-5000", 2], ["block-9999", 1]]);
}

function loadVirtual() {
  const context = { console };
  context.window = context;
  vm.createContext(context);
  [
    "94_virtual_model.js",
    "95_virtual_dom.js",
    "96_virtual_integration.js",
    "94d_virtual_revision.js"
  ].forEach((name) => {
    const file = path.join(DOCS, "modules", name);
    vm.runInContext(read("botui/ui/suite/docs/modules/" + name), context, { filename: file });
  });
  return context.DocsLarge.Virtual;
}

function testDelayedAckPreservesNewerEdit() {
  const virtual = loadVirtual();
  const M = virtual.Model;
  const C = virtual.Editor;
  const html = [];
  for (let i = 0; i < 2000; i += 1) html.push("<p>p" + String(i).padStart(5, "0") + "</p>");
  const model = M.build(html.join(""));
  const article = {
    dataset: { docId: "doc-delay", serverVersion: "2" },
    __docsVirtualCtrl: { model: model, syncMounted: function () { return false; } }
  };
  C.blockSave(article, { id: "doc-delay", expectedVersion: 2 });
  model.blocks[1000].html = "<p>mid</p>";
  M.reindex(model);
  M.bump(model, "edit");
  const first = C.blockSave(article, { id: "doc-delay", expectedVersion: 2 });
  assert.equal(first.changed, true);
  assert.equal(first.ops[0].index, 1000);
  assert.equal(first.pendingEntries.length, 1);
  assert.equal(first.pendingEntries[0].block_id, model.blocks[1000].saveId);
  assert.equal(Buffer.byteLength(JSON.stringify(first.payload), "utf8") < 300, true);
  assert.equal(JSON.stringify(first.payload).includes("p01999"), false);

  // Two newer edits happen while the first response is still delayed: one on
  // the block that was just acknowledged and one on another block. Neither may
  // be cleared or mistaken for saved when the delayed acknowledgement arrives.
  model.blocks[1000].html = "<p>mid-2</p>";
  model.blocks[1999].html = "<p>last</p>";
  M.reindex(model);
  M.bump(model, "edit");
  assert.equal(C.markBlockSaved(article, { new_version: "3" }, 2, first), true);
  const second = C.blockSave(article, { id: "doc-delay", expectedVersion: 3 });
  assert.equal(second.changed, true);
  assert.equal(second.ops.length, 2, "every newer edit remains after the delayed ack");
  assert.equal(second.ops[0].index, 1000);
  assert.deepEqual(Array.from(second.ops[0].blocks), ["<p>mid-2</p>"]);
  assert.equal(second.ops[1].index, 1999);
  assert.deepEqual(Array.from(second.ops[1].blocks), ["<p>last</p>"]);
  assert.equal(second.savedBytes > second.fullBytes / 2, true);
}

function testShippedWiringAndPackaging() {
  const wasmPath = path.join(DOCS, "docs-block-delta.wasm");
  assert.ok(fs.existsSync(wasmPath), "the Docs block-delta WASM artifact is shipped");
  const wasmBytes = fs.readFileSync(wasmPath);
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  function callWasm(exports, input) {
    const inputBytes = encoder.encode(input);
    const inputPtr = exports.gb_docs_block_delta_alloc(inputBytes.length);
    const outputPtr = exports.gb_docs_block_delta_alloc(4 * 1024 * 1024);
    try {
      new Uint8Array(exports.memory.buffer).set(inputBytes, inputPtr);
      const written = exports.gb_docs_block_delta_eval(
        inputPtr, inputBytes.length, outputPtr, 4 * 1024 * 1024
      );
      assert.ok(written > 0, "wasm eval succeeds");
      return decoder.decode(new Uint8Array(exports.memory.buffer, outputPtr, written));
    } finally {
      exports.gb_docs_block_delta_free(inputPtr, inputBytes.length);
      exports.gb_docs_block_delta_free(outputPtr, 4 * 1024 * 1024);
    }
  }
  const html = read("botui/ui/suite/docs/docs.html");
  assert.ok(html.includes('gb-docs-block-delta-wasm-url'));
  assert.ok(html.includes('/suite/docs/docs-block-delta.wasm'));
  assert.ok(html.includes('/suite/docs/docs-block-delta-plan.js'));
  assert.ok(html.includes('/suite/docs/docs-block-delta-client.js'));
  const worker = read("botui/ui/suite/docs/docs-block-delta-worker.js");
  assert.ok(worker.includes("gb_docs_block_delta_eval"));
  assert.ok(worker.includes("saved: false"));
  const client = read("botui/ui/suite/docs/docs-block-delta-client.js");
  assert.ok(client.includes("record.saved = false"));
  const crate = read("botserver/crates/botdocs/block-delta-wasm/src/lib.rs");
  assert.ok(crate.includes("gb_docs_block_delta_eval"));
  assert.ok(crate.includes("gb_docs_block_delta_normalize"));
  const rust = read("botserver/crates/botdocs/src/block_delta.rs");
  assert.ok(rust.includes("pub fn normalize_block_delta"));
  assert.ok(rust.includes("acknowledge_block_delta"));
  const workflow = read(".github/workflows/botooxml-wasm-artifact.yml");
  assert.ok(workflow.includes("block-delta-wasm/Cargo.toml"));
  assert.ok(workflow.includes("docs-block-delta.wasm"));
  const save = read("botui/ui/suite/docs/modules/02_save.js");
  assert.ok(save.includes("hasQueued"));
  assert.ok(save.includes("entry.failed = false"));
  return WebAssembly.instantiate(wasmBytes, {}).then((result) => {
    const exports = result.instance.exports;
    assert.equal(exports.gb_docs_block_delta_protocol_version(), 1);
    const requestText = planner.encodeRequest(batch);
    const wasmOutcome = planner.decodeResponse(callWasm(exports, requestText));
    assert.deepEqual(wasmOutcome, planner.normalizeBlockDelta(batch),
      "shipped WASM normalizes the 10k fixture like the native planner");
    const worker = workerHarness();
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("worker WASM timeout")), 3000);
      let phase = 0;
      let scanned = 0;
      function scan() {
        for (; scanned < worker.posted.length; scanned += 1) {
          const message = worker.posted[scanned];
          if (!message) continue;
          if (message.type === "gb-docs-block-delta-error") {
            clearTimeout(timer);
            reject(new Error("worker error: " + message.code));
            return;
          }
          if (phase === 0 && message.type === "gb-docs-block-delta-init-ok") {
            assert.equal(message.mode, "wasm");
            assert.equal(message.saved, false);
            phase = 1;
            worker.onmessage({
              data: { type: "gb-docs-block-delta-normalize", requestId: "w1", revision: 7, input: batch }
            });
            scan();
            return;
          }
          if (phase === 1 && message.type === "gb-docs-block-delta-response" &&
              message.requestId === "w1") {
            assert.equal(message.mode, "wasm");
            assert.equal(message.saved, false);
            assert.deepEqual(message.outcome, nativeFixture,
              "worker WASM trace matches the native planner");
            phase = 2;
            clearTimeout(timer);
            resolve();
            return;
          }
        }
      }
      const originalPost = worker.postMessage;
      worker.postMessage = function (message) { originalPost(message); scan(); };
      worker.onmessage({ data: { type: "gb-docs-block-delta-init", requestId: "w-init", wasmBytes } });
      scan();
    });
  });
}

Promise.resolve()
  .then(runWorkerChecks)
  .then(runClientChecks)
  .then(() => {
    testDelayedAckPreservesNewerEdit();
    return testShippedWiringAndPackaging();
  })
  .then(() => {
    console.log("issue_4833_docs_block_delta_offline: OK");
  })
  .catch((error) => {
    console.error(error);
    process.exit(1);
  });
