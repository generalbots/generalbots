"use strict";
/*
 * #4828 — bounded client transport for the Project Gantt preview/render worker.
 * Requests are explicit (init, then preview or render) and carry only GBGP1/
 * GBGR1 bytes or a bounded wasm source. Every response is decoded by the
 * matching codec; refusals keep applied=false and no task/date/actual/baseline
 * mutation is possible through this API. Missing workers, stale replies and
 * malformed messages fail closed with typed codes.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(
      root,
      require("./project-gantt-wasm-codec.js"),
      require("./project-gantt-wasm-render-codec.js")
    );
  } else {
    root.ProjectGanttWasmClient = factory(
      root, root.ProjectGanttWasmCodec, root.ProjectGanttWasmRenderCodec
    );
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (
  root, codec, renderCodec
) {
  "use strict";
  if (!codec) throw new Error("project-gantt-wasm-client requires codec module");
  var MAX_WASM_BYTES = 8 * 1024 * 1024;
  var DEFAULT_TIMEOUT_MS = 10000;
  var MAX_TIMEOUT_MS = 600000;
  var MAX_REQUEST_ID_CHARS = 128;
  var MAX_URL_CHARS = 2048;
  var MAX_ERROR_CHARS = 512;
  var CodecError = codec.CodecError;

  function fail(code, detail) {
    var error = new CodecError(code);
    if (detail) error.detail = String(detail).slice(0, MAX_ERROR_CHARS);
    return error;
  }
  function validRequestId(value) {
    return typeof value === "string" && value.length > 0 &&
      value.length <= MAX_REQUEST_ID_CHARS;
  }
  function validUrl(value) {
    return typeof value === "string" && value.length > 0 &&
      value.length <= MAX_URL_CHARS && !/[\u0000-\u0020]/.test(value);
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
      throw fail(code || "malformed_encoding");
    }
    if (bytes.length === 0) throw fail("malformed_encoding");
    if (bytes.length > max) throw fail(code || "malformed_encoding");
    return bytes;
  }
  function createClient(worker, options) {
    var config = options || {};
    if (!worker || typeof worker.postMessage !== "function" ||
        (typeof worker.addEventListener !== "function" &&
         !("onmessage" in worker) && typeof worker.onmessage !== "function")) {
      throw fail("worker_unavailable");
    }
    var timeoutMs = config.timeoutMs === undefined
      ? DEFAULT_TIMEOUT_MS : config.timeoutMs;
    if (typeof timeoutMs !== "number" || !isFinite(timeoutMs) ||
        Math.floor(timeoutMs) !== timeoutMs || timeoutMs <= 0 ||
        timeoutMs > MAX_TIMEOUT_MS) throw fail("malformed_encoding");
    var setTimer = config.setTimeout ||
      (root && typeof root.setTimeout === "function" ? root.setTimeout : setTimeout);
    var clearTimer = config.clearTimeout ||
      (root && typeof root.clearTimeout === "function" ? root.clearTimeout : clearTimeout);
    var pending = Object.create(null);
    var nextId = 1;
    var initialized = false;
    var initPending = false;
    var disposed = false;
    var faulted = null;
    var protocolVersion = null;

    function newRequestId() {
      nextId += 1;
      return "gp-" + (nextId - 1);
    }
    function post(message, transfer) {
      if (disposed) throw fail("worker_unavailable");
      worker.postMessage(message, transfer || []);
    }
    function removePending(key) {
      var entry = pending[key];
      if (!entry) return null;
      delete pending[key];
      if (entry.timer !== null) clearTimer(entry.timer);
      return entry;
    }
    function rejectEntry(key, error) {
      var entry = removePending(key);
      if (entry) entry.reject(error);
    }
    function faultAll(error) {
      if (faulted) return;
      faulted = error;
      Object.keys(pending).forEach(function (key) { rejectEntry(key, error); });
    }
    function handleInitOk(data) {
      if (!validRequestId(data.requestId)) throw fail("malformed_encoding");
      if (data.protocolVersion !== codec.PROTOCOL_VERSION) {
        throw fail("unsupported_protocol");
      }
      var entry = pending[data.requestId];
      if (!entry) return;
      if (entry.kind !== "init") throw fail("malformed_encoding");
      removePending(data.requestId);
      initialized = true;
      initPending = false;
      protocolVersion = data.protocolVersion;
      entry.resolve({ protocolVersion: protocolVersion });
    }
    function handleResponse(data) {
      if (!validRequestId(data.requestId)) throw fail("malformed_encoding");
      var entry = pending[data.requestId];
      if (!entry) return;
      if (entry.kind !== "preview" && entry.kind !== "render") {
        throw fail("malformed_encoding");
      }
      var isRender = entry.kind === "render";
      if (isRender && !renderCodec) {
        throw fail("worker_unavailable", "render codec unavailable");
      }
      var limit = isRender ? renderCodec.MAX_RENDER_RESPONSE_BYTES : codec.MAX_MESSAGE_BYTES;
      var output = bytesOf(data.output, limit, "too_large");
      removePending(data.requestId);
      try {
        entry.resolve(isRender
          ? renderCodec.decodeRenderResponse(output)
          : codec.decodeResponse(output));
      } catch (error) {
        entry.reject(error && error.code ? error : fail("malformed_encoding"));
      }
    }
    function handleError(data) {
      if (data.requestId !== null && data.requestId !== undefined &&
          !validRequestId(data.requestId)) throw fail("malformed_encoding");
      if (typeof data.code !== "string" || !/^[a-z0-9_-]+$/.test(data.code)) {
        throw fail("malformed_encoding");
      }
      if (data.message !== undefined && (typeof data.message !== "string" ||
          data.message.length > MAX_ERROR_CHARS)) throw fail("malformed_encoding");
      if (data.requestId === null || data.requestId === undefined) {
        throw fail(data.code);
      }
      var error = new CodecError(data.code);
      if (data.message) error.detail = data.message;
      rejectEntry(data.requestId, error);
    }
    function onMessage(event) {
      if (disposed || faulted) return;
      try {
        var data = event && event.data !== undefined ? event.data : event;
        if (!data || typeof data !== "object" || Array.isArray(data)) {
          throw fail("malformed_encoding");
        }
        if (data.type === "project-gantt-init-ok") handleInitOk(data);
        else if (data.type === "project-gantt-preview-response" ||
                 data.type === "project-gantt-render-response") handleResponse(data);
        else if (data.type === "project-gantt-error") handleError(data);
        else throw fail("malformed_encoding");
      } catch (error) {
        faultAll(error && error.code ? error : fail("malformed_encoding"));
      }
    }
    function onWorkerError() { faultAll(fail("worker_unavailable")); }
    function onMessageError() { faultAll(fail("malformed_encoding")); }
    if (typeof worker.addEventListener === "function") {
      worker.addEventListener("message", onMessage);
      worker.addEventListener("error", onWorkerError);
      worker.addEventListener("messageerror", onMessageError);
    } else {
      worker.onmessage = onMessage;
      worker.onerror = onWorkerError;
      worker.onmessageerror = onMessageError;
    }
    function request(kind, type, fields, transfer) {
      if (disposed || faulted) return Promise.reject(faulted || fail("worker_unavailable"));
      var requestId = newRequestId();
      return new Promise(function (resolve, reject) {
        var entry = {
          kind: kind, resolve: resolve, reject: reject, timer: null
        };
        pending[requestId] = entry;
        try {
          entry.timer = setTimer(function () {
            rejectEntry(requestId, fail("timeout"));
          }, timeoutMs);
          var message = { type: type, requestId: requestId };
          Object.keys(fields || {}).forEach(function (key) { message[key] = fields[key]; });
          post(message, transfer || []);
        } catch (error) {
          rejectEntry(requestId, error && error.code ? error : fail("worker_unavailable"));
        }
      });
    }
    function init(initOptions) {
      var opts = initOptions || {};
      if (disposed || faulted) return Promise.reject(faulted || fail("worker_unavailable"));
      if (initialized || initPending) return Promise.reject(fail("invalid_state"));
      var hasUrl = opts.wasmUrl !== undefined && opts.wasmUrl !== null;
      var hasBytes = opts.wasmBytes !== undefined && opts.wasmBytes !== null;
      if (hasUrl === hasBytes) return Promise.reject(fail("malformed_encoding"));
      var fields = {};
      var transfer = [];
      try {
        if (hasUrl) {
          if (!validUrl(opts.wasmUrl)) throw fail("malformed_encoding");
          fields.wasmUrl = opts.wasmUrl;
        } else {
          var view = bytesOf(opts.wasmBytes, MAX_WASM_BYTES, "too_large");
          if (view.length < 8) throw fail("malformed_encoding");
          var copy = new Uint8Array(view);
          fields.wasmBytes = copy.buffer;
          transfer.push(copy.buffer);
        }
      } catch (error) {
        return Promise.reject(error);
      }
      initPending = true;
      return request("init", "project-gantt-init", fields, transfer).then(
        function (state) { return state; },
        function (error) { initPending = false; throw error; }
      );
    }
    function previewRequest(input) {
      if (disposed || faulted) return Promise.reject(faulted || fail("worker_unavailable"));
      if (!initialized) return Promise.reject(fail("worker_unavailable"));
      var view;
      try {
        view = bytesOf(input, codec.MAX_MESSAGE_BYTES, "too_large");
        if (view.length === 0) throw fail("malformed_encoding");
      } catch (error) {
        return Promise.reject(error);
      }
      var copy = new Uint8Array(view);
      return request("preview", "project-gantt-preview", {
        input: copy.buffer
      }, [copy.buffer]);
    }
    function previewDrag(task, proposedStartDay, proposedEndDay, previewOptions) {
      if (disposed || faulted) return Promise.reject(faulted || fail("worker_unavailable"));
      if (!initialized) return Promise.reject(fail("worker_unavailable"));
      var requestBytes;
      try {
        var calendar = (previewOptions && previewOptions.calendar) || null;
        var uid = previewOptions && previewOptions.uid !== undefined
          ? previewOptions.uid : undefined;
        requestBytes = codec.encodePreviewRequest(
          task, proposedStartDay, proposedEndDay, calendar, uid
        );
      } catch (error) {
        return Promise.reject(error);
      }
      return previewRequest(requestBytes);
    }
    function boundedBytes(input) {
      if (disposed || faulted) throw faulted || fail("worker_unavailable");
      if (!initialized) throw fail("worker_unavailable");
      var view = bytesOf(input, codec.MAX_MESSAGE_BYTES, "too_large");
      if (view.length === 0) throw fail("malformed_encoding");
      return view;
    }
    function renderRequest(input) {
      if (disposed || faulted) return Promise.reject(faulted || fail("worker_unavailable"));
      if (!renderCodec) {
        return Promise.reject(fail("worker_unavailable", "render codec unavailable"));
      }
      var view;
      try {
        view = boundedBytes(input);
      } catch (error) {
        return Promise.reject(error);
      }
      var copy = new Uint8Array(view);
      return request("render", "project-gantt-render", {
        input: copy.buffer
      }, [copy.buffer]);
    }
    function render(schedule, viewRequest) {
      if (disposed || faulted) return Promise.reject(faulted || fail("worker_unavailable"));
      if (!renderCodec) {
        return Promise.reject(fail("worker_unavailable", "render codec unavailable"));
      }
      var bytes;
      try {
        bytes = renderCodec.encodeRenderRequest(schedule, viewRequest || {});
      } catch (error) {
        return Promise.reject(error);
      }
      return renderRequest(bytes);
    }
    function dispose() {
      if (disposed) return;
      disposed = true;
      var error = fail("worker_unavailable");
      Object.keys(pending).forEach(function (key) { rejectEntry(key, error); });
      if (typeof worker.removeEventListener === "function") {
        worker.removeEventListener("message", onMessage);
        worker.removeEventListener("error", onWorkerError);
        worker.removeEventListener("messageerror", onMessageError);
      }
      if (config.terminateWorker && typeof worker.terminate === "function") {
        worker.terminate();
      }
    }
    return {
      init: init,
      previewRequest: previewRequest,
      previewDrag: previewDrag,
      renderRequest: renderRequest,
      render: render,
      dispose: dispose,
      isInitialized: function () { return initialized && !disposed && !faulted; },
      state: function () {
        return initialized ? { protocolVersion: protocolVersion } : null;
      }
    };
  }
  function createWorkerClient(workerUrl, options) {
    if (!validUrl(workerUrl)) throw fail("malformed_encoding");
    if (!root || typeof root.Worker !== "function") throw fail("worker_unavailable");
    var worker = new root.Worker(workerUrl);
    return createClient(worker, options);
  }
  return {
    MAX_WASM_BYTES: MAX_WASM_BYTES,
    DEFAULT_TIMEOUT_MS: DEFAULT_TIMEOUT_MS,
    MAX_TIMEOUT_MS: MAX_TIMEOUT_MS,
    createClient: createClient,
    createWorkerClient: createWorkerClient
  };
});
