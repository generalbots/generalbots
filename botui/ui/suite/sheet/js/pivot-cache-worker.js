"use strict";
/*
 * #4838 — classic Web Worker for the shared typed pivot-cache planner.
 *
 * Messages:
 *   gb-pivot-cache-init     -> gb-pivot-cache-init-ok {mode:"wasm"|"plan"}
 *   gb-pivot-cache-plan     -> gb-pivot-cache-response {outcome, saved:false}
 *   gb-pivot-cache-validate -> gb-pivot-cache-response {outcome, saved:false}
 *   gb-pivot-cache-cancel   -> no response
 * The worker loads the WASM build of the same Rust `plan_pivot_items`
 * function when available and otherwise falls back to the identical JS
 * planner. A pivot plan is preview/cache metadata only: it never writes cells
 * or reports a saved edit, and every reply carries saved:false.
 */
(function (scope) {
  "use strict";
  var MAX_INPUT_CHARS = 524288;
  var MAX_OUTPUT_BYTES = 1048576;
  if (typeof importScripts === "function") {
    try {
      importScripts("pivot-cache-values.js");
      importScripts("pivot-cache-plan.js");
    } catch (error) { /* planner unavailable */ }
  }
  var planner = scope.GBSheetPivotPlan;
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
      type: "gb-pivot-cache-error",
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
  function planWithWasm(exports, input) {
    var inputBytes = encodeUtf8(input);
    if (!inputBytes.length || inputBytes.length > MAX_INPUT_CHARS) throw { code: "too-large" };
    var inputPtr = 0;
    var outputPtr = 0;
    try {
      inputPtr = exports.gb_sheet_pivot_alloc(inputBytes.length);
      outputPtr = exports.gb_sheet_pivot_alloc(MAX_OUTPUT_BYTES);
      if (!inputPtr || !outputPtr) throw { code: "worker-unavailable" };
      var memory = exports.memory && exports.memory.buffer;
      if (!memory || inputPtr + inputBytes.length > memory.byteLength ||
          outputPtr + MAX_OUTPUT_BYTES > memory.byteLength) {
        throw { code: "worker-unavailable" };
      }
      new Uint8Array(memory).set(inputBytes, inputPtr);
      var written = exports.gb_sheet_pivot_eval(
        inputPtr, inputBytes.length, outputPtr, MAX_OUTPUT_BYTES
      );
      if (typeof written !== "number" || written === 0) throw { code: "worker-unavailable" };
      if (written < 0) throw { code: "too-large" };
      return decodeUtf8(new Uint8Array(exports.memory.buffer, outputPtr, written).slice());
    } finally {
      if (inputPtr) { try { exports.gb_sheet_pivot_free(inputPtr, inputBytes.length); } catch (e) { /* ignore */ } }
      if (outputPtr) { try { exports.gb_sheet_pivot_free(outputPtr, MAX_OUTPUT_BYTES); } catch (e) { /* ignore */ } }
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
          typeof exports.gb_sheet_pivot_eval !== "function" ||
          typeof exports.gb_sheet_pivot_alloc !== "function" ||
          typeof exports.gb_sheet_pivot_free !== "function") {
        throw new Error("exports");
      }
      if (typeof exports.gb_sheet_pivot_protocol_version === "function" &&
          exports.gb_sheet_pivot_protocol_version() !== 1) {
        throw new Error("protocol");
      }
      wasmContext = { exports: exports };
      return { mode: "wasm" };
    }).catch(function () {
      wasmContext = null;
      return planner ? { mode: "plan" } : Promise.reject({ code: "worker-unavailable" });
    });
  }
  function evaluateText(inputText) {
    if (!planner) throw { code: "worker-unavailable" };
    if (wasmContext) {
      try {
        var decoded = planner.decodeResponse(planWithWasm(wasmContext.exports, inputText));
        return { outcome: decoded, mode: "wasm" };
      } catch (wasmError) {
        wasmContext = null;
      }
    }
    return {
      outcome: planner.decodeResponse(planner.planPivotText(inputText)),
      mode: "plan"
    };
  }
  function handlePlan(message) {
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
    try {
      if (!planner) throw { code: "worker-unavailable" };
      var inputText = planner.encodePlanRequest(message.request);
      if (inputText.length > MAX_INPUT_CHARS) throw { code: "too-large" };
      var result = evaluateText(inputText);
      if (cancelled[requestId]) {
        delete cancelled[requestId];
        return;
      }
      post({
        type: "gb-pivot-cache-response",
        requestId: requestId,
        revision: revision,
        outcome: result.outcome,
        mode: result.mode,
        saved: false
      });
    } catch (error) {
      if (wasmContext && planner) {
        wasmContext = null;
        try {
          var fallbackText = planner.encodePlanRequest(message.request);
          var fallbackOutcome = planner.decodeResponse(planner.planPivotText(fallbackText));
          if (cancelled[requestId]) {
            delete cancelled[requestId];
            return;
          }
          post({
            type: "gb-pivot-cache-response",
            requestId: requestId,
            revision: revision,
            outcome: fallbackOutcome,
            mode: "plan",
            saved: false
          });
          return;
        } catch (fallbackError) { /* report below */ }
      }
      postError(requestId, error && error.code ? error.code : "worker-unavailable", revision);
    }
  }
  function handleValidate(message) {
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
    try {
      if (!planner) throw { code: "worker-unavailable" };
      var inputText = planner.encodeValidateRequest(message.plan);
      if (inputText.length > MAX_INPUT_CHARS) throw { code: "too-large" };
      var result = evaluateText(inputText);
      if (cancelled[requestId]) {
        delete cancelled[requestId];
        return;
      }
      post({
        type: "gb-pivot-cache-response",
        requestId: requestId,
        revision: revision,
        outcome: result.outcome,
        mode: result.mode,
        saved: false
      });
    } catch (error) {
      postError(requestId, error && error.code ? error.code : "worker-unavailable", revision);
    }
  }
  scope.onmessage = function (event) {
    var message = event && event.data ? event.data : null;
    if (!message || typeof message !== "object") return;
    if (message.type === "gb-pivot-cache-init") {
      initWasm(message).then(function (result) {
        post({
          type: "gb-pivot-cache-init-ok",
          requestId: validRequestId(message.requestId) ? message.requestId : null,
          protocolVersion: 1,
          mode: result.mode,
          saved: false
        });
      }).catch(function (error) {
        postError(message.requestId, error && error.code ? error.code : "worker-unavailable", null);
      });
    } else if (message.type === "gb-pivot-cache-plan") {
      handlePlan(message);
    } else if (message.type === "gb-pivot-cache-validate") {
      handleValidate(message);
    } else if (message.type === "gb-pivot-cache-cancel") {
      if (validRequestId(message.requestId)) cancelled[message.requestId] = true;
    } else {
      postError(message.requestId, "malformed-encoding", message.revision);
    }
  };
})(typeof self !== "undefined" ? self : this);
