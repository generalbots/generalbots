"use strict";
/*
 * #4833 — classic Web Worker for the shared Docs block-delta normalizer.
 *
 * Messages:
 *   gb-docs-block-delta-init      -> gb-docs-block-delta-init-ok {mode:"wasm"|"rules"}
 *   gb-docs-block-delta-normalize -> gb-docs-block-delta-response {outcome, saved:false}
 *   gb-docs-block-delta-cancel    -> no response
 * The worker loads the WASM build of the same Rust `normalize_block_delta`
 * function when available and otherwise falls back to the identical JS planner.
 * Normalization is never a save: every response carries saved:false.
 */
(function (scope) {
  "use strict";
  var MAX_INPUT_CHARS = 2 * 1024 * 1024;
  var MAX_OUTPUT_BYTES = 4 * 1024 * 1024;
  if (typeof importScripts === "function") {
    try { importScripts("docs-block-delta-plan.js"); } catch (error) { /* planner unavailable */ }
  }
  var planner = scope.GBDocsBlockDeltaPlan;
  var wasmContext = null;
  var cancelled = Object.create(null);
  var defaultWasmUrl = "";
  try {
    var workerHref = String((scope.location && scope.location.href) || "");
    defaultWasmUrl = workerHref.replace(/-worker\.js(\?.*)?$/, ".wasm");
    if (defaultWasmUrl === workerHref) defaultWasmUrl = "";
  } catch (error) { defaultWasmUrl = ""; }
  var autoInit = null;

  function post(message) {
    if (typeof scope.postMessage === "function") scope.postMessage(message);
  }
  function validRequestId(value) {
    return typeof value === "string" && value.length > 0 && value.length <= 128;
  }
  function errorCode(error) {
    return error && typeof error.code === "string" && /^[a-z0-9-]+$/.test(error.code)
      ? error.code : "worker-unavailable";
  }
  function postError(requestId, code, revision) {
    post({
      type: "gb-docs-block-delta-error",
      requestId: validRequestId(requestId) ? requestId : null,
      revision: typeof revision === "number" ? revision : null,
      code: /^[a-z0-9-]+$/.test(String(code)) ? String(code) : "worker-unavailable",
      saved: false
    });
  }
  function encodeUtf8(text) {
    if (typeof TextEncoder === "function") return new TextEncoder().encode(text);
    var out = [];
    for (var i = 0; i < text.length; i += 1) {
      var code = text.charCodeAt(i);
      if (code < 128) out.push(code);
      else if (code < 2048) out.push(192 | (code >> 6), 128 | (code & 63));
      else out.push(224 | (code >> 12), 128 | ((code >> 6) & 63), 128 | (code & 63));
    }
    return new Uint8Array(out);
  }
  function decodeUtf8(bytes) {
    if (typeof TextDecoder === "function") return new TextDecoder("utf-8").decode(bytes);
    var text = "";
    for (var i = 0; i < bytes.length; i += 1) text += String.fromCharCode(bytes[i]);
    return text;
  }
  function normalizeWithWasm(exports, input) {
    var inputBytes = encodeUtf8(input);
    if (!inputBytes.length || inputBytes.length > MAX_INPUT_CHARS) throw { code: "too-large" };
    var inputPtr = 0;
    var outputPtr = 0;
    try {
      inputPtr = exports.gb_docs_block_delta_alloc(inputBytes.length);
      outputPtr = exports.gb_docs_block_delta_alloc(MAX_OUTPUT_BYTES);
      if (!inputPtr || !outputPtr) throw { code: "worker-unavailable" };
      var memory = exports.memory && exports.memory.buffer;
      if (!memory || inputPtr + inputBytes.length > memory.byteLength ||
          outputPtr + MAX_OUTPUT_BYTES > memory.byteLength) {
        throw { code: "worker-unavailable" };
      }
      new Uint8Array(memory).set(inputBytes, inputPtr);
      var call = typeof exports.gb_docs_block_delta_eval === "function"
        ? exports.gb_docs_block_delta_eval : exports.gb_docs_block_delta_normalize;
      var written = call(inputPtr, inputBytes.length, outputPtr, MAX_OUTPUT_BYTES);
      if (typeof written !== "number" || written === 0) throw { code: "worker-unavailable" };
      if (written < 0) throw { code: "too-large" };
      return decodeUtf8(new Uint8Array(exports.memory.buffer, outputPtr, written).slice());
    } finally {
      if (inputPtr) { try { exports.gb_docs_block_delta_free(inputPtr, inputBytes.length); } catch (e) { /* ignore */ } }
      if (outputPtr) { try { exports.gb_docs_block_delta_free(outputPtr, MAX_OUTPUT_BYTES); } catch (e) { /* ignore */ } }
    }
  }
  function initWasm(message) {
    var url = message.wasmUrl || defaultWasmUrl;
    if (!url && !message.wasmBytes) return Promise.resolve({ mode: "rules" });
    var source = Promise.resolve(message.wasmBytes ? message.wasmBytes : null);
    if (!message.wasmBytes) {
      if (typeof scope.fetch !== "function") return Promise.resolve({ mode: "rules" });
      source = scope.fetch(url).then(function (response) {
        if (!response || !response.ok) throw new Error("fetch");
        return response.arrayBuffer();
      }).then(function (buffer) { return new Uint8Array(buffer); });
    }
    return source.then(function (bytes) {
      if (!bytes || !bytes.length || bytes.length > 8 * 1024 * 1024) throw new Error("bounds");
      return WebAssembly.instantiate(bytes, {});
    }).then(function (result) {
      var instance = result && result.instance ? result.instance : result;
      if (!instance || !instance.exports || !instance.exports.memory ||
          (typeof instance.exports.gb_docs_block_delta_eval !== "function" &&
           typeof instance.exports.gb_docs_block_delta_normalize !== "function") ||
          typeof instance.exports.gb_docs_block_delta_alloc !== "function") {
        throw new Error("exports");
      }
      wasmContext = { exports: instance.exports };
      return { mode: "wasm" };
    }).catch(function () {
      wasmContext = null;
      return planner ? { mode: "rules" } : Promise.reject({ code: "worker-unavailable" });
    });
  }
  function ensureWasm() {
    if (wasmContext) return Promise.resolve();
    if (!autoInit) {
      autoInit = defaultWasmUrl ? initWasm({ wasmUrl: defaultWasmUrl }) : Promise.resolve({ mode: "rules" });
    }
    return autoInit.then(function () { return undefined; });
  }
  function validOutcome(outcome) {
    if (!outcome || typeof outcome !== "object" || typeof outcome.ok !== "boolean") return false;
    if (!outcome.ok) return typeof outcome.code === "string";
    return Array.isArray(outcome.delta) && Array.isArray(outcome.covered) &&
      Array.isArray(outcome.rejected);
  }
  function handleNormalize(message) {
    var requestId = message.requestId;
    var revision = message.revision;
    if (!validRequestId(requestId) || typeof revision !== "number" || revision < 0) {
      postError(requestId, "malformed-encoding", revision);
      return;
    }
    if (cancelled[requestId]) {
      delete cancelled[requestId];
      return;
    }
    var input = message.input;
    if (!input || typeof input !== "object") {
      postError(requestId, "malformed-encoding", revision);
      return;
    }
    try {
      var outcome;
      var mode = "rules";
      if (wasmContext && planner) {
        var text = planner.encodeRequest(input);
        if (text.length > MAX_INPUT_CHARS) throw { code: "too-large" };
        outcome = planner.decodeResponse(normalizeWithWasm(wasmContext.exports, text));
        if (!outcome.ok) {
          var refusedRequest = planner.decodeRequest(text);
          outcome.actor = refusedRequest.actor;
          outcome.base_version = refusedRequest.base_version;
        }
        mode = "wasm";
      } else {
        if (!planner) throw { code: "worker-unavailable" };
        outcome = planner.normalizeBlockDelta(input);
      }
      if (!validOutcome(outcome)) throw { code: "malformed-response" };
      if (cancelled[requestId]) { delete cancelled[requestId]; return; }
      post({
        type: "gb-docs-block-delta-response",
        requestId: requestId,
        revision: revision,
        outcome: outcome,
        mode: mode,
        saved: false
      });
    } catch (error) {
      if (wasmContext && planner) {
        wasmContext = null;
        try {
          var fallbackOutcome = planner.normalizeBlockDelta(input);
          if (cancelled[requestId]) { delete cancelled[requestId]; return; }
          post({
            type: "gb-docs-block-delta-response",
            requestId: requestId,
            revision: revision,
            outcome: fallbackOutcome,
            mode: "rules",
            saved: false
          });
          return;
        } catch (fallbackError) { /* report below */ }
      }
      postError(requestId, errorCode(error), revision);
    }
  }
  scope.onmessage = function (event) {
    var message = event && event.data ? event.data : null;
    if (!message || typeof message !== "object") return;
    if (message.type === "gb-docs-block-delta-init") {
      initWasm(message).then(function (result) {
        post({
          type: "gb-docs-block-delta-init-ok",
          requestId: validRequestId(message.requestId) ? message.requestId : null,
          protocolVersion: 1,
          mode: result.mode,
          saved: false
        });
      }).catch(function (error) {
        postError(message.requestId, errorCode(error), null);
      });
    } else if (message.type === "gb-docs-block-delta-normalize") {
      ensureWasm().then(function () { handleNormalize(message); },
        function () { handleNormalize(message); });
    } else if (message.type === "gb-docs-block-delta-cancel") {
      if (validRequestId(message.requestId)) cancelled[message.requestId] = true;
    } else {
      postError(message.requestId, "malformed-encoding", message.revision);
    }
  };
})(typeof self !== "undefined" ? self : this);
