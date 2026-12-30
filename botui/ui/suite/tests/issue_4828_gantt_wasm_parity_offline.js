#!/usr/bin/env node
"use strict";
/*
 * #4828 — offline native/WASM/JS parity for Gantt preview (gb_gantt_preview_drag, GBGP1),
 * Project worker/client and bounded tests. Uses a fake Worker/WASM harness only.
 * Run: node botui/ui/suite/tests/issue_4828_gantt_wasm_parity_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const PROJECT = path.join(ROOT, "botui/ui/suite/project");
const FIXTURE = path.join(
  ROOT, "botserver/crates/botooxml/scripts/fixtures/gantt-preview-parity.txt"
);
const CODEC = require(path.join(PROJECT, "project-gantt-wasm-codec.js"));
const CLIENT = require(path.join(PROJECT, "project-gantt-wasm-client.js"));
const WORKER_SCRIPT = path.join(PROJECT, "project-gantt-wasm-worker.js");
const WASM_BYTES = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]);
const STANDARD_CALENDAR = {
  working_weekdays: [true, true, true, true, true, false, false],
  holidays: []
};
function readFixture() {
  const lines = fs.readFileSync(FIXTURE, "utf8")
    .split(/\r?\n/)
    .filter((line) => line.length > 0 && !line.startsWith("#"));
  assert.strictEqual(lines.length % 2, 0, "fixture has request/response pairs");
  const cases = [];
  for (let i = 0; i < lines.length; i += 2) {
    cases.push({ request: lines[i], response: lines[i + 1] });
  }
  return cases;
}
function trackedTask(uid, extra) {
  return Object.assign({
    id: "00000000-0000-0000-0000-000000000007",
    uid: uid,
    name: "Tracked",
    start_date: "2026-09-07",
    end_date: "2026-09-08",
    actual_start_date: "2026-09-07",
    actual_end_date: "2026-09-08",
    baseline_start_date: "2026-09-07",
    baseline_end_date: "2026-09-08",
    baseline: { start_day: 0, end_day: 1 }
  }, extra || {});
}
function testCodecFixtureParity() {
  const cases = readFixture();
  assert.strictEqual(cases.length, 8);
  for (const item of cases) {
    if (item.response.includes("status=error")) {
      assert.throws(
        () => CODEC.decodeResponse(item.response + "\n"),
        (error) => error && error.code === "malformed_encoding"
      );
      assert.throws(
        () => CODEC.decodeResponse(cases[0].response + "\n|extra"),
        (error) => error && error.code === "malformed_encoding"
      );
      continue;
    }
    const decoded = CODEC.decodeResponse(item.response + "\n");
    assert.strictEqual(decoded.task_uid, decoded.uid);
    assert.strictEqual(decoded.applied, false);
    assert.strictEqual(decoded.preview_only, true);
    assert.strictEqual(decoded.requires_explicit_commit, true);
    if (decoded.ok) {
      assert.strictEqual(decoded.refused, false);
      assert.strictEqual(decoded.code, null);
      assert.strictEqual(decoded.preview.applied, false);
    } else {
      assert.strictEqual(decoded.refused, true);
      assert.ok(["unsupported_constraint", "invalid_range", "non_working_start"]
        .includes(decoded.code));
      assert.strictEqual(decoded.refusal.kind, decoded.code);
      assert.ok(decoded.reason.length > 0);
    }
  }
  const encode = (task, start, end, calendar) =>
    CODEC.utf8Decode(CODEC.encodePreviewRequest(task, start, end, calendar))
      .replace(/\n$/, "");
  assert.strictEqual(encode(trackedTask(7), 0, 2, STANDARD_CALENDAR), cases[0].request);
  assert.strictEqual(encode(trackedTask(7), 5, 6, STANDARD_CALENDAR), cases[1].request);
  assert.strictEqual(encode(trackedTask(7), 0, 1, {
    working_weekdays: STANDARD_CALENDAR.working_weekdays, holidays: [0]
  }), cases[2].request);
  assert.strictEqual(encode(trackedTask(7), 3, 2, STANDARD_CALENDAR), cases[3].request);
  assert.strictEqual(encode(trackedTask(9, { constraint_type: "external-only" }),
    1, 2, STANDARD_CALENDAR), cases[4].request);
  assert.strictEqual(encode(trackedTask(8, {
    constraint_type: "must_start_on", constraint_date: "1970-01-05"
  }), 1, 2, STANDARD_CALENDAR), cases[5].request);
  assert.strictEqual(encode(trackedTask(7), 100000001, 100000001, STANDARD_CALENDAR),
    cases[6].request);
  const missingDate = trackedTask(9, { constraint_type: "must_start_on" });
  const encodedMissing = CODEC.encodePreviewRequest(missingDate, 1, 2, STANDARD_CALENDAR);
  const decodedMissing = CODEC.decodeResponse(
    "GBGP1|status=refused|code=unsupported_constraint|task_uid=9|start_day=1|end_day=2|" +
    "preview_only=true|requires_explicit_commit=true|applied=false|reason=" +
    CODEC.hexEncode(CODEC.utf8Encode("MustStartOn without constraint_date")) + "\n"
  );
  assert.strictEqual(decodedMissing.code, "unsupported_constraint");
  assert.ok(CODEC.utf8Decode(encodedMissing).includes("constraint=unsupported:"));
  assert.throws(
    () => CODEC.encodePreviewRequest(trackedTask(7), 0, 1, {
      working_weekdays: [true, true, true], holidays: []
    }),
    (error) => error && error.code === "malformed_encoding"
  );
  assert.throws(
    () => CODEC.encodePreviewRequest(trackedTask(7), 0, 1, {
      working_weekdays: STANDARD_CALENDAR.working_weekdays,
      holidays: new Array(CODEC.MAX_HOLIDAYS + 1).fill(0)
    }),
    (error) => error && error.code === "too_large"
  );
  const forged = cases[0].response.replace("applied=false", "applied=true");
  assert.throws(
    () => CODEC.decodeResponse(forged + "\n"),
    (error) => error && error.code === "malformed_encoding"
  );
}
function fixtureMap(cases) {
  const map = Object.create(null);
  cases.forEach((item) => {
    map[item.request + "\n"] = item.response;
  });
  return map;
}
function createFakeWasm(responses, options) {
  const opts = options || {};
  const buffer = new ArrayBuffer(opts.memoryBytes || 64 * 1024);
  const allocations = Object.create(null);
  let nextPtr = 1024;
  const stats = {
    instantiateCalls: 0, allocCalls: 0, freeCalls: 0, previewCalls: 0,
    badFrees: 0, liveAllocations: 0
  };
  const exportsObject = {
    memory: { buffer: buffer },
    gb_bridge_protocol_version: function () {
      return opts.protocolVersion === undefined ? 1 : opts.protocolVersion;
    },
    gb_alloc: function (len) {
      stats.allocCalls += 1;
      if (typeof len !== "number" || Math.floor(len) !== len ||
          len <= 0 || len > 1024 * 1024) return 0;
      const ptr = nextPtr;
      if (ptr + len > buffer.byteLength) return 0;
      allocations[ptr] = len;
      stats.liveAllocations += 1;
      nextPtr += len;
      return ptr;
    },
    gb_free: function (ptr, len) {
      stats.freeCalls += 1;
      if (!allocations[ptr] || allocations[ptr] !== len) {
        stats.badFrees += 1;
        return;
      }
      delete allocations[ptr];
      stats.liveAllocations -= 1;
      if (stats.liveAllocations === 0) nextPtr = 1024;
    },
    gb_gantt_preview_drag: function (inPtr, inLen, outPtr, outCap) {
      stats.previewCalls += 1;
      if (opts.previewTrap) throw new Error("preview trap");
      if (inPtr <= 0 || outPtr <= 0 || inLen <= 0 || inLen > CODEC.MAX_MESSAGE_BYTES ||
          outCap <= 0 || outCap > CODEC.MAX_MESSAGE_BYTES ||
          inPtr + inLen > buffer.byteLength || outPtr + outCap > buffer.byteLength) {
        return -1;
      }
      const request = CODEC.utf8Decode(new Uint8Array(buffer, inPtr, inLen));
      const expected = responses[request];
      if (expected === undefined) return -1;
      const bytes = CODEC.utf8Encode(expected + "\n");
      if (bytes.length > outCap) return -bytes.length;
      new Uint8Array(buffer).set(bytes, outPtr);
      return bytes.length;
    }
  };
  if (opts.missingExport) delete exportsObject[opts.missingExport];
  const WebAssembly = {
    instantiate: function (bytes) {
      stats.instantiateCalls += 1;
      if (opts.instantiateError) return Promise.reject(new Error("instantiate failed"));
      if (!bytes || bytes.length < 8) return Promise.reject(new Error("bad wasm"));
      return Promise.resolve({ instance: { exports: exportsObject } });
    }
  };
  return { WebAssembly: WebAssembly, exports: exportsObject, stats: stats };
}
function cloneWithTransfer(message, transfer) {
  const list = Array.isArray(transfer) ? transfer.slice() : [];
  if (typeof structuredClone !== "function") return message;
  return structuredClone(message, list.length ? { transfer: list } : undefined);
}
function createScriptWorker(options) {
  const opts = options || {};
  const worker = {
    messageListeners: [], clientListeners: [],
    sent: [], outgoing: [], terminated: false, scope: null
  };
  const scope = {
    fetch: opts.fetch,
    WebAssembly: opts.WebAssembly,
    ProjectGanttWasmCodec: CODEC,
    postMessage: function (message, transfer) {
      const record = {
        type: message && message.type,
        requestId: message && message.requestId,
        code: message && message.code,
        protocolVersion: message && message.protocolVersion
      };
      if (message && message.output && typeof message.output.byteLength === "number") {
        record.outputLength = message.output.byteLength;
      }
      if (message && message.input && typeof message.input.byteLength === "number") {
        record.inputLength = message.input.byteLength;
      }
      worker.outgoing.push(record);
      const delivered = cloneWithTransfer(message, transfer);
      Promise.resolve().then(function () {
        if (worker.terminated) return;
        worker.clientListeners.slice().forEach(function (fn) {
          fn({ data: delivered });
        });
      });
    },
    addEventListener: function (type, fn) {
      if (type === "message") worker.messageListeners.push(fn);
    }
  };
  worker.scope = scope;
  worker.addEventListener = function (type, fn) {
    if (type === "message") worker.clientListeners.push(fn);
  };
  worker.removeEventListener = function (type, fn) {
    if (type !== "message") return;
    const index = worker.clientListeners.indexOf(fn);
    if (index >= 0) worker.clientListeners.splice(index, 1);
  };
  worker.postMessage = function (message, transfer) {
    const delivered = cloneWithTransfer(message, transfer);
    worker.sent.push({
      type: message && message.type,
      requestId: message && message.requestId,
      wasmUrl: message && message.wasmUrl,
      wasmBytesLength: message && message.wasmBytes ? message.wasmBytes.byteLength : 0,
      inputLength: message && message.input ? message.input.byteLength : 0
    });
    worker.messageListeners.slice().forEach(function (fn) {
      fn({ data: delivered });
    });
  };
  worker.terminate = function () { worker.terminated = true; };
  vm.runInNewContext(fs.readFileSync(WORKER_SCRIPT, "utf8"), scope, {
    filename: "project-gantt-wasm-worker.js"
  });
  return worker;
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
async function testWorkerAndClientParity() {
  const cases = readFixture();
  const responses = fixtureMap(cases);
  const extraUnsupported = trackedTask(9, {
    constraint_type: "start_no_earlier_than"
  });
  const extraKey = CODEC.utf8Decode(
    CODEC.encodePreviewRequest(extraUnsupported, 1, 2, STANDARD_CALENDAR)
  );
  responses[extraKey] =
    "GBGP1|status=refused|code=unsupported_constraint|task_uid=9|start_day=1|end_day=2|" +
    "preview_only=true|requires_explicit_commit=true|applied=false|reason=" +
    CODEC.hexEncode(CODEC.utf8Encode(
      "task 9 has unsupported constraint: start_no_earlier_than"
    ));
  const fake = createFakeWasm(responses);
  const worker = createScriptWorker({ WebAssembly: fake.WebAssembly });
  const client = CLIENT.createClient(worker, { timeoutMs: 1000 });
  assert.strictEqual(client.isInitialized(), false);
  await rejectsCode(client.previewDrag(trackedTask(7), 0, 2, {
    calendar: STANDARD_CALENDAR
  }), "worker_unavailable");
  const state = await client.init({ wasmBytes: WASM_BYTES });
  assert.deepStrictEqual(state, { protocolVersion: 1 });
  assert.strictEqual(client.isInitialized(), true);
  assert.deepStrictEqual(client.state(), { protocolVersion: 1 });
  assert.strictEqual(WASM_BYTES.byteLength, 8, "caller wasm bytes stay intact");
  assert.strictEqual(worker.sent[0].type, "project-gantt-init");
  const task = trackedTask(7, {
    constraint_type: "as_soon_as_possible",
    percent_complete: 25
  });
  const original = JSON.stringify(task);
  const accepted = await client.previewDrag(task, 0, 2, {
    calendar: STANDARD_CALENDAR
  });
  assert.strictEqual(accepted.ok, true);
  assert.strictEqual(accepted.start_day, 0);
  assert.strictEqual(accepted.end_day, 2);
  assert.strictEqual(accepted.applied, false);
  const weekend = await client.previewDrag(task, 5, 6, {
    calendar: STANDARD_CALENDAR
  });
  assert.strictEqual(weekend.ok, false);
  assert.strictEqual(weekend.refused, true);
  assert.strictEqual(weekend.code, "non_working_start");
  assert.match(weekend.reason, /non-working/i);
  const reversed = await client.previewDrag(task, 3, 2, {
    calendar: STANDARD_CALENDAR
  });
  assert.strictEqual(reversed.code, "invalid_range");
  const holiday = await client.previewDrag(task, 0, 1, {
    calendar: {
      working_weekdays: STANDARD_CALENDAR.working_weekdays, holidays: [0]
    }
  });
  assert.strictEqual(holiday.code, "non_working_start");
  const unsupported = await client.previewDrag(
    trackedTask(9, { constraint_type: "start_no_earlier_than" }),
    1, 2, { calendar: STANDARD_CALENDAR }
  );
  assert.strictEqual(unsupported.ok, false);
  assert.strictEqual(unsupported.code, "unsupported_constraint");
  assert.match(unsupported.reason, /start_no_earlier_than/);
  const withUidOption = trackedTask(undefined, { constraint_type: "as_soon_as_possible" });
  const viaOption = await client.previewDrag(withUidOption, 0, 2, {
    uid: 7, calendar: STANDARD_CALENDAR
  });
  assert.strictEqual(viaOption.ok, true);
  assert.strictEqual(viaOption.task_uid, 7);
  assert.strictEqual(JSON.stringify(task), original,
    "client previews never mutate dates, actuals or baseline");
  for (const item of cases) {
    const requestBytes = CODEC.utf8Encode(item.request + "\n");
    if (item.response.includes("status=error")) {
      await rejectsCode(client.previewRequest(requestBytes), "malformed_encoding");
      continue;
    }
    const decoded = await client.previewRequest(requestBytes);
    assert.strictEqual(decoded.task_uid > 0, true);
    assert.strictEqual(decoded.applied, false);
  }
  assert.ok(fake.stats.previewCalls >= cases.length + 5);
  assert.strictEqual(fake.stats.badFrees, 0);
  assert.strictEqual(fake.stats.liveAllocations, 0);
  assert.strictEqual(worker.scope.WebAssembly, fake.WebAssembly);
}
async function testFailClosedAndBounds() {
  const cases = readFixture();
  const responses = fixtureMap(cases);
  assert.throws(
    () => CLIENT.createClient(null),
    (error) => error && error.code === "worker_unavailable"
  );
  const fake = createFakeWasm(responses);
  const worker = createScriptWorker({ WebAssembly: fake.WebAssembly });
  const client = CLIENT.createClient(worker, { timeoutMs: 1000 });
  await rejectsCode(client.init({}), "malformed_encoding");
  await rejectsCode(client.init({
    wasmUrl: "/suite/js/botooxml.wasm", wasmBytes: WASM_BYTES
  }), "malformed_encoding");
  await rejectsCode(client.init({ wasmBytes: new Uint8Array(0) }), "malformed_encoding");
  await rejectsCode(client.init({ wasmUrl: "bad\nurl" }), "malformed_encoding");
  await rejectsCode(client.init({ wasmBytes: new Uint8Array(7) }), "malformed_encoding");
  assert.strictEqual(worker.sent.length, 0);
  const wrongVersion = createFakeWasm(responses, { protocolVersion: 2 });
  const versionClient = CLIENT.createClient(
    createScriptWorker({ WebAssembly: wrongVersion.WebAssembly }), { timeoutMs: 1000 }
  );
  await rejectsCode(versionClient.init({ wasmBytes: WASM_BYTES }), "unsupported_protocol");
  const missingExport = createFakeWasm(responses, { missingExport: "gb_gantt_preview_drag" });
  const missingClient = CLIENT.createClient(
    createScriptWorker({ WebAssembly: missingExport.WebAssembly }), { timeoutMs: 1000 }
  );
  await rejectsCode(missingClient.init({ wasmBytes: WASM_BYTES }), "worker_unavailable");
  const previewTrap = createFakeWasm(responses, { previewTrap: true });
  const trapClient = CLIENT.createClient(
    createScriptWorker({ WebAssembly: previewTrap.WebAssembly }), { timeoutMs: 1000 }
  );
  await trapClient.init({ wasmBytes: WASM_BYTES });
  await rejectsCode(
    trapClient.previewRequest(CODEC.utf8Encode(cases[0].request + "\n")),
    "worker_unavailable"
  );
  assert.strictEqual(previewTrap.stats.badFrees, 0);
  assert.strictEqual(previewTrap.stats.liveAllocations, 0);
  const viaUrl = createScriptWorker({
    WebAssembly: fake.WebAssembly,
    fetch: function () {
      return Promise.resolve({
        ok: true,
        arrayBuffer: function () { return Promise.resolve(new Uint8Array(WASM_BYTES).buffer); }
      });
    }
  });
  const urlClient = CLIENT.createClient(viaUrl, { timeoutMs: 1000 });
  assert.deepStrictEqual(await urlClient.init({ wasmUrl: "/suite/js/botooxml.wasm" }),
    { protocolVersion: 1 });
  assert.strictEqual(viaUrl.sent[0].wasmUrl, "/suite/js/botooxml.wasm");
  const direct = createScriptWorker({ WebAssembly: fake.WebAssembly });
  direct.messageListeners[0]({ data: { type: "bogus", requestId: "r1" } });
  assert.strictEqual(direct.outgoing[direct.outgoing.length - 1].code, "malformed_encoding");
  direct.messageListeners[0]({ data: {
    type: "project-gantt-preview", requestId: "r2",
    input: new Uint8Array([1]).buffer
  } });
  assert.strictEqual(direct.outgoing[direct.outgoing.length - 1].code, "worker_unavailable");
}
function testStaticWiring() {
  const html = fs.readFileSync(path.join(PROJECT, "project.html"), "utf8");
  assert.ok(html.includes("project-gantt-wasm-codec.js"));
  assert.ok(html.includes("project-gantt-wasm-client.js"));
  assert.ok(html.indexOf("project-gantt-wasm-codec.js") <
    html.indexOf("project-gantt-wasm-client.js"));
  const client = fs.readFileSync(path.join(PROJECT, "project-gantt-wasm-client.js"), "utf8");
  assert.ok(client.includes("previewDrag"));
  assert.ok(!client.includes("PUT") && !client.includes("POST"));
  assert.ok(!client.includes("fetch("));
  const worker = fs.readFileSync(WORKER_SCRIPT, "utf8");
  assert.ok(worker.includes("gb_gantt_preview_drag"));
  assert.ok(!worker.includes("document."));
}
async function main() {
  testCodecFixtureParity();
  await testWorkerAndClientParity();
  await testFailClosedAndBounds();
  testStaticWiring();
  console.log("#4828 Gantt WASM native/worker/client parity offline checks: PASS");
}
main().catch((error) => {
  console.error(error);
  process.exit(1);
});
