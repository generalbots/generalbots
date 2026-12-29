"use strict";
/*
 * #4840 — bounded browser helper for the shared scenario WASM module.
 *
 * Loads the `gb-sheet-scenario-v1` ABI from botsheet-core/scenario-wasm and
 * copies request/response bytes through its linear memory. This module only
 * plans a change set; it never writes a cell or claims a save.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSheetScenarioWasm = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var MAX_INPUT_BYTES = 512 * 1024;
  var MAX_OUTPUT_BYTES = 1024 * 1024;
  var MAX_MODULE_BYTES = 8 * 1024 * 1024;

  function encodeUtf8(text) {
    if (typeof TextEncoder === "function") return new TextEncoder().encode(text);
    var out = [];
    var source = String(text == null ? "" : text);
    for (var i = 0; i < source.length; i += 1) {
      var code = source.charCodeAt(i);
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
  function validateExports(exports) {
    if (!exports || !exports.memory ||
        typeof exports.gb_sheet_scenario_eval !== "function" ||
        typeof exports.gb_sheet_scenario_alloc !== "function" ||
        typeof exports.gb_sheet_scenario_free !== "function") {
      throw new Error("exports");
    }
    if (typeof exports.gb_sheet_scenario_protocol_version === "function" &&
        exports.gb_sheet_scenario_protocol_version() !== 1) {
      throw new Error("protocol-version");
    }
    return exports;
  }
  function instantiate(bytes) {
    if (!bytes || !bytes.length || bytes.length > MAX_MODULE_BYTES) {
      return Promise.reject(new Error("bounds"));
    }
    return WebAssembly.instantiate(bytes, {}).then(function (result) {
      var instance = result && result.instance ? result.instance : result;
      return validateExports(instance && instance.exports);
    });
  }
  function evaluate(exports, requestText) {
    var api = validateExports(exports);
    var input = encodeUtf8(String(requestText == null ? "" : requestText));
    if (!input.length || input.length > MAX_INPUT_BYTES) throw { code: "too-large" };
    var inputPtr = 0;
    var outputPtr = 0;
    try {
      inputPtr = api.gb_sheet_scenario_alloc(input.length);
      outputPtr = api.gb_sheet_scenario_alloc(MAX_OUTPUT_BYTES);
      if (!inputPtr || !outputPtr) throw { code: "worker-unavailable" };
      var memory = api.memory && api.memory.buffer;
      if (!memory || inputPtr + input.length > memory.byteLength ||
          outputPtr + MAX_OUTPUT_BYTES > memory.byteLength) {
        throw { code: "worker-unavailable" };
      }
      new Uint8Array(memory).set(input, inputPtr);
      var written = api.gb_sheet_scenario_eval(inputPtr, input.length, outputPtr, MAX_OUTPUT_BYTES);
      if (typeof written !== "number" || written === 0) throw { code: "worker-unavailable" };
      if (written < 0) throw { code: "too-large" };
      return decodeUtf8(new Uint8Array(api.memory.buffer, outputPtr, written).slice());
    } finally {
      if (inputPtr) { try { api.gb_sheet_scenario_free(inputPtr, input.length); } catch (error) { /* ignore */ } }
      if (outputPtr) { try { api.gb_sheet_scenario_free(outputPtr, MAX_OUTPUT_BYTES); } catch (error) { /* ignore */ } }
    }
  }

  return {
    MAX_INPUT_BYTES: MAX_INPUT_BYTES,
    MAX_OUTPUT_BYTES: MAX_OUTPUT_BYTES,
    encodeUtf8: encodeUtf8,
    decodeUtf8: decodeUtf8,
    validateExports: validateExports,
    instantiate: instantiate,
    evaluate: evaluate,
  };
});
