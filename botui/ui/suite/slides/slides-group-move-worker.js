"use strict";
/*
 * #4847 — classic Web Worker for the shared slide-group translation.
 *
 * Messages:
 *   gb-group-move-init      -> gb-group-move-init-ok {mode:"wasm"|"rules"}
 *   gb-group-move-translate -> gb-group-move-response {output, saved:false}
 *   gb-group-move-cancel
 * The worker loads the WASM build of the same Rust `translate_slide_group`
 * function when available and otherwise falls back to the identical JS rules.
 * Responses are previews only and always carry saved:false.
 */
(function (scope) {
  "use strict";
  var MAX_INPUT_CHARS = 65536;
  var MAX_OUTPUT_BYTES = 262144;
  if (typeof importScripts === "function") {
    try { importScripts("slides-group-move-rules.js"); } catch (error) { /* rules unavailable */ }
  }
  var rules = scope.GBSlidesGroupMoveRules;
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
  // A worker without a resolvable `.wasm` sibling runs purely from the
  // shared JS rules, so it can answer immediately without a microtask hop.
  // Real browsers resolve `/suite/slides/slides-group-move.wasm` and keep the
  // asynchronous WASM initialization path below.
  var wasmReady = !defaultWasmUrl;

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
      type: "gb-group-move-error",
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
  function translateWithWasm(exports, input) {
    var inputBytes = encodeUtf8(input);
    if (!inputBytes.length || inputBytes.length > MAX_INPUT_CHARS) throw { code: "malformed-encoding" };
    var inputPtr = 0;
    var outputPtr = 0;
    try {
      inputPtr = exports.gb_group_move_alloc(inputBytes.length);
      outputPtr = exports.gb_group_move_alloc(MAX_OUTPUT_BYTES);
      if (!inputPtr || !outputPtr) throw { code: "worker-unavailable" };
      var memory = exports.memory && exports.memory.buffer;
      if (!memory || inputPtr + inputBytes.length > memory.byteLength ||
          outputPtr + MAX_OUTPUT_BYTES > memory.byteLength) {
        throw { code: "worker-unavailable" };
      }
      new Uint8Array(memory).set(inputBytes, inputPtr);
      var written = exports.gb_group_move_translate(inputPtr, inputBytes.length, outputPtr, MAX_OUTPUT_BYTES);
      if (typeof written !== "number" || written === 0) throw { code: "worker-unavailable" };
      if (written < 0) throw { code: "too-large" };
      return decodeUtf8(new Uint8Array(exports.memory.buffer, outputPtr, written).slice());
    } finally {
      if (inputPtr) { try { exports.gb_group_move_free(inputPtr, inputBytes.length); } catch (e) { /* ignore */ } }
      if (outputPtr) { try { exports.gb_group_move_free(outputPtr, MAX_OUTPUT_BYTES); } catch (e) { /* ignore */ } }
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
          typeof instance.exports.gb_group_move_alloc !== "function" ||
          typeof instance.exports.gb_group_move_free !== "function" ||
          typeof instance.exports.gb_group_move_translate !== "function") {
        throw new Error("exports");
      }
      wasmContext = { exports: instance.exports };
      return { mode: "wasm" };
    }).catch(function () {
      wasmContext = null;
      return rules ? { mode: "rules" } : Promise.reject({ code: "worker-unavailable" });
    });
  }
  function handleTranslate(message) {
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
      var output = wasmContext ? translateWithWasm(wasmContext.exports, input) : rules.translateText(input);
      if (cancelled[requestId]) { delete cancelled[requestId]; return; }
      post({
        type: "gb-group-move-response",
        requestId: requestId,
        revision: revision,
        output: output,
        saved: false
      });
    } catch (error) {
      if (wasmContext) {
        wasmContext = null;
        try {
          post({
            type: "gb-group-move-response",
            requestId: requestId,
            revision: revision,
            output: rules.translateText(input),
            saved: false,
            mode: "rules"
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
    if (message.type === "gb-group-move-init") {
      initWasm(message).then(function (result) {
        post({
          type: "gb-group-move-init-ok",
          requestId: validRequestId(message.requestId) ? message.requestId : null,
          protocolVersion: 1,
          mode: result.mode,
          saved: false
        });
      }).catch(function (error) { postError(message.requestId, errorCode(error), null); });
    } else if (message.type === "gb-group-move-translate") {
      if (wasmContext) { handleTranslate(message); return; }
      if (wasmReady) { handleTranslate(message); return; }
      ensureWasm().then(function () { wasmReady = true; handleTranslate(message); }, function () { wasmReady = true; handleTranslate(message); });
    } else if (message.type === "gb-group-move-cancel") {
      if (validRequestId(message.requestId)) cancelled[message.requestId] = true;
    } else {
      postError(message.requestId, "malformed-type", message.revision);
    }
  };
})(typeof self !== "undefined" ? self : this);
