"use strict";
// Offline fake Worker + WebAssembly harness for issue_4711 worker transport tests.
const fs = require("fs");
const path = require("path");
const wire = require("../../js/office-botooxml-wire.js");
const codec = require("../../js/office-botooxml-bridge-codec.js");

const JS_DIR = path.resolve(__dirname, "..", "..", "js");
const WORKER_SCRIPT = path.join(JS_DIR, "office-botooxml-worker.js");

function cloneWithTransfer(message, transfer) {
  const list = Array.isArray(transfer) ? transfer.slice() : [];
  if (typeof structuredClone !== "function") return message;
  return structuredClone(message, list.length ? { transfer: list } : undefined);
}

function createFakeWasm(options) {
  const opts = options || {};
  let buffer = new ArrayBuffer(opts.memoryBytes || 4 * 1024 * 1024);
  const allocations = Object.create(null);
  let nextPtr = 1024;
  const stats = {
    instantiateCalls: 0, allocCalls: 0, freeCalls: 0, processCalls: 0, resetCalls: 0,
    badFrees: 0, liveAllocations: 0
  };
  const engine = { text: "", revision: 0, history: [] };

  function resetIfIdle() {
    if (Object.keys(allocations).length === 0) nextPtr = 1024;
  }

  const exportsObj = {
    memory: { buffer: buffer },
    gb_bridge_protocol_version: function () {
      return opts.protocolVersion === undefined ? 1 : opts.protocolVersion;
    },
    gb_alloc: function (len) {
      stats.allocCalls += 1;
      if (opts.allocError) throw new Error("alloc trap");
      if (typeof len !== "number" || Math.floor(len) !== len ||
          len <= 0 || len > codec.MAX_BRIDGE_MESSAGE_BYTES) return 0;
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
      resetIfIdle();
    },
    gb_reset: function (textPtr, textLen, revisionLow, revisionHigh) {
      stats.resetCalls += 1;
      if (opts.resetError) throw new Error("reset trap");
      if (typeof textLen !== "number" || Math.floor(textLen) !== textLen ||
          textLen < 0 || textLen > codec.MAX_DOCUMENT_BYTES) return -1;
      if (textLen > 0 && (typeof textPtr !== "number" || textPtr <= 0 ||
          textPtr + textLen > buffer.byteLength)) return -1;
      let text;
      try {
        const bytes = textLen > 0
          ? new Uint8Array(buffer).slice(textPtr, textPtr + textLen) : new Uint8Array(0);
        text = wire.utf8Decode(bytes);
      } catch (_) {
        return -1;
      }
      const revision = (revisionLow >>> 0) + (revisionHigh >>> 0) * 4294967296;
      if (!Number.isSafeInteger(revision)) return -1;
      engine.text = text;
      engine.revision = revision;
      engine.history = [];
      return 0;
    },
    gb_process: function (inputPtr, inputLen, outputPtr, outputCap,
      focusNode, selectionStart, selectionEnd, imeComposing) {
      stats.processCalls += 1;
      if (opts.processError) throw new Error("process trap");
      if (inputPtr <= 0 || outputPtr <= 0 || inputLen <= 0 ||
          inputLen > codec.MAX_BRIDGE_MESSAGE_BYTES || outputCap <= 0 ||
          outputCap > codec.MAX_OUTPUT_BYTES || selectionEnd < selectionStart) return -1;
      const heap = new Uint8Array(buffer);
      if (inputPtr + inputLen > heap.length || outputPtr + outputCap > heap.length) return -1;
      let envelope;
      let outcome;
      try {
        envelope = codec.decodeEnvelope(heap.slice(inputPtr, inputPtr + inputLen));
        if (envelope.protocolVersion !== 1) {
          outcome = { kind: "rejected", code: "unsupported-protocol" };
        } else if (envelope.maxMemoryBytes === 0) {
          outcome = { kind: "rejected", code: "invalid-memory-budget" };
        } else if (envelope.documentRevision !== engine.revision) {
          outcome = { kind: "rejected", code: "stale-revision" };
        } else if (envelope.operation.type === "edit") {
          try {
            const candidate = codec.applyTextEditToText(engine.text,
              envelope.operation.startByte, envelope.operation.endByte,
              envelope.operation.replacement);
            if (candidate === engine.text) {
              outcome = { kind: "applied", changed: false };
            } else {
              engine.history.push(engine.text);
              engine.text = candidate;
              engine.revision = Math.max(engine.revision, envelope.documentRevision) + 1;
              outcome = { kind: "applied", changed: true };
            }
          } catch (error) {
            outcome = { kind: "rejected", code: wire.codeOf(error) };
          }
        } else if (envelope.operation.type === "undo") {
          if (engine.history.length === 0) {
            outcome = { kind: "rejected", code: "nothing-to-undo" };
          } else {
            engine.text = engine.history.pop();
            engine.revision = Math.max(engine.revision, envelope.documentRevision) + 1;
            outcome = { kind: "applied", changed: true };
          }
        } else {
          outcome = { kind: "rendered", glyphCount: engine.text.length + 1 };
        }
        const response = codec.normalizeResponse({
          opaqueId: envelope.opaqueId,
          sequence: envelope.sequence,
          documentRevision: engine.revision,
          outcome: outcome,
          saveStatus: { kind: "not-saved" },
          hostFocus: {
            nodeId: focusNode, selectionStart: selectionStart,
            selectionEnd: selectionEnd, imeComposing: imeComposing !== 0
          },
          text: engine.text
        });
        const bytes = wire.utf8Encode(response);
        if (bytes.length > outputCap) return -bytes.length;
        heap.set(bytes, outputPtr);
        return bytes.length;
      } catch (_) {
        return -1;
      }
    }
  };
  if (opts.missingExport) delete exportsObj[opts.missingExport];
  const webAssembly = {
    instantiate: function (bytes) {
      stats.instantiateCalls += 1;
      if (opts.instantiateError) return Promise.reject(new Error("instantiate failed"));
      if (!bytes || bytes.length === 0) return Promise.reject(new Error("empty wasm"));
      return Promise.resolve({ instance: { exports: exportsObj } });
    }
  };
  return { WebAssembly: webAssembly, exports: exportsObj, stats: stats, engine: engine };
}

