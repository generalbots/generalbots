"use strict";
/*
 * #4711 — Web Worker transport wrapper for the botooxml bridge host shell.
 *
 * Protocol (bounded, explicit init before edits):
 *   main->worker: gb-bridge-init{requestId,initialText,expectedRevision,wasmUrl?|wasmBytes?},
 *     gb-bridge-process{requestId,input,focus}, gb-bridge-cancel{opaqueId},
 *     gb-bridge-reset{requestId,text,revision}
 *   worker->main: gb-bridge-init-ok{requestId,protocolVersion,text,revision},
 *     gb-bridge-response{requestId,output}, gb-bridge-error{requestId,code,message?},
 *     gb-bridge-reset-ok{requestId,text,revision}
 *
 * Message sizes, wasm bytes, transferable copies, timers and protocol fields are
 * validated here. Missing/invalid workers, wasm load/instantiate failures,
 * malformed messages and timeouts fail closed; init requires an explicit wasm source.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(
      root,
      require("./office-botooxml-wire.js"),
      require("./office-botooxml-bridge-codec.js")
    );
  } else {
    root.GBBotooxmlWorkerTransport = factory(
      root, root.GBBotooxmlWire, root.GBBotooxmlBridgeCodec
    );
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root, wire, codec) {
  "use strict";
  if (!wire || !codec) {
    throw new Error("office-botooxml-worker-transport requires wire and bridge-codec modules");
  }
  var MAX_WASM_BYTES = 8 * 1024 * 1024;
  var DEFAULT_TIMEOUT_MS = 10000;
  var MAX_TIMEOUT_MS = 600000;
  var MAX_REQUEST_ID_CHARS = 128;
  var MAX_URL_CHARS = 2048;
  var MAX_ERROR_CHARS = 512;
  var BridgeError = wire.BridgeError;

  function validRequestId(value) {
    return typeof value === "string" && value.length > 0 && value.length <= MAX_REQUEST_ID_CHARS;
  }
  function validErrorCode(value) {
    return typeof value === "string" && /^[a-z0-9-]+$/.test(value);
  }

  function createWorkerTransport(worker, options) {
    var config = options || {};
    if (!worker || typeof worker.postMessage !== "function" ||
        (typeof worker.addEventListener !== "function" &&
         !("onmessage" in worker) && typeof worker.onmessage !== "function")) {
      throw new BridgeError("worker-unavailable");
    }
    var timeoutMs = config.timeoutMs === undefined
      ? DEFAULT_TIMEOUT_MS : wire.integer(config.timeoutMs, MAX_TIMEOUT_MS);
    if (timeoutMs <= 0) throw new BridgeError("malformed-encoding");
    var expectedVersion = config.expectedProtocolVersion === undefined
      ? codec.PROTOCOL_VERSION : wire.integer(config.expectedProtocolVersion, 0xffffffff);
    var setTimer = config.setTimeout ||
      (root && typeof root.setTimeout === "function" ? root.setTimeout : setTimeout);
    var clearTimer = config.clearTimeout ||
      (root && typeof root.clearTimeout === "function" ? root.clearTimeout : clearTimeout);
    var pending = Object.create(null);
    var cancelled = Object.create(null);
    var nextRequestId = 1;
    var initialized = false;
    var InitState = null;
    var faulted = false;
    var failedError = null;
    var disposed = false;
    var listenerMode = null;

    function newRequestId() { nextRequestId += 1; return "gb-" + (nextRequestId - 1); }

    function post(message, transfer) {
      if (disposed) throw new BridgeError("worker-unavailable");
      worker.postMessage(message, transfer || []);
    }

    function rejectEntry(key, error) {
      var entry = pending[key];
      if (!entry) return;
      delete pending[key];
      if (entry.timer !== null) clearTimer(entry.timer);
      entry.reject(error);
    }

    function faultAll(error) {
      if (faulted) return;
      faulted = true;
      failedError = error;
      var keys = Object.keys(pending);
      for (var i = 0; i < keys.length; i += 1) rejectEntry(keys[i], error);
    }

    function postCancel(opaqueId) {
      if (disposed || faulted) return;
      try {
        post({ type: "gb-bridge-cancel", opaqueId: opaqueId }, []);
      } catch (error) {
        faultAll(new BridgeError("worker-unavailable"));
      }
    }

    function handleErrorMessage(data) {
      if (data.requestId !== null && data.requestId !== undefined &&
          !validRequestId(data.requestId)) throw new BridgeError("malformed-encoding");
      if (!validErrorCode(data.code)) throw new BridgeError("malformed-encoding");
      if (data.message !== undefined && (typeof data.message !== "string" ||
          data.message.length > MAX_ERROR_CHARS)) throw new BridgeError("malformed-encoding");
      if (data.requestId === null || data.requestId === undefined) {
        throw new BridgeError("worker-unavailable");
      }
      if (!pending[data.requestId]) return;
      rejectEntry(data.requestId, new BridgeError(data.code));
    }

    function handleInitOk(data) {
      if (!validRequestId(data.requestId)) throw new BridgeError("malformed-encoding");
      if (typeof data.protocolVersion !== "number" ||
          Math.floor(data.protocolVersion) !== data.protocolVersion ||
          data.protocolVersion < 0 || data.protocolVersion > 0xffffffff) {
        throw new BridgeError("malformed-encoding");
      }
      if (typeof data.text !== "string") throw new BridgeError("malformed-encoding");
      if (wire.utf8Encode(data.text).length > codec.MAX_DOCUMENT_BYTES) {
        throw new BridgeError("too-large");
      }
      var revision = wire.integer(data.revision, wire.MAX_SAFE);
      var entry = pending[data.requestId];
      if (!entry) return;
      if (entry.kind !== "init") throw new BridgeError("malformed-encoding");
      if (data.protocolVersion !== expectedVersion) {
        rejectEntry(data.requestId, new BridgeError("unsupported-protocol"));
        return;
      }
      if (data.text !== entry.expectedText) {
        rejectEntry(data.requestId, new BridgeError("revalidation-failed"));
        return;
      }
      if (entry.expectedRevision !== null && revision !== entry.expectedRevision) {
        rejectEntry(data.requestId, new BridgeError("stale-revision"));
        return;
      }
      delete pending[data.requestId];
      if (entry.timer !== null) clearTimer(entry.timer);
      initialized = true;
      InitState = {
        protocolVersion: data.protocolVersion,
        text: data.text,
        revision: revision
      };
      entry.resolve({
        protocolVersion: data.protocolVersion,
        text: data.text,
        revision: revision
      });
    }

    function handleResetOk(data) {
      if (!validRequestId(data.requestId) || typeof data.text !== "string") {
        throw new BridgeError("malformed-encoding");
      }
      if (wire.utf8Encode(data.text).length > codec.MAX_DOCUMENT_BYTES) {
        throw new BridgeError("too-large");
      }
      var revision = wire.integer(data.revision, wire.MAX_SAFE);
      var entry = pending[data.requestId];
      if (!entry) return;
      if (entry.kind !== "reset") throw new BridgeError("malformed-encoding");
      if (data.text !== entry.expectedText || revision !== entry.expectedRevision) {
        rejectEntry(data.requestId, new BridgeError("revalidation-failed"));
        return;
      }
      delete pending[data.requestId];
      if (entry.timer !== null) clearTimer(entry.timer);
      InitState = { protocolVersion: entry.protocolVersion, text: data.text, revision: revision };
      entry.resolve({ text: data.text, revision: revision });
    }

    function handleResponse(data) {
      if (!validRequestId(data.requestId)) throw new BridgeError("malformed-encoding");
      var output = data.output;
      var bytes;
      if (typeof ArrayBuffer !== "undefined" && output instanceof ArrayBuffer) {
        bytes = new Uint8Array(output);
      } else if (typeof ArrayBuffer !== "undefined" && ArrayBuffer.isView &&
                 ArrayBuffer.isView(output)) {
        bytes = new Uint8Array(output.buffer, output.byteOffset, output.byteLength);
      } else {
        throw new BridgeError("malformed-encoding");
      }
      if (bytes.length === 0) throw new BridgeError("malformed-encoding");
      if (bytes.length > codec.MAX_OUTPUT_BYTES) throw new BridgeError("too-large");
      if (bytes.byteOffset !== 0 || bytes.byteLength !== bytes.buffer.byteLength) {
        bytes = bytes.slice();
      }
      var entry = pending[data.requestId];
      if (!entry) return;
      if (entry.kind !== "process") throw new BridgeError("malformed-encoding");
      delete pending[data.requestId];
      if (entry.timer !== null) clearTimer(entry.timer);
      entry.resolve(bytes);
    }

    function onMessage(event) {
      if (disposed || faulted) return;
      try {
        var data = event && event.data !== undefined ? event.data : event;
        if (!data || typeof data !== "object" || Array.isArray(data)) {
          throw new BridgeError("malformed-encoding");
        }
        if (data.type === "gb-bridge-init-ok") handleInitOk(data);
        else if (data.type === "gb-bridge-reset-ok") handleResetOk(data);
        else if (data.type === "gb-bridge-response") handleResponse(data);
        else if (data.type === "gb-bridge-error") handleErrorMessage(data);
        else throw new BridgeError("malformed-encoding");
      } catch (error) {
        faultAll(error && error.code ? error : new BridgeError("malformed-encoding"));
      }
    }

    function onWorkerError() {
      faultAll(new BridgeError("worker-unavailable"));
    }

    function onMessageError() {
      faultAll(new BridgeError("malformed-encoding"));
    }

    if (typeof worker.addEventListener === "function") {
      listenerMode = "listener";
      worker.addEventListener("message", onMessage);
      worker.addEventListener("error", onWorkerError);
      worker.addEventListener("messageerror", onMessageError);
    } else {
      listenerMode = "property";
      worker.onmessage = onMessage;
      worker.onerror = onWorkerError;
      worker.onmessageerror = onMessageError;
    }

    function init(initOptions) {
      var opts = initOptions || {};
      if (disposed) return Promise.reject(new BridgeError("worker-unavailable"));
      if (faulted) return Promise.reject(failedError);
      if (initialized) return Promise.reject(new BridgeError("invalid-state"));
      var requestId = newRequestId();
      try {
        var text = opts.text === undefined ? "" : opts.text;
        if (typeof text !== "string") throw new BridgeError("malformed-encoding");
        if (wire.utf8Encode(text).length > codec.MAX_DOCUMENT_BYTES) {
          throw new BridgeError("too-large");
        }
        var expectedRevision = opts.revision === undefined
          ? null : wire.integer(opts.revision, wire.MAX_SAFE);
        var hasUrl = opts.wasmUrl !== undefined && opts.wasmUrl !== null;
        var hasBytes = opts.wasmBytes !== undefined && opts.wasmBytes !== null;
        if (hasUrl && hasBytes) throw new BridgeError("malformed-encoding");
        if (!hasUrl && !hasBytes) throw new BridgeError("worker-unavailable");
        var message = {
          type: "gb-bridge-init",
          requestId: requestId,
          initialText: text,
          expectedRevision: expectedRevision
        };
        var transfer = [];
        if (hasUrl) {
          if (typeof opts.wasmUrl !== "string" || opts.wasmUrl.length === 0 ||
              opts.wasmUrl.length > MAX_URL_CHARS || /[\u0000-\u001f]/.test(opts.wasmUrl)) {
            throw new BridgeError("malformed-encoding");
          }
          message.wasmUrl = opts.wasmUrl;
        } else {
          if (typeof opts.wasmBytes === "string") throw new BridgeError("malformed-encoding");
          var wasmBytes = wire.asBytes(opts.wasmBytes);
          if (wasmBytes.length === 0) throw new BridgeError("malformed-encoding");
          if (wasmBytes.length > MAX_WASM_BYTES) throw new BridgeError("too-large");
          var wasmCopy = wasmBytes.slice();
          if (wasmCopy.buffer.byteLength !== wasmCopy.byteLength) {
            var exactWasm = new Uint8Array(wasmCopy.length);
            exactWasm.set(wasmCopy);
            wasmCopy = exactWasm;
          }
          message.wasmBytes = wasmCopy.buffer;
          transfer.push(wasmCopy.buffer);
        }
        return new Promise(function (resolve, reject) {
          var timer = setTimer(function () {
            if (!pending[requestId]) return;
            faultAll(new BridgeError("timeout"));
          }, timeoutMs);
          pending[requestId] = {
            kind: "init", resolve: resolve, reject: reject, timer: timer,
            expectedText: text, expectedRevision: expectedRevision
          };
          try {
            post(message, transfer);
          } catch (error) {
            faultAll(new BridgeError("worker-unavailable"));
          }
        });
      } catch (error) {
        return Promise.reject(error);
      }
    }

    function processRequest(requestBytes, focus) {
      if (disposed) return Promise.reject(new BridgeError("worker-unavailable"));
      if (faulted) return Promise.reject(failedError);
      if (!initialized) return Promise.reject(new BridgeError("worker-unavailable"));
      var requestId = newRequestId();
      try {
        var raw = wire.asBytes(requestBytes);
        if (raw.length === 0) throw new BridgeError("malformed-encoding");
        if (raw.length > codec.MAX_BRIDGE_MESSAGE_BYTES) throw new BridgeError("too-large");
        var envelope = codec.decodeEnvelope(raw);
        if (cancelled[envelope.opaqueId]) throw new BridgeError("cancelled");
        var normalizedFocus = wire.normalizeFocus(focus);
        if (normalizedFocus.selectionStart > 0xffffffff ||
            normalizedFocus.selectionEnd > 0xffffffff) {
          throw new BridgeError("malformed-encoding");
        }
        var sendFocus = {
          nodeId: normalizedFocus.nodeId,
          selectionStart: normalizedFocus.selectionStart,
          selectionEnd: normalizedFocus.selectionEnd,
          imeComposing: normalizedFocus.imeComposing
        };
        var copy = raw.slice();
        if (copy.buffer.byteLength !== copy.byteLength) {
          var exact = new Uint8Array(copy.length);
          exact.set(copy);
          copy = exact;
        }
        return new Promise(function (resolve, reject) {
          var timer = setTimer(function () {
            var entry = pending[requestId];
            if (!entry) return;
            postCancel(entry.opaqueId);
            faultAll(new BridgeError("timeout"));
          }, timeoutMs);
          pending[requestId] = {
            kind: "process", resolve: resolve, reject: reject, timer: timer,
            opaqueId: envelope.opaqueId
          };
          try {
            post({
              type: "gb-bridge-process",
              requestId: requestId,
              input: copy.buffer,
              focus: sendFocus
            }, [copy.buffer]);
          } catch (error) {
            faultAll(new BridgeError("worker-unavailable"));
          }
        });
      } catch (error) {
        return Promise.reject(error);
      }
    }

    function reconcile(text, revision) {
      if (disposed || faulted || !initialized) {
        return Promise.reject(faulted ? failedError : new BridgeError("worker-unavailable"));
      }
      if (typeof text !== "string") return Promise.reject(new BridgeError("malformed-encoding"));
      if (wire.utf8Encode(text).length > codec.MAX_DOCUMENT_BYTES) {
        return Promise.reject(new BridgeError("too-large"));
      }
      var expectedRevision;
      try { expectedRevision = wire.integer(revision, wire.MAX_SAFE); }
      catch (error) { return Promise.reject(error); }
      var requestId = newRequestId();
      return new Promise(function (resolve, reject) {
        var timer = setTimer(function () {
          if (pending[requestId]) faultAll(new BridgeError("timeout"));
        }, timeoutMs);
        pending[requestId] = {
          kind: "reset", resolve: resolve, reject: reject, timer: timer,
          expectedText: text, expectedRevision: expectedRevision,
          protocolVersion: InitState.protocolVersion
        };
        try {
          post({ type: "gb-bridge-reset", requestId: requestId,
            text: text, revision: expectedRevision }, []);
        } catch (_) { faultAll(new BridgeError("worker-unavailable")); }
      });
    }

    function cancel(opaqueId) {
      var id = wire.opaqueIdHex(opaqueId);
      cancelled[id] = true;
      if (!disposed && !faulted) postCancel(id);
      var keys = Object.keys(pending);
      for (var i = 0; i < keys.length; i += 1) {
        var entry = pending[keys[i]];
        if (entry && entry.kind === "process" && entry.opaqueId === id) {
          rejectEntry(keys[i], new BridgeError("cancelled"));
        }
      }
      return id;
    }

    function dispose() {
      if (disposed) return;
      disposed = true;
      faultAll(new BridgeError("worker-unavailable"));
      if (listenerMode === "listener" && typeof worker.removeEventListener === "function") {
        worker.removeEventListener("message", onMessage);
        worker.removeEventListener("error", onWorkerError);
        worker.removeEventListener("messageerror", onMessageError);
      } else if (listenerMode === "property") {
        worker.onmessage = null;
        worker.onerror = null;
        worker.onmessageerror = null;
      }
      if (typeof worker.terminate === "function") {
        try { worker.terminate(); } catch (_) {}
      }
    }

    return {
      init: init,
      process: processRequest,
      reconcile: reconcile,
      cancel: cancel,
      dispose: dispose,
      isInitialized: function () { return initialized && !faulted && !disposed; },
      state: function () {
        return InitState ? {
          protocolVersion: InitState.protocolVersion,
          text: InitState.text,
          revision: InitState.revision
        } : null;
      }
    };
  }

  return {
    MAX_WASM_BYTES: MAX_WASM_BYTES,
    DEFAULT_TIMEOUT_MS: DEFAULT_TIMEOUT_MS,
    createWorkerTransport: createWorkerTransport
  };
});
