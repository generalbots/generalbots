"use strict";
/*
 * #4830 — classic Web Worker around the shared Rust `gb_resolve_text_revision`
 * export in botooxml.wasm. Preview only: every result is tagged
 * `saveStatus: "not-saved"`; a missing export or failed instantiation fails
 * closed with `worker-unavailable` so the host can use the native preview
 * endpoint or keep the draft unchanged.
 */
(function (scope) {
  "use strict";
  if (typeof importScripts === "function") {
    try { importScripts("docs-revisions-codec.js"); } catch (_) {}
  }
  var codec = scope.GBDocsRevisionsCodec;
  var MAX_WASM_BYTES = 8 * 1024 * 1024;
  var MAX_OUTPUT_CAP = 1 << 20;
  var state = { exports: null, initPromise: null, wasmUrl: "/suite/js/botooxml.wasm" };

  function post(message, transfer) {
    if (typeof scope.postMessage === "function") scope.postMessage(message, transfer || []);
  }

  function errorCode(error) {
    return error && /^[a-z0-9-]+$/.test(String(error.code || ""))
      ? String(error.code) : "worker-unavailable";
  }

  function fail(requestId, code, detail) {
    post({
      type: "gb-revision-error",
      requestId: requestId || null,
      code: /^[a-z0-9-]+$/.test(code) ? code : "worker-unavailable",
      detail: String(detail || "").slice(0, 256)
    }, []);
  }

  function instantiate(url) {
    if (!codec) return Promise.reject(new Error("worker-unavailable"));
    if (typeof scope.WebAssembly === "undefined" || typeof scope.fetch !== "function") {
      return Promise.reject(new Error("worker-unavailable"));
    }
    if (typeof url !== "string" || !url || url.length > 2048 || /[\u0000-\u001f]/.test(url)) {
      return Promise.reject(new Error("malformed-encoding"));
    }
    return scope.fetch(url).then(function (response) {
      if (!response || !response.ok) throw new Error("worker-unavailable");
      return response.arrayBuffer();
    }).then(function (buffer) {
      if (!buffer || buffer.byteLength === 0 || buffer.byteLength > MAX_WASM_BYTES) {
        throw new Error("worker-unavailable");
      }
      return scope.WebAssembly.instantiate(buffer, {});
    }).then(function (result) {
      var exports = (result && result.instance ? result.instance : result).exports;
      if (!exports || typeof exports.gb_alloc !== "function" ||
          typeof exports.gb_free !== "function" ||
          typeof exports.gb_resolve_text_revision !== "function" ||
          !exports.memory || !exports.memory.buffer) {
        throw new Error("worker-unavailable");
      }
      return exports;
    }).catch(function (error) {
      var wrapped = new Error(errorCode(error));
      wrapped.code = errorCode(error);
      throw wrapped;
    });
  }

  function ensureReady(url) {
    if (state.exports) return Promise.resolve(state.exports);
    if (!state.initPromise) {
      state.wasmUrl = url || state.wasmUrl;
      state.initPromise = instantiate(state.wasmUrl).then(function (exports) {
        state.exports = exports;
        return exports;
      }, function (error) {
        state.initPromise = null;
        throw error;
      });
    }
    return state.initPromise;
  }

  function resolveWithWasm(exports, input) {
    var bytes = codec.utf8Encode(input);
    if (bytes.length === 0 || bytes.length > codec.MAX_BYTES) throw new Error("too-large");
    var inPtr = 0;
    var outPtr = 0;
    try {
      inPtr = exports.gb_alloc(bytes.length);
      outPtr = exports.gb_alloc(MAX_OUTPUT_CAP);
      if (!inPtr || !outPtr || inPtr < 0 || outPtr < 0) throw new Error("worker-unavailable");
      var memory = new Uint8Array(exports.memory.buffer);
      if (inPtr + bytes.length > memory.length || outPtr + MAX_OUTPUT_CAP > memory.length) {
        throw new Error("worker-unavailable");
      }
      memory.set(bytes, inPtr);
      var written = exports.gb_resolve_text_revision(inPtr, bytes.length, outPtr, MAX_OUTPUT_CAP);
      if (typeof written !== "number") throw new Error("worker-unavailable");
      if (written > 0 && written <= MAX_OUTPUT_CAP) {
        return codec.utf8Decode(new Uint8Array(exports.memory.buffer, outPtr, written).slice());
      }
      if (written < -1) throw new Error("too-large");
      throw new Error("worker-unavailable");
    } finally {
      try { if (inPtr) exports.gb_free(inPtr, bytes.length); } catch (_) {}
      try { if (outPtr) exports.gb_free(outPtr, MAX_OUTPUT_CAP); } catch (_) {}
    }
  }

  function onMessage(event) {
    var message = event && event.data !== undefined ? event.data : event;
    if (!message || typeof message !== "object" || Array.isArray(message)) {
      fail(null, "malformed-encoding");
      return;
    }
    if (message.type === "gb-revision-init") {
      ensureReady(message.wasmUrl).then(function () {
        post({ type: "gb-revision-init-ok", requestId: message.requestId || null, protocolVersion: 1 }, []);
      }, function (error) {
        fail(message.requestId, errorCode(error), error && error.message);
      });
      return;
    }
    if (message.type === "gb-revision-resolve") {
      if (typeof message.input !== "string") {
        fail(message.requestId, "malformed-encoding");
        return;
      }
      ensureReady(message.wasmUrl).then(function (exports) {
        var resultText;
        try {
          resultText = resolveWithWasm(exports, message.input);
        } catch (error) {
          fail(message.requestId, errorCode(error), error && error.message);
          return;
        }
        var encoded = codec.utf8Encode(resultText);
        post({
          type: "gb-revision-result",
          requestId: message.requestId || null,
          output: encoded.buffer,
          saveStatus: "not-saved"
        }, [encoded.buffer]);
      }, function (error) {
        fail(message.requestId, errorCode(error), error && error.message);
      });
      return;
    }
    fail(message.requestId, "unsupported-operation");
  }

  if (typeof scope.addEventListener === "function") {
    scope.addEventListener("message", onMessage);
  } else {
    scope.onmessage = onMessage;
  }
})(typeof self !== "undefined" ? self : globalThis);
