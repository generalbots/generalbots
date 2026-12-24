"use strict";
/*
 * #4711 — classic Web Worker script for the bounded botooxml bridge.
 *
 * Loads office-botooxml-wire.js + office-botooxml-bridge-codec.js with
 * importScripts(), then accepts explicit init/process/cancel messages:
 *   gb-bridge-init    -> gb-bridge-init-ok | gb-bridge-error
 *   gb-bridge-process -> gb-bridge-response | gb-bridge-error
 *   gb-bridge-cancel  (marks an opaque id cancelled before it is processed)
 *   gb-bridge-reset   (loads authoritative text/revision after a late cancel)
 *
 * No WASM binary is assumed or fetched unless init names a wasmUrl, or the
 * caller transfers bounded wasmBytes. WebAssembly, exports, memory and
 * protocol-version checks fail closed. Init aligns engine state honestly:
 * empty text starts at revision 0; non-empty initialText is loaded with one
 * bounded bootstrap edit through gb_process and reported at revision 1. An
 * expectedRevision that disagrees is refused instead of faked.
 */
(function (scope) {
  "use strict";
  var MAX_WASM_BYTES = 8 * 1024 * 1024;
  var MAX_OUTPUT_CAP = 1048576;
  var MAX_URL_CHARS = 2048;
  var MAX_ERROR_CHARS = 512;
  var BOOTSTRAP_OPAQUE_ID = "b007b007b007b007b007b007b0070001";

  if (typeof importScripts === "function") {
    try {
      importScripts("office-botooxml-wire.js", "office-botooxml-bridge-codec.js");
    } catch (_) {}
  }
  var wire = scope.GBBotooxmlWire;
  var codec = scope.GBBotooxmlBridgeCodec;

  var state = null;
  var initInProgress = false;
  var cancelled = Object.create(null);

  function bridgeError(code, detail) {
    var error = wire && wire.BridgeError ? new wire.BridgeError(code) : new Error(code);
    if (detail !== undefined && detail !== null) error.detail = String(detail).slice(0, MAX_ERROR_CHARS);
    return error;
  }

  function errorCode(error) {
    return error && typeof error.code === "string" && /^[a-z0-9-]+$/.test(error.code)
      ? error.code : "worker-unavailable";
  }

  function errorDetail(error) {
    if (!error) return "";
    if (typeof error.detail === "string") return error.detail;
    if (typeof error.message === "string") return error.message;
    return "";
  }

  function validRequestId(value) {
    return typeof value === "string" && value.length > 0 && value.length <= 128;
  }

  function post(message, transfer) {
    if (typeof scope.postMessage === "function") scope.postMessage(message, transfer || []);
  }

  function postError(requestId, code, detail) {
    post({
      type: "gb-bridge-error",
      requestId: validRequestId(requestId) ? requestId : null,
      code: /^[a-z0-9-]+$/.test(String(code)) ? String(code) : "worker-unavailable",
      message: String(detail || "").slice(0, MAX_ERROR_CHARS)
    }, []);
  }

  function focusForWasm(value) {
    var focus = wire.normalizeFocus(value);
    if (focus.selectionStart > 0xffffffff || focus.selectionEnd > 0xffffffff) {
      throw bridgeError("malformed-encoding", "focus exceeds wasm32 range");
    }
    return focus;
  }

  function processWithWasm(context, input, focus) {
    if (!input || input.length === 0) throw bridgeError("malformed-encoding", "empty input");
    if (input.length > codec.MAX_BRIDGE_MESSAGE_BYTES) throw bridgeError("too-large", "input too large");
    var inputPtr = 0;
    var outputPtr = 0;
    var outputCap = MAX_OUTPUT_CAP;
    try {
      inputPtr = context.exports.gb_alloc(input.length);
      if (typeof inputPtr !== "number" || Math.floor(inputPtr) !== inputPtr || inputPtr <= 0) {
        throw bridgeError("worker-unavailable", "input allocation failed");
      }
      outputPtr = context.exports.gb_alloc(outputCap);
      if (typeof outputPtr !== "number" || Math.floor(outputPtr) !== outputPtr || outputPtr <= 0) {
        throw bridgeError("worker-unavailable", "output allocation failed");
      }
      var buffer = context.exports.memory.buffer;
      if (!buffer || typeof buffer.byteLength !== "number" ||
          inputPtr + input.length > buffer.byteLength ||
          outputPtr + outputCap > buffer.byteLength) {
        throw bridgeError("worker-unavailable", "allocation outside wasm memory");
      }
      new Uint8Array(buffer).set(input, inputPtr);
      var result = context.exports.gb_process(
        inputPtr, input.length, outputPtr, outputCap,
        focus.nodeId, focus.selectionStart, focus.selectionEnd,
        focus.imeComposing ? 1 : 0
      );
      if (typeof result !== "number" || Math.floor(result) !== result) {
        throw bridgeError("worker-unavailable", "invalid gb_process result");
      }
      if (result > 0 && result <= outputCap) {
        return new Uint8Array(context.exports.memory.buffer, outputPtr, result).slice();
      }
      if (result < -1) throw bridgeError("too-large", "response exceeds bounded output");
      throw bridgeError("worker-unavailable", "gb_process refused input");
    } catch (error) {
      if (error && error.code) throw error;
      throw bridgeError("worker-unavailable", error && error.message);
    } finally {
      try { if (inputPtr) context.exports.gb_free(inputPtr, input.length); } catch (_) {}
      try { if (outputPtr) context.exports.gb_free(outputPtr, outputCap); } catch (_) {}
    }
  }

  function resetWithWasm(context, text, revision) {
    if (typeof context.exports.gb_reset !== "function") {
      throw bridgeError("worker-unavailable", "missing gb_reset export");
    }
    var bytes = wire.utf8Encode(text);
    if (bytes.length > codec.MAX_DOCUMENT_BYTES) throw bridgeError("too-large", "reset text too large");
    var ptr = 0;
    try {
      if (bytes.length > 0) {
        ptr = context.exports.gb_alloc(bytes.length);
        if (typeof ptr !== "number" || Math.floor(ptr) !== ptr || ptr <= 0) {
          throw bridgeError("worker-unavailable", "reset allocation failed");
        }
        var buffer = context.exports.memory.buffer;
        if (!buffer || ptr + bytes.length > buffer.byteLength) {
          throw bridgeError("worker-unavailable", "reset outside wasm memory");
        }
        new Uint8Array(buffer).set(bytes, ptr);
      }
      var low = (revision % 4294967296) >>> 0;
      var high = Math.floor(revision / 4294967296) >>> 0;
      var result = context.exports.gb_reset(ptr, bytes.length, low, high);
      if (result !== 0) throw bridgeError("worker-unavailable", "gb_reset refused state");
    } catch (error) {
      if (error && error.code) throw error;
      throw bridgeError("worker-unavailable", error && error.message);
    } finally {
      try { if (ptr) context.exports.gb_free(ptr, bytes.length); } catch (_) {}
    }
  }

  function fetchWasm(url) {
    var fetchFn = typeof scope.fetch === "function" ? scope.fetch :
      (typeof fetch === "function" ? fetch : null);
    if (typeof fetchFn !== "function") {
      return Promise.reject(bridgeError("worker-unavailable", "fetch unavailable"));
    }
    return Promise.resolve().then(function () {
      return fetchFn(url);
    }).then(function (response) {
      if (!response || !response.ok) throw bridgeError("worker-unavailable", "wasm fetch failed");
      return response.arrayBuffer();
    }).then(function (buffer) {
      if (!buffer || typeof buffer.byteLength !== "number") {
        throw bridgeError("worker-unavailable", "wasm fetch returned no bytes");
      }
      if (buffer.byteLength === 0) throw bridgeError("malformed-encoding", "empty wasm");
      if (buffer.byteLength > MAX_WASM_BYTES) throw bridgeError("too-large", "wasm exceeds bound");
      return new Uint8Array(buffer);
    }, function (error) {
      if (error && error.code) throw error;
      throw bridgeError("worker-unavailable", "wasm fetch failed");
    });
  }

  function initInternal(message, wasm) {
    return Promise.resolve().then(function () {
      if (!wire || !codec) throw bridgeError("worker-unavailable", "bridge codec unavailable");
      if (!wasm || typeof wasm.instantiate !== "function") {
        throw bridgeError("worker-unavailable", "WebAssembly unavailable");
      }
      var text = message.initialText === undefined ? "" : message.initialText;
      if (typeof text !== "string") throw bridgeError("malformed-encoding", "initialText");
      if (wire.utf8Encode(text).length > codec.MAX_DOCUMENT_BYTES) {
        throw bridgeError("too-large", "initialText exceeds document bound");
      }
      var expectedRevision = message.expectedRevision === undefined ||
        message.expectedRevision === null ? null : wire.integer(message.expectedRevision, wire.MAX_SAFE);
      var hasUrl = message.wasmUrl !== undefined && message.wasmUrl !== null;
      var hasBytes = message.wasmBytes !== undefined && message.wasmBytes !== null;
      if (hasUrl === hasBytes) throw bridgeError("worker-unavailable", "missing wasm source");
      var sourcePromise;
      if (hasUrl) {
        if (typeof message.wasmUrl !== "string" || message.wasmUrl.length === 0 ||
            message.wasmUrl.length > MAX_URL_CHARS || /[\u0000-\u001f]/.test(message.wasmUrl)) {
          throw bridgeError("malformed-encoding", "wasmUrl");
        }
        sourcePromise = fetchWasm(message.wasmUrl);
      } else {
        if (typeof message.wasmBytes === "string") throw bridgeError("malformed-encoding", "wasmBytes");
        var raw = wire.asBytes(message.wasmBytes);
        if (raw.length === 0) throw bridgeError("malformed-encoding", "empty wasm");
        if (raw.length > MAX_WASM_BYTES) throw bridgeError("too-large", "wasm exceeds bound");
        sourcePromise = Promise.resolve(raw);
      }
      return sourcePromise.then(function (bytes) {
        return wasm.instantiate(bytes, {});
      }).then(function (result) {
        var instance = result && result.instance ? result.instance : result;
        var exports = instance && instance.exports;
        if (!exports || typeof exports !== "object") {
          throw bridgeError("worker-unavailable", "missing wasm exports");
        }
        if (!exports.memory || !exports.memory.buffer ||
            typeof exports.memory.buffer.byteLength !== "number") {
          throw bridgeError("worker-unavailable", "missing wasm memory");
        }
        var required = ["gb_alloc", "gb_free", "gb_process", "gb_bridge_protocol_version", "gb_reset"];
        for (var i = 0; i < required.length; i += 1) {
          if (typeof exports[required[i]] !== "function") {
            throw bridgeError("worker-unavailable", "missing wasm export " + required[i]);
          }
        }
        var version;
        try {
          version = exports.gb_bridge_protocol_version();
        } catch (error) {
          throw bridgeError("worker-unavailable", "protocol probe failed");
        }
        if (version !== codec.PROTOCOL_VERSION) {
          throw bridgeError("unsupported-protocol", "wasm protocol version " + version);
        }
        var context = { exports: exports, memory: exports.memory };
        var actualText = text;
        var actualRevision = 0;
        var initialEdit = false;
        if (text.length > 0) {
          var envelopeBytes = codec.encodeEnvelope({
            opaqueId: BOOTSTRAP_OPAQUE_ID,
            documentRevision: 0,
            sequence: 1,
            maxMemoryBytes: codec.MAX_BRIDGE_MESSAGE_BYTES,
            operation: {
              type: "edit", startByte: 0, endByte: 0,
              replacement: text, compositionId: null
            }
          });
          var output = processWithWasm(context, envelopeBytes, wire.normalizeFocus({}));
          var decoded = codec.decodeResponse(output);
          if (decoded.outcome.kind !== "applied" || decoded.outcome.changed !== true ||
              decoded.text !== text) {
            throw bridgeError("worker-unavailable", "initial edit did not align");
          }
          actualText = decoded.text;
          actualRevision = decoded.documentRevision;
          initialEdit = true;
        }
        if (expectedRevision !== null && actualRevision !== expectedRevision) {
          throw bridgeError("stale-revision", "initialized revision " + actualRevision);
        }
        return {
          context: context,
          protocolVersion: version,
          text: actualText,
          revision: actualRevision,
          initialEdit: initialEdit
        };
      });
    });
  }

  function handleInit(message) {
    var requestId = message.requestId;
    if (!validRequestId(requestId)) {
      postError(null, "malformed-encoding", "bad requestId");
      return;
    }
    if (state || initInProgress) {
      postError(requestId, "invalid-state", "already initialized");
      return;
    }
    var wasm = typeof scope.WebAssembly !== "undefined" ? scope.WebAssembly :
      (typeof WebAssembly !== "undefined" ? WebAssembly : null);
    initInProgress = true;
    initInternal(message, wasm).then(function (result) {
      initInProgress = false;
      state = {
        exports: result.context.exports,
        memory: result.context.memory,
        protocolVersion: result.protocolVersion,
        text: result.text,
        revision: result.revision
      };
      post({
        type: "gb-bridge-init-ok",
        requestId: requestId,
        protocolVersion: result.protocolVersion,
        text: result.text,
        revision: result.revision,
        initialEdit: result.initialEdit
      }, []);
    }, function (error) {
      initInProgress = false;
      postError(requestId, errorCode(error), errorDetail(error));
    });
  }

  function handleProcess(message) {
    var requestId = message.requestId;
    if (!validRequestId(requestId)) {
      postError(null, "malformed-encoding", "bad requestId");
      return;
    }
    if (!state || !wire || !codec) {
      postError(requestId, "worker-unavailable", "not initialized");
      return;
    }
    var input;
    var envelope;
    try {
      if (message.input === undefined || message.input === null ||
          typeof message.input === "string") {
        throw bridgeError("malformed-encoding", "input");
      }
      input = wire.asBytes(message.input);
      if (input.length === 0) throw bridgeError("malformed-encoding", "empty input");
      if (input.length > codec.MAX_BRIDGE_MESSAGE_BYTES) {
        throw bridgeError("too-large", "input exceeds bound");
      }
      envelope = codec.decodeEnvelope(input);
    } catch (error) {
      postError(requestId, errorCode(error), errorDetail(error));
      return;
    }
    if (cancelled[envelope.opaqueId]) {
      postError(requestId, "cancelled", "cancelled before processing");
      return;
    }
    var focus;
    try {
      focus = focusForWasm(message.focus);
    } catch (error) {
      postError(requestId, errorCode(error), errorDetail(error));
      return;
    }
    try {
      var output = processWithWasm(state, input, focus);
      post({
        type: "gb-bridge-response",
        requestId: requestId,
        output: output.buffer
      }, [output.buffer]);
    } catch (error) {
      postError(requestId, errorCode(error), errorDetail(error));
    }
  }

  function handleReset(message) {
    var requestId = message.requestId;
    if (!validRequestId(requestId)) {
      postError(null, "malformed-encoding", "bad requestId");
      return;
    }
    if (!state || !wire || !codec) {
      postError(requestId, "worker-unavailable", "not initialized");
      return;
    }
    try {
      var text = message.text;
      if (typeof text !== "string") throw bridgeError("malformed-encoding", "text");
      if (wire.utf8Encode(text).length > codec.MAX_DOCUMENT_BYTES) {
        throw bridgeError("too-large", "text exceeds document bound");
      }
      var revision = wire.integer(message.revision, wire.MAX_SAFE);
      resetWithWasm(state, text, revision);
      state.text = text;
      state.revision = revision;
      cancelled = Object.create(null);
      post({
        type: "gb-bridge-reset-ok",
        requestId: requestId,
        text: text,
        revision: revision
      }, []);
    } catch (error) {
      postError(requestId, errorCode(error), errorDetail(error));
    }
  }

  function handleCancel(message) {
    try {
      if (!wire) throw bridgeError("worker-unavailable", "codec unavailable");
      var id = wire.opaqueIdHex(message.opaqueId);
      cancelled[id] = true;
    } catch (error) {
      postError(validRequestId(message.requestId) ? message.requestId : null,
        errorCode(error), errorDetail(error));
    }
  }

  function onMessage(event) {
    var message = event && event.data !== undefined ? event.data : event;
    try {
      if (!message || typeof message !== "object" || Array.isArray(message)) {
        throw bridgeError("malformed-encoding", "message must be an object");
      }
      if (message.type === "gb-bridge-init") handleInit(message);
      else if (message.type === "gb-bridge-process") handleProcess(message);
      else if (message.type === "gb-bridge-cancel") handleCancel(message);
      else if (message.type === "gb-bridge-reset") handleReset(message);
      else throw bridgeError("malformed-encoding", "unknown message type");
    } catch (error) {
      postError(validRequestId(message && message.requestId) ? message.requestId : null,
        errorCode(error), errorDetail(error));
    }
  }

  if (typeof scope.addEventListener === "function") {
    scope.addEventListener("message", onMessage);
  } else {
    scope.onmessage = onMessage;
  }
})(typeof self !== "undefined" ? self : globalThis);
