"use strict";
/*
 * #4835 — classic Web Worker for the shared row-sort planner.
 *
 * Messages:
 *   gb-sheet-sort-init   -> gb-sheet-sort-init-ok {mode:"wasm"|"rules"}
 *   gb-sheet-sort-plan   -> gb-sheet-sort-response {outcome, saved:false}
 *   gb-sheet-sort-cancel -> no response
 * The worker loads the WASM build of the same Rust `plan_row_sort` function
 * when available and otherwise falls back to the identical JS planner. A plan
 * is a preview only: it never writes cells and always carries saved:false.
 */
(function (scope) {
  "use strict";
  var MAX_INPUT_CHARS = 524288;
  var MAX_OUTPUT_BYTES = 1048576;
  if (typeof importScripts === "function") {
    try {
      importScripts("sheet-sort-refs.js");
      importScripts("sheet-sort-plan.js");
    } catch (error) { /* planner unavailable */ }
  }
  var planner = scope.GBSheetSortPlan;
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
      type: "gb-sheet-sort-error",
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
      inputPtr = exports.gb_sheet_sort_alloc(inputBytes.length);
      outputPtr = exports.gb_sheet_sort_alloc(MAX_OUTPUT_BYTES);
      if (!inputPtr || !outputPtr) throw { code: "worker-unavailable" };
      var memory = exports.memory && exports.memory.buffer;
      if (!memory || inputPtr + inputBytes.length > memory.byteLength ||
          outputPtr + MAX_OUTPUT_BYTES > memory.byteLength) {
        throw { code: "worker-unavailable" };
      }
      new Uint8Array(memory).set(inputBytes, inputPtr);
      var written = exports.gb_sheet_sort_eval(
        inputPtr, inputBytes.length, outputPtr, MAX_OUTPUT_BYTES
      );
      if (typeof written !== "number" || written === 0) throw { code: "worker-unavailable" };
      if (written < 0) throw { code: "too-large" };
      return decodeUtf8(new Uint8Array(exports.memory.buffer, outputPtr, written).slice());
    } finally {
      if (inputPtr) { try { exports.gb_sheet_sort_free(inputPtr, inputBytes.length); } catch (e) { /* ignore */ } }
      if (outputPtr) { try { exports.gb_sheet_sort_free(outputPtr, MAX_OUTPUT_BYTES); } catch (e) { /* ignore */ } }
    }
  }
  function initWasm(message) {
    if (!message.wasmUrl && !message.wasmBytes) return Promise.resolve({ mode: "rules" });
    var source = Promise.resolve(message.wasmBytes ? message.wasmBytes : null);
    if (!message.wasmBytes) {
      if (typeof scope.fetch !== "function") return Promise.resolve({ mode: "rules" });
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
      if (!instance || !instance.exports || !instance.exports.memory ||
          typeof instance.exports.gb_sheet_sort_eval !== "function" ||
          typeof instance.exports.gb_sheet_sort_alloc !== "function") {
        throw new Error("exports");
      }
      wasmContext = { exports: instance.exports };
      return { mode: "wasm" };
    }).catch(function () {
      wasmContext = null;
      return planner ? { mode: "rules" } : Promise.reject({ code: "worker-unavailable" });
    });
  }
  function normalizeOutcome(outcome) {
    if (!outcome || typeof outcome !== "object" || typeof outcome.ok !== "boolean") {
      throw { code: "malformed-response" };
    }
    if (outcome.ok) {
      var plan = outcome.plan || {};
      if (!Array.isArray(plan.permutation) || !Array.isArray(plan.edits)) {
        throw { code: "malformed-response" };
      }
      return {
        ok: true,
        plan: { permutation: plan.permutation, edits: plan.edits }
      };
    }
    return {
      ok: false,
      code: String(outcome.code || "invalid-range"),
      detail: String(outcome.detail || "")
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
    var request = message.request;
    if (!request || typeof request !== "object") {
      postError(requestId, "malformed-encoding", revision);
      return;
    }
    try {
      var outcome;
      var mode = "rules";
      if (wasmContext && planner) {
        var input = planner.encodeRequest(request);
        if (input.length > MAX_INPUT_CHARS) throw { code: "too-large" };
        outcome = normalizeOutcome(
          planner.decodeResponse(planWithWasm(wasmContext.exports, input))
        );
        mode = "wasm";
      } else {
        if (!planner) throw { code: "worker-unavailable" };
        outcome = normalizeOutcome(planner.planRowSort(request));
      }
      if (cancelled[requestId]) { delete cancelled[requestId]; return; }
      post({
        type: "gb-sheet-sort-response",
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
          post({
            type: "gb-sheet-sort-response",
            requestId: requestId,
            revision: revision,
            outcome: normalizeOutcome(planner.planRowSort(request)),
            mode: "rules",
            saved: false
          });
          return;
        } catch (fallbackError) { /* report below */ }
      }
      postError(requestId, error && error.code ? error.code : "worker-unavailable", revision);
    }
  }
  scope.onmessage = function (event) {
    var message = event && event.data ? event.data : null;
    if (!message || typeof message !== "object") return;
    if (message.type === "gb-sheet-sort-init") {
      initWasm(message).then(function (result) {
        post({
          type: "gb-sheet-sort-init-ok",
          requestId: validRequestId(message.requestId) ? message.requestId : null,
          protocolVersion: 1,
          mode: result.mode,
          saved: false
        });
      }).catch(function (error) {
        postError(message.requestId, error && error.code ? error.code : "worker-unavailable", null);
      });
    } else if (message.type === "gb-sheet-sort-plan") {
      handlePlan(message);
    } else if (message.type === "gb-sheet-sort-cancel") {
      if (validRequestId(message.requestId)) cancelled[message.requestId] = true;
    } else {
      postError(message.requestId, "malformed-encoding", message.revision);
    }
  };
})(typeof self !== "undefined" ? self : this);
