"use strict";
/*
 * #4836 — paste preview transport with worker fallback.
 *
 * The client plans a decode or paste preview only. It never writes a cell and
 * never reports a saved edit. Disabling the worker, an error or a late/stale
 * reply falls back to the identical local Rust-mirror plan while preserving
 * the user's proposed input and `saved:false`. Revision-bound request IDs
 * discard late responses; cancelling marks pending results stale.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(typeof globalThis !== "undefined" ? globalThis : root,
      require("./sheet-paste-plan.js"), require("./sheet-paste-codec.js"));
  } else {
    root.GBSheetPasteClient = factory(root, root.GBSheetPastePlan, root.GBSheetPasteCodec);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root, planApi, codec) {
  "use strict";
  function cloneRequest(request) {
    return JSON.parse(JSON.stringify(request == null ? {} : request));
  }
  function parseOutcome(kind, protocolText) {
    return kind === "decode"
      ? codec.decodeDecodeResponseText(protocolText)
      : codec.decodePlanResponseText(protocolText);
  }
  function notify(record) {
    if (record && typeof record.onDone === "function") {
      try { record.onDone(record); } catch (error) { /* preview listener is host-owned */ }
    }
  }
  function finish(record, protocolText, source, mode) {
    record.protocolText = protocolText;
    record.outcome = parseOutcome(record.kind, protocolText);
    record.ok = record.outcome && record.outcome.status === "ok";
    record.source = source;
    record.workerMode = mode || source;
    record.done = true;
    record.saved = false;
    notify(record);
    return record;
  }
  function fallback(client, record) {
    try {
      var protocolText = codec.processPasteText(record.requestText);
      if (protocolText == null) throw new Error("malformed-encoding");
      return finish(record, protocolText, "fallback", "plan");
    } catch (error) {
      record.done = true;
      record.saved = false;
      record.ok = false;
      record.source = "fallback";
      record.error = error && error.message ? error.message : "worker-unavailable";
      record.outcome = { status: "refused", code: "worker-unavailable", detail: record.error };
      notify(record);
      return record;
    }
  }

  function createClient(options) {
    var config = options || {};
    var client = {
      worker: config.worker || null,
      workerUrl: config.workerUrl || "",
      disabled: !!config.disabled || !config.worker,
      revision: config.revision || 0,
      sequence: 0,
      pending: Object.create(null),
      wasmMode: "unknown"
    };
    if (!client.worker && client.workerUrl && typeof root.Worker === "function" && !client.disabled) {
      try { client.worker = new root.Worker(client.workerUrl); } catch (error) { client.worker = null; }
      client.disabled = !client.worker;
    }
    if (client.worker && typeof client.worker.addEventListener === "function") {
      client.onMessage = function (event) {
        return client.receive(event && event.data !== undefined ? event.data : event);
      };
      client.onError = function () { client.disable(); };
      client.worker.addEventListener("message", client.onMessage);
      client.worker.addEventListener("error", client.onError);
    }
    return client;
  }

  function send(client, record) {
    if (client.disabled || !client.worker) {
      fallback(client, record);
      record.error = "worker-disabled";
      return record;
    }
    client.pending[record.requestId] = record;
    try {
      client.worker.postMessage({
        type: "gb-sheet-paste-eval",
        requestId: record.requestId,
        revision: record.revision,
        requestText: record.requestText
      });
    } catch (error) {
      delete client.pending[record.requestId];
      fallback(client, record);
      record.error = "worker-unavailable";
    }
    return record;
  }

  function begin(client, kind, request, requestText, input, revision, onDone) {
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var record = {
      requestId: "sp-" + client.sequence,
      kind: kind,
      revision: client.revision,
      input: input,
      request: request,
      requestText: requestText,
      protocolText: "",
      outcome: null,
      workerMode: "",
      source: "",
      done: false,
      ok: false,
      saved: false,
      stale: false,
      error: null,
      onDone: typeof onDone === "function" ? onDone : null
    };
    return send(client, record);
  }

  function plan(client, request, revision, onDone) {
    var normalized = planApi.buildPlanRequest(request);
    var requestText = codec.encodePlanRequest(normalized);
    return begin(client, "plan", normalized, requestText, cloneRequest(normalized), revision, onDone);
  }

  function decode(client, text, revision, onDone) {
    var input = text == null ? "" : String(text);
    var requestText = codec.encodeDecodeRequest(input);
    return begin(client, "decode", null, requestText, input, revision, onDone);
  }

  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (message.type === "gb-sheet-paste-init-ok") {
      client.wasmMode = message.mode === "wasm" ? "wasm" : "plan";
      return message;
    }
    if (message.type !== "gb-sheet-paste-response" &&
        message.type !== "gb-sheet-paste-error") {
      return null;
    }
    var record = client.pending[message.requestId];
    if (!record) return null;
    if (record.done || record.source === "fallback") return null;
    if (client.disabled || record.revision !== client.revision ||
        message.revision !== record.revision) {
      record.stale = true;
      delete client.pending[message.requestId];
      if (client.disabled) {
        var restored = Object.assign({}, record, { done: false, stale: false });
        fallback(client, restored);
        record.outcome = restored.outcome;
        record.protocolText = restored.protocolText;
        record.ok = restored.ok;
        record.done = true;
        record.source = restored.source;
        record.saved = false;
      }
      return null;
    }
    delete client.pending[message.requestId];
    if (message.type === "gb-sheet-paste-error") {
      fallback(client, record);
      record.error = message.code || "worker-unavailable";
      return record;
    }
    if (typeof message.protocolText !== "string" ||
        message.protocolText.length === 0 || message.protocolText.length > 2097152) {
      fallback(client, record);
      record.error = "malformed-response";
      return record;
    }
    try {
      return finish(record, message.protocolText,
        message.mode === "wasm" ? "wasm" : "worker",
        message.mode === "wasm" ? "wasm" : "plan");
    } catch (error) {
      fallback(client, record);
      record.error = "malformed-response";
      return record;
    }
  }

  function cancel(client, recordOrId) {
    var id = typeof recordOrId === "string" ? recordOrId : recordOrId && recordOrId.requestId;
    if (!id) return false;
    var record = client.pending[id];
    if (record) {
      record.stale = true;
      delete client.pending[id];
    }
    if (client.worker) {
      try { client.worker.postMessage({ type: "gb-sheet-paste-cancel", requestId: id }); }
      catch (error) { /* worker already gone */ }
    }
    return !!record;
  }

  function reset(client, revision) {
    client.revision = typeof revision === "number" ? revision : client.revision;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (record) {
        record.stale = true;
        if (client.worker) {
          try { client.worker.postMessage({ type: "gb-sheet-paste-cancel", requestId: key }); }
          catch (error) { /* worker already gone */ }
        }
      }
      delete client.pending[key];
    });
  }

  function disable(client) {
    client.disabled = true;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      delete client.pending[key];
      if (!record) return;
      fallback(client, record);
      record.error = "worker-disabled";
    });
  }

  function init(client, wasmUrl, wasmBytes) {
    if (!client.worker || client.disabled) return Promise.resolve("fallback");
    return new Promise(function (resolve) {
      var requestId = "sp-init-" + (client.sequence + 1);
      function finishInit(message) {
        if (client.onInit) client.onMessage = client.onInit;
        delete client.onInit;
        resolve(message && message.mode === "wasm" ? "wasm" : "plan");
      }
      client.onInit = function (event) {
        var message = event && event.data !== undefined ? event.data : event;
        if (!message || message.type !== "gb-sheet-paste-init-ok" &&
            message.type !== "gb-sheet-paste-error") return;
        if (message.requestId !== requestId) return;
        if (message.type === "gb-sheet-paste-error") client.disable();
        finishInit(message);
      };
      try {
        client.worker.postMessage({
          type: "gb-sheet-paste-init",
          requestId: requestId,
          wasmUrl: wasmUrl || "",
          wasmBytes: wasmBytes || null
        });
      } catch (error) {
        client.disable();
        resolve("fallback");
      }
    });
  }

  function enhance(client) {
    client.plan = function (request, revision, onDone) {
      return plan(client, request, revision, onDone);
    };
    client.decode = function (text, revision, onDone) {
      return decode(client, text, revision, onDone);
    };
    client.receive = function (message) { return receive(client, message); };
    client.cancel = function (recordOrId) { return cancel(client, recordOrId); };
    client.reset = function (revision) { reset(client, revision); };
    client.disable = function () { disable(client); };
    client.init = function (wasmUrl, wasmBytes) { return init(client, wasmUrl, wasmBytes); };
    return client;
  }

  return {
    createClient: function (options) { return enhance(createClient(options)); },
    createWorker: function (options) {
      var config = Object.assign({ workerUrl: "/suite/sheet/js/sheet-paste-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    fallback: fallback,
    plan: plan,
    decode: decode,
    receive: receive
  };
});
