"use strict";
/*
 * #4836 — classic Web Worker for the shared Rust paste decoder/planner.
 *
 * Messages:
 *   gb-sheet-paste-init   -> gb-sheet-paste-init-ok {mode:"wasm"|"plan"}
 *   gb-sheet-paste-eval   -> gb-sheet-paste-response {protocolText, saved:false}
 *   gb-sheet-paste-cancel
 * The worker loads the WASM build of the same Rust `plan_rectangular_paste`
 * and tabular-text decoder when available and otherwise falls back to the
 * identical JS mirror. Replies are previews only and always carry saved:false.
 */
(function (scope) {
  "use strict";
  var MAX_INPUT_BYTES = 512 * 1024;
  var MAX_OUTPUT_BYTES = 1024 * 1024;
  if (typeof importScripts === "function") {
    try {
      importScripts("/suite/js/tabular-text.js",
        "/suite/sheet/js/sheet-paste-plan.js",
        "/suite/sheet/js/sheet-paste-codec.js");
    } catch (error) { /* mirror unavailable; reported per request */ }
  }
  var planApi = scope.GBSheetPastePlan || null;
  var codec = scope.GBSheetPasteCodec || null;
  var wasmContext = null;
  var cancelled = Object.create(null);

  function post(message) {
    if (typeof scope.postMessage === "function") scope.postMessage(message);
  }
  function validRequestId(value) {
    return typeof value === "string" && value.length > 0 && value.length <= 128;
  }
  function postError(requestId, code, revision) {
    post({
      type: "gb-sheet-paste-error",
      requestId: validRequestId(requestId) ? requestId : null,
      revision: typeof revision === "number" ? revision : null,
      code: /^[a-z0-9-]+$/.test(String(code)) ? String(code) : "worker-unavailable",
      saved: false
    });
  }
  function encodeUtf8(text) {
    if (typeof TextEncoder === "function") return new TextEncoder().encode(text);
    var out = [];
    for (var i = 0; i < text.length; i += 1) out.push(text.charCodeAt(i) & 63);
    return new Uint8Array(out);
  }
  function decodeUtf8(bytes) {
    if (typeof TextDecoder === "function") return new TextDecoder("utf-8").decode(bytes);
    var text = "";
    for (var i = 0; i < bytes.length; i += 1) text += String.fromCharCode(bytes[i]);
    return text;
  }
  function evaluateWithWasm(exports, requestText) {
    var inputBytes = encodeUtf8(requestText);
    if (!inputBytes.length || inputBytes.length > MAX_INPUT_BYTES) throw { code: "too-large" };
    var inputPtr = 0;
    var outputPtr = 0;
    try {
      inputPtr = exports.gb_sheet_paste_alloc(inputBytes.length);
      outputPtr = exports.gb_sheet_paste_alloc(MAX_OUTPUT_BYTES);
      if (!inputPtr || !outputPtr) throw { code: "worker-unavailable" };
      var memory = exports.memory && exports.memory.buffer;
      if (!memory || inputPtr + inputBytes.length > memory.byteLength ||
          outputPtr + MAX_OUTPUT_BYTES > memory.byteLength) {
        throw { code: "worker-unavailable" };
      }
      new Uint8Array(memory).set(inputBytes, inputPtr);
      var written = exports.gb_sheet_paste_eval(
        inputPtr, inputBytes.length, outputPtr, MAX_OUTPUT_BYTES
      );
      if (typeof written !== "number" || written === 0) throw { code: "worker-unavailable" };
      if (written < 0) throw { code: "too-large" };
      return decodeUtf8(new Uint8Array(exports.memory.buffer, outputPtr, written).slice());
    } finally {
      if (inputPtr) { try { exports.gb_sheet_paste_free(inputPtr, inputBytes.length); } catch (e) { /* ignore */ } }
      if (outputPtr) { try { exports.gb_sheet_paste_free(outputPtr, MAX_OUTPUT_BYTES); } catch (e) { /* ignore */ } }
    }
  }
  function initWasm(message) {
    if (!message.wasmUrl && !message.wasmBytes) return Promise.resolve({ mode: "plan" });
    var source = Promise.resolve(message.wasmBytes ? message.wasmBytes : null);
    if (!message.wasmBytes) {
      if (typeof scope.fetch !== "function") return Promise.resolve({ mode: "plan" });
      source = scope.fetch(message.wasmUrl).then(function (response) {
        if (!response || !response.ok) throw new Error("fetch");
        return response.arrayBuffer();
      }).then(function (buffer) { return new Uint8Array(buffer); });
    }
    return source.then(function (bytes) {
      if (!bytes || !bytes.length || bytes.length > 8 * 1024 * 1024) throw new Error("bounds");
      return WebAssembly.instantiate(bytes, {});
    }).then(function (result) {
      var instance = result && result.instance ? result.instance : result;
      var exports = instance && instance.exports;
      if (!exports || !exports.memory ||
          typeof exports.gb_sheet_paste_eval !== "function" ||
          typeof exports.gb_sheet_paste_alloc !== "function" ||
          typeof exports.gb_sheet_paste_free !== "function") {
        throw new Error("exports");
      }
      wasmContext = { exports: exports };
      return { mode: "wasm" };
    }).catch(function () {
      wasmContext = null;
      return planApi && codec ? { mode: "plan" } : Promise.reject({ code: "worker-unavailable" });
    });
  }
  function handleEvaluate(message) {
    var requestId = message.requestId;
    var revision = message.revision;
    if (!validRequestId(requestId) || typeof revision !== "number" || revision < 0 ||
        typeof message.requestText !== "string" || message.requestText.length > MAX_INPUT_BYTES) {
      postError(requestId, "malformed-encoding", revision);
      return;
    }
    if (cancelled[requestId]) {
      delete cancelled[requestId];
      return;
    }
    try {
      var protocolText = "";
      var mode = "plan";
      if (wasmContext) {
        try {
          protocolText = evaluateWithWasm(wasmContext.exports, message.requestText);
          mode = "wasm";
        } catch (wasmError) {
          wasmContext = null;
          if (!planApi || !codec) throw wasmError;
        }
      }
      if (!protocolText) {
        if (!planApi || !codec) throw { code: "worker-unavailable" };
        protocolText = codec.processPasteText(message.requestText);
        if (protocolText == null) throw { code: "malformed-encoding" };
        mode = "plan";
      }
      if (cancelled[requestId]) { delete cancelled[requestId]; return; }
      post({
        type: "gb-sheet-paste-response",
        requestId: requestId,
        revision: revision,
        protocolText: protocolText,
        mode: mode,
        saved: false
      });
    } catch (error) {
      postError(requestId, error && error.code ? error.code : "worker-unavailable", revision);
    }
  }
  scope.onmessage = function (event) {
    var message = event && event.data ? event.data : null;
    if (!message || typeof message !== "object") return;
    if (message.type === "gb-sheet-paste-init") {
      initWasm(message).then(function (result) {
        post({
          type: "gb-sheet-paste-init-ok",
          requestId: validRequestId(message.requestId) ? message.requestId : null,
          protocolVersion: 1,
          mode: result.mode,
          saved: false
        });
      }).catch(function (error) {
        postError(message.requestId, error && error.code ? error.code : "worker-unavailable", null);
      });
    } else if (message.type === "gb-sheet-paste-eval") {
      handleEvaluate(message);
    } else if (message.type === "gb-sheet-paste-cancel") {
      if (validRequestId(message.requestId)) cancelled[message.requestId] = true;
    } else {
      postError(message.requestId, "malformed-encoding", message.revision);
    }
  };
})(typeof self !== "undefined" ? self : this);