function createScriptWorker(options) {
  const opts = options || {};
  const worker = {
    listeners: { message: [], error: [], messageerror: [] },
    workerListeners: [],
    sent: [],
    outgoing: [],
    terminated: false,
    scope: null
  };
  const scope = {
    fetch: opts.fetch,
    WebAssembly: opts.WebAssembly,
    postMessage: function (message, transfer) {
      const record = {
        type: message && message.type,
        requestId: message && message.requestId,
        code: message && message.code,
        errorMessage: message && message.message,
        text: message && message.text,
        revision: message && message.revision,
        initialEdit: message && message.initialEdit
      };
      if (message && message.output && typeof message.output.byteLength === "number") {
        record.outputLength = message.output.byteLength;
      }
      worker.outgoing.push(record);
      const delivered = cloneWithTransfer(message, transfer);
      Promise.resolve().then(function () {
        if (worker.terminated) return;
        worker.listeners.message.slice().forEach(function (fn) {
          fn({ data: delivered });
        });
      });
    },
    addEventListener: function (type, fn) {
      if (type === "message") worker.workerListeners.push(fn);
    }
  };
  worker.scope = scope;
  worker.addEventListener = function (type, fn) {
    (worker.listeners[type] = worker.listeners[type] || []).push(fn);
  };
  worker.removeEventListener = function (type, fn) {
    const list = worker.listeners[type] || [];
    const index = list.indexOf(fn);
    if (index >= 0) list.splice(index, 1);
  };
  worker.postMessage = function (message, transfer) {
    const record = {
      type: message && message.type,
      focus: message && message.focus,
      inputLength: message && message.input && message.input.byteLength,
      wasmUrl: message && message.wasmUrl,
      wasmBytesLength: message && message.wasmBytes && message.wasmBytes.byteLength
    };
    worker.sent.push(record);
    const delivered = cloneWithTransfer(message, transfer);
    Promise.resolve().then(function () {
      if (worker.terminated) return;
      worker.workerListeners.slice().forEach(function (fn) { fn({ data: delivered }); });
    });
  };
  worker.terminate = function () { worker.terminated = true; };
  const importScripts = function () {
    scope.GBBotooxmlWire = wire;
    scope.GBBotooxmlBridgeCodec = codec;
  };
  const source = fs.readFileSync(WORKER_SCRIPT, "utf8");
  const factory = new Function(
    "self", "importScripts", "WebAssembly", "fetch", source
  );
  factory(scope, importScripts, opts.WebAssembly, opts.fetch);
  return worker;
}

function createManualWorker() {
  const listeners = { message: [], error: [], messageerror: [] };
  const worker = {
    sent: [], terminated: false, onPostMessage: null,
    addEventListener: function (type, fn) {
      (listeners[type] = listeners[type] || []).push(fn);
    },
    removeEventListener: function (type, fn) {
      const list = listeners[type] || [];
      const index = list.indexOf(fn);
      if (index >= 0) list.splice(index, 1);
    },
    postMessage: function (message, transfer) {
      worker.sent.push({ message: message, transfer: transfer || [] });
      if (worker.onPostMessage) worker.onPostMessage(message, transfer || []);
    },
    terminate: function () { worker.terminated = true; },
    emit: function (type, payload) {
      (listeners[type] || []).slice().forEach(function (fn) {
        fn(type === "message" ? { data: payload } : payload);
      });
    }
  };
  return worker;
}

module.exports = {
  wire: wire,
  codec: codec,
  createFakeWasm: createFakeWasm,
  createScriptWorker: createScriptWorker,
  createManualWorker: createManualWorker
};
