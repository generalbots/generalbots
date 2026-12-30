"use strict";
/* Shared fake-WASM/Worker harness for #4828 Gantt WASM offline parity tests. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../../../..");
const PROJECT = path.join(ROOT, "botui/ui/suite/project");
const FIXTURES = path.join(ROOT, "botserver/crates/botooxml/scripts/fixtures");
const CODEC = require(path.join(PROJECT, "project-gantt-wasm-codec.js"));
const RENDER_CODEC = require(path.join(PROJECT, "project-gantt-wasm-render-codec.js"));
const CLIENT = require(path.join(PROJECT, "project-gantt-wasm-client.js"));
const WORKER_SCRIPT = path.join(PROJECT, "project-gantt-wasm-worker.js");
const WASM_BYTES = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]);
const STANDARD_CALENDAR = {
  working_weekdays: [true, true, true, true, true, false, false],
  holidays: []
};
function readFixture(name) {
  const fileName = name || "gantt-preview-parity.txt";
  const lines = fs.readFileSync(path.join(FIXTURES, fileName), "utf8")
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
function fixtureMap(cases) {
  const map = Object.create(null);
  cases.forEach((item) => {
    map[item.request + "\n"] = item.response;
  });
  return map;
}
function createFakeWasm(responses, options, renderResponses) {
  const opts = options || {};
  const renderMap = renderResponses || opts.renderResponses || {};
  const buffer = new ArrayBuffer(opts.memoryBytes || 64 * 1024);
  const allocations = Object.create(null);
  let nextPtr = 1024;
  const stats = {
    instantiateCalls: 0, allocCalls: 0, freeCalls: 0, previewCalls: 0,
    renderCalls: 0, badFrees: 0, liveAllocations: 0
  };
  function invoke(map, inPtr, inLen, outPtr, outCap) {
    if (inPtr <= 0 || outPtr <= 0 || inLen <= 0 ||
        inLen > CODEC.MAX_MESSAGE_BYTES ||
        outCap <= 0 || outCap > RENDER_CODEC.MAX_RENDER_RESPONSE_BYTES ||
        inPtr + inLen > buffer.byteLength ||
        outPtr + outCap > buffer.byteLength) return -1;
    const request = CODEC.utf8Decode(new Uint8Array(buffer, inPtr, inLen));
    const expected = map[request];
    if (expected === undefined) return -1;
    const bytes = CODEC.utf8Encode(expected + "\n");
    if (bytes.length > outCap) return -bytes.length;
    new Uint8Array(buffer).set(bytes, outPtr);
    return bytes.length;
  }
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
      return invoke(responses || {}, inPtr, inLen, outPtr, outCap);
    },
    gb_gantt_render: function (inPtr, inLen, outPtr, outCap) {
      stats.renderCalls += 1;
      if (opts.renderTrap) throw new Error("render trap");
      return invoke(renderMap, inPtr, inLen, outPtr, outCap);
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
    ProjectGanttWasmRenderCodec: RENDER_CODEC,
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
module.exports = {
  ROOT, PROJECT, FIXTURES, CODEC, RENDER_CODEC, CLIENT, WORKER_SCRIPT,
  WASM_BYTES, STANDARD_CALENDAR, readFixture, trackedTask, fixtureMap,
  createFakeWasm, cloneWithTransfer, createScriptWorker, rejectsCode
};
