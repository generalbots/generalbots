"use strict";
/*
 * #4853 — classic Web Worker for the shared slide count summarizer.
 *
 * Messages:
 *   gb-slide-counts-init      -> gb-slide-counts-init-ok {mode:"wasm"|"rules"}
 *   gb-slide-counts-summarize -> gb-slide-counts-response {output, preview:true,
 *                                                           recorded:false, saved:false}
 *   gb-slide-counts-cancel
 * The worker loads the WASM build of the same Rust `summarize_slide_counts`
 * function when available and otherwise falls back to the identical JS rules.
 * Inputs are pre-aggregated counts and stable slide IDs only; no identifiers
 * are accepted or forwarded, and a response never records a view.
 */
(function (scope) {
  "use strict";
  var MAX_INPUT_CHARS = 65536;
  var MAX_OUTPUT_BYTES = 262144;
  if (typeof importScripts === "function") {
    try { importScripts("slides-analytics-rules.js"); } catch (error) { /* rules unavailable */ }
  }
  var rules = scope.GBSlidesAnalyticsRules;
  var wasmContext = null;
  var defaultWasmUrl = "";
  try {
    var workerHref = String((scope.location && scope.location.href) || "");
    defaultWasmUrl = workerHref.replace(/-worker\.js(\?.*)?$/, ".wasm");
    if (defaultWasmUrl === workerHref) defaultWasmUrl = "";
  } catch (error) { defaultWasmUrl = ""; }
  var autoInit = null;
  function ensureWasm() {
    if (wasmContext) return Promise.resolve();
    if (!autoInit) {
      autoInit = defaultWasmUrl ? initWasm({ wasmUrl: defaultWasmUrl }) : Promise.resolve({ mode: "rules" });
    }
    return autoInit.then(function () { return undefined; });
  }
  var cancelled = Object.create(null);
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
      type: "gb-slide-counts-error",
      requestId: validRequestId(requestId) ? requestId : null,
      revision: typeof revision === "number" ? revision : null,
      code: /^[a-z0-9-]+$/.test(String(code)) ? String(code) : "worker-unavailable",
      preview: true,
      recorded: false,
      saved: false
    });
  }
  function encodeUtf8(text) {
    if (typeof TextEncoder === "function") return new TextEncoder().encode(text);
    var out = [];
    for (var i = 0; i < text.length; i += 1) out.push(text.charCodeAt(i) & 127);
    return new Uint8Array(out);
  }
  function decodeUtf8(bytes) {
    if (typeof TextDecoder === "function") return new TextDecoder("utf-8").decode(bytes);
    var text = "";
    for (var i = 0; i < bytes.length; i += 1) text += String.fromCharCode(bytes[i]);
    return text;
  }
  function summarizeWithWasm(exports, input) {
    var inputBytes = encodeUtf8(input);
    if (!inputBytes.length || inputBytes.length > MAX_INPUT_CHARS) throw { code: "too-large" };
    var summarize = exports.gb_slide_counts_summarize || exports.summarize_slide_counts;
    var alloc = exports.gb_slide_counts_alloc || exports.wasm_bindgen_malloc;
    var free = exports.gb_slide_counts_free || exports.wasm_bindgen_free;
    var inputPtr = 0;
    var outputPtr = 0;
    try {
      inputPtr = alloc(inputBytes.length);
      outputPtr = alloc(MAX_OUTPUT_BYTES);
      if (!inputPtr || !outputPtr) throw { code: "worker-unavailable" };
      var memory = exports.memory && exports.memory.buffer;
      if (!memory || inputPtr + inputBytes.length > memory.byteLength ||
          outputPtr + MAX_OUTPUT_BYTES > memory.byteLength) {
        throw { code: "worker-unavailable" };
      }
      new Uint8Array(memory).set(inputBytes, inputPtr);
      var written = summarize(inputPtr, inputBytes.length, outputPtr, MAX_OUTPUT_BYTES);
      if (typeof written !== "number" || written === 0) throw { code: "worker-unavailable" };
      if (written < 0) throw { code: "too-large" };
      return decodeUtf8(new Uint8Array(exports.memory.buffer, outputPtr, written).slice());
    } finally {
      if (free) {
        if (inputPtr) { try { free(inputPtr, inputBytes.length); } catch (e) { /* ignore */ } }
        if (outputPtr) { try { free(outputPtr, MAX_OUTPUT_BYTES); } catch (e) { /* ignore */ } }
      }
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
          typeof (instance.exports.gb_slide_counts_summarize ||
            instance.exports.summarize_slide_counts) !== "function") {
        throw new Error("exports");
      }
      wasmContext = { exports: instance.exports };
      return { mode: "wasm" };
    }).catch(function () {
      wasmContext = null;
      return rules ? { mode: "rules" } : Promise.reject({ code: "worker-unavailable" });
    });
  }
  function handleSummarize(message) {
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
    if (typeof input !== "string" || !input.length || input.length > MAX_INPUT_CHARS) {
      postError(requestId, "malformed-encoding", revision);
      return;
    }
    try {
      var output = wasmContext ?
        summarizeWithWasm(wasmContext.exports, input) : rules.summarizeText(input);
      if (cancelled[requestId]) { delete cancelled[requestId]; return; }
      post({
        type: "gb-slide-counts-response",
        requestId: requestId,
        revision: revision,
        output: output,
        mode: wasmContext ? "wasm" : "rules",
        preview: true,
        recorded: false,
        saved: false
      });
    } catch (error) {
      if (wasmContext) {
        wasmContext = null;
        try {
          post({
            type: "gb-slide-counts-response",
            requestId: requestId,
            revision: revision,
            output: rules.summarizeText(input),
            mode: "rules",
            preview: true,
            recorded: false,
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
    if (message.type === "gb-slide-counts-init") {
      initWasm(message).then(function (result) {
        post({
          type: "gb-slide-counts-init-ok",
          requestId: validRequestId(message.requestId) ? message.requestId : null,
          protocolVersion: 1,
          mode: result.mode,
          preview: true,
          recorded: false,
          saved: false
        });
      }).catch(function (error) { postError(message.requestId, errorCode(error), null); });
    } else if (message.type === "gb-slide-counts-summarize") {
      ensureWasm().then(function () { handleSummarize(message); }, function () { handleSummarize(message); });
    } else if (message.type === "gb-slide-counts-cancel") {
      if (validRequestId(message.requestId)) cancelled[message.requestId] = true;
    } else {
      postError(message.requestId, "malformed-type", message.revision);
    }
  };
})(typeof self !== "undefined" ? self : this);
