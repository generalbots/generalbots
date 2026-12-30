"use strict";
/*
 * #4828 — classic Web Worker for bounded Project Gantt drag preview and render
 * geometry. Loads the shared codecs and only accepts explicit init/preview/
 * render messages. The wasm module is required to export gb_alloc, gb_free,
 * gb_gantt_preview_drag and bounded memory; render additionally requires
 * gb_gantt_render. No imports or DOM access occur.
 */
(function (scope) {
  "use strict";
  var MAX_WASM_BYTES = 8 * 1024 * 1024;
  var MAX_REQUEST_ID_CHARS = 128;
  var MAX_URL_CHARS = 2048;
  var MAX_ERROR_CHARS = 512;
  if (typeof importScripts === "function") {
    try { importScripts("project-gantt-wasm-codec.js"); } catch (_) {}
    try { importScripts("project-gantt-wasm-render-codec.js"); } catch (_) {}
  }
  var codec = scope.ProjectGanttWasmCodec;
  var renderCodec = scope.ProjectGanttWasmRenderCodec;
  var state = null;
  var initPending = false;

  function workerError(code, detail) {
    var error = codec && codec.CodecError
      ? new codec.CodecError(code) : new Error(code);
    if (detail !== undefined && detail !== null) {
      error.detail = String(detail).slice(0, MAX_ERROR_CHARS);
    }
    return error;
  }
  function errorCode(error) {
    if (codec && codec.codeOf) return codec.codeOf(error);
    return "worker_unavailable";
  }
  function errorDetail(error) {
    if (!error) return "";
    return typeof error.detail === "string" ? error.detail
      : String(error.message || "").slice(0, MAX_ERROR_CHARS);
  }
  function validRequestId(value) {
    return typeof value === "string" && value.length > 0 &&
      value.length <= MAX_REQUEST_ID_CHARS;
  }
  function post(message, transfer) {
    if (typeof scope.postMessage === "function") {
      scope.postMessage(message, transfer || []);
    }
  }
  function postError(requestId, code, detail) {
    post({
      type: "project-gantt-error",
      requestId: validRequestId(requestId) ? requestId : null,
      code: /^[a-z0-9_-]+$/.test(String(code)) ? String(code) : "malformed_encoding",
      message: String(detail || "").slice(0, MAX_ERROR_CHARS)
    }, []);
  }
  function isArrayBuffer(value) {
    return typeof ArrayBuffer !== "undefined" && value !== null &&
      Object.prototype.toString.call(value) === "[object ArrayBuffer]";
  }
  function bytesOf(value, max, code) {
    var bytes;
    if (isArrayBuffer(value)) {
      bytes = new Uint8Array(value);
    } else if (typeof ArrayBuffer !== "undefined" && ArrayBuffer.isView &&
               ArrayBuffer.isView(value)) {
      bytes = new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
    } else {
      throw workerError("malformed_encoding", "expected bytes");
    }
    if (bytes.length > max) throw workerError(code || "too_large");
    return bytes;
  }
  function validUrl(value) {
    return typeof value === "string" && value.length > 0 &&
      value.length <= MAX_URL_CHARS && !/[\u0000-\u0020]/.test(value);
  }
  function wasmBytes(message) {
    var hasUrl = message.wasmUrl !== undefined && message.wasmUrl !== null;
    var hasBytes = message.wasmBytes !== undefined && message.wasmBytes !== null;
    if (hasUrl === hasBytes) {
      return Promise.reject(workerError("malformed_encoding",
        "exactly one wasm source is required"));
    }
    if (hasUrl) {
      if (!validUrl(message.wasmUrl)) {
        return Promise.reject(workerError("malformed_encoding", "invalid wasmUrl"));
      }
      if (typeof scope.fetch !== "function") {
        return Promise.reject(workerError("worker_unavailable", "fetch unavailable"));
      }
      return Promise.resolve(scope.fetch(message.wasmUrl, {
        credentials: "same-origin"
      })).then(function (response) {
        if (!response || !response.ok) {
          throw workerError("worker_unavailable", "wasm fetch failed");
        }
        return response.arrayBuffer();
      }).then(function (buffer) {
        return bytesOf(buffer, MAX_WASM_BYTES, "too_large");
      });
    }
    try {
      return Promise.resolve(bytesOf(message.wasmBytes, MAX_WASM_BYTES, "too_large"));
    } catch (error) {
      return Promise.reject(error);
    }
  }
  function init(message) {
    if (!codec) return Promise.reject(workerError("worker_unavailable"));
    if (state || initPending) {
      return Promise.reject(workerError("invalid_state", "already initialized"));
    }
    if (!scope.WebAssembly ||
        typeof scope.WebAssembly.instantiate !== "function") {
      return Promise.reject(workerError("worker_unavailable", "WebAssembly unavailable"));
    }
    initPending = true;
    return wasmBytes(message).then(function (bytes) {
      if (!bytes || bytes.length < 8) {
        throw workerError("malformed_encoding", "wasm bytes too short");
      }
      return scope.WebAssembly.instantiate(bytes);
    }).then(function (result) {
      var instance = result && result.instance ? result.instance : result;
      var exports = instance && instance.exports;
      if (!exports || typeof exports.gb_alloc !== "function" ||
          typeof exports.gb_free !== "function" ||
          typeof exports.gb_gantt_preview_drag !== "function") {
        throw workerError("worker_unavailable", "missing Gantt WASM exports");
      }
      if (typeof exports.gb_bridge_protocol_version === "function" &&
          exports.gb_bridge_protocol_version() !== codec.PROTOCOL_VERSION) {
        throw workerError("unsupported_protocol");
      }
      if (!exports.memory || !exports.memory.buffer ||
          typeof exports.memory.buffer.byteLength !== "number") {
        throw workerError("worker_unavailable", "missing WASM memory");
      }
      state = { exports: exports };
      initPending = false;
      return { protocolVersion: codec.PROTOCOL_VERSION };
    }, function (error) {
      initPending = false;
      throw error;
    });
  }
  function invoke(input, exportName, outputCap, label) {
    if (!state || !state.exports) {
      throw workerError("worker_unavailable", label + " worker is not initialized");
    }
    if (!input || input.length === 0) {
      throw workerError("malformed_encoding", "empty " + label + " request");
    }
    if (input.length > codec.MAX_MESSAGE_BYTES) {
      throw workerError("too_large", label + " request exceeds bound");
    }
    var exports = state.exports;
    var fn = exports[exportName];
    if (typeof fn !== "function") {
      throw workerError("worker_unavailable", "missing Gantt WASM export " + exportName);
    }
    var inputPtr = 0;
    var outputPtr = 0;
    try {
      inputPtr = exports.gb_alloc(input.length);
      if (typeof inputPtr !== "number" || Math.floor(inputPtr) !== inputPtr ||
          inputPtr <= 0) throw workerError("worker_unavailable", "input alloc failed");
      outputPtr = exports.gb_alloc(outputCap);
      if (typeof outputPtr !== "number" || Math.floor(outputPtr) !== outputPtr ||
          outputPtr <= 0) throw workerError("worker_unavailable", "output alloc failed");
      var buffer = exports.memory.buffer;
      if (inputPtr + input.length > buffer.byteLength ||
          outputPtr + outputCap > buffer.byteLength) {
        throw workerError("worker_unavailable", "alloc outside wasm memory");
      }
      new Uint8Array(buffer).set(input, inputPtr);
      var written = fn(inputPtr, input.length, outputPtr, outputCap);
      if (typeof written !== "number" || Math.floor(written) !== written) {
        throw workerError("worker_unavailable", "invalid wasm return");
      }
      if (written === -1) throw workerError("wasm_refused");
      if (written < -1) throw workerError("too_large", label + " response exceeds cap");
      if (written <= 0 || written > outputCap) {
        throw workerError("worker_unavailable", "empty " + label + " response");
      }
      return new Uint8Array(
        exports.memory.buffer, outputPtr, written
      ).slice();
    } catch (error) {
      if (error && error.code) throw error;
      throw workerError("worker_unavailable", error && error.message);
    } finally {
      if (inputPtr > 0) exports.gb_free(inputPtr, input.length);
      if (outputPtr > 0) exports.gb_free(outputPtr, outputCap);
    }
  }
  function preview(input) {
    return invoke(input, "gb_gantt_preview_drag", codec.MAX_WORKER_OUTPUT_BYTES, "preview");
  }
  function render(input) {
    if (!renderCodec) {
      throw workerError("worker_unavailable", "render codec unavailable");
    }
    return invoke(input, "gb_gantt_render", renderCodec.MAX_RENDER_RESPONSE_BYTES, "render");
  }
  function onMessage(event) {
    var data = event && event.data !== undefined ? event.data : event;
    var requestId = data && validRequestId(data.requestId) ? data.requestId : null;
    try {
      if (!data || typeof data !== "object" || Array.isArray(data)) {
        throw workerError("malformed_encoding");
      }
      if (data.type === "project-gantt-init") {
        if (requestId === null) throw workerError("malformed_encoding");
        init(data).then(function (result) {
          post({
            type: "project-gantt-init-ok",
            requestId: requestId,
            protocolVersion: result.protocolVersion
          }, []);
        }, function (error) {
          postError(requestId, errorCode(error), errorDetail(error));
        });
        return;
      }
      if (data.type === "project-gantt-preview") {
        if (requestId === null) throw workerError("malformed_encoding");
        var input = bytesOf(data.input, codec.MAX_MESSAGE_BYTES, "too_large");
        var output = preview(input);
        var buffer = output.buffer.slice(
          output.byteOffset, output.byteOffset + output.byteLength
        );
        post({
          type: "project-gantt-preview-response",
          requestId: requestId,
          output: buffer
        }, [buffer]);
        return;
      }
      if (data.type === "project-gantt-render") {
        if (requestId === null) throw workerError("malformed_encoding");
        var renderInput = bytesOf(data.input, codec.MAX_MESSAGE_BYTES, "too_large");
        var renderOutput = render(renderInput);
        var renderBuffer = renderOutput.buffer.slice(
          renderOutput.byteOffset, renderOutput.byteOffset + renderOutput.byteLength
        );
        post({
          type: "project-gantt-render-response",
          requestId: requestId,
          output: renderBuffer
        }, [renderBuffer]);
        return;
      }
      throw workerError("malformed_encoding");
    } catch (error) {
      postError(requestId, errorCode(error), errorDetail(error));
    }
  }
  if (typeof scope.addEventListener === "function") {
    scope.addEventListener("message", onMessage);
  } else {
    scope.onmessage = onMessage;
  }
})(typeof self !== "undefined" ? self : this);
