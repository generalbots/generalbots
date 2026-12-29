"use strict";
/*
 * #4833 — block-delta normalizer transport with worker fallback.
 *
 * The client normalizes pending block replacements through the shipped Docs
 * delta Worker (WASM when available, identical JS planner otherwise). Disabling
 * the worker, a late/stale response or a worker error falls back to the local
 * planner with the user's input preserved. A normalization is never a save:
 * every record carries saved:false and only an HTTP acknowledgement may clear
 * pending edits.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(typeof globalThis !== "undefined" ? globalThis : root,
      require("./docs-block-delta-plan.js"));
  } else {
    root.GBDocsBlockDeltaClient = factory(root, root.GBDocsBlockDeltaPlan);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root, planner) {
  "use strict";
  function createClient(options) {
    var config = options || {};
    var client = {
      worker: config.worker || null,
      workerUrl: config.workerUrl || "",
      wasmUrl: config.wasmUrl || "",
      disabled: !!config.disabled,
      revision: config.revision || 0,
      sequence: 0,
      pending: Object.create(null),
      pendingEdits: [],
      inFlight: []
    };
    if (!client.worker && client.workerUrl && root && typeof root.Worker === "function" && !client.disabled) {
      try { client.worker = new root.Worker(client.workerUrl); } catch (error) { client.worker = null; }
    }
    if (!client.worker) client.disabled = true;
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
  function notify(record) {
    if (record && typeof record.onDone === "function") {
      try { record.onDone(record); } catch (error) { /* host-owned listener */ }
    }
  }
  function localOutcome(request) {
    if (!planner || typeof planner.normalizeBlockDelta !== "function") {
      return { ok: false, code: "worker-unavailable", detail: "The block-delta planner is unavailable",
        delta: [], covered: [], rejected: [] };
    }
    return planner.normalizeBlockDelta(request);
  }
  function fallback(client, record, code) {
    record.source = "fallback";
    record.outcome = localOutcome(record.input);
    record.done = true;
    record.saved = false;
    record.error = code || record.error || null;
    notify(record);
    return record;
  }
  function normalize(client, request, revision, onDone) {
    var input = planner && typeof planner.normalizeBlockDelta === "function"
      ? JSON.parse(JSON.stringify(request || {})) : (request || {});
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var record = {
      requestId: "bd-" + client.sequence,
      revision: client.revision,
      input: input,
      outcome: null,
      source: "",
      done: false,
      saved: false,
      stale: false,
      error: null,
      onDone: typeof onDone === "function" ? onDone : null
    };
    if (client.disabled || !client.worker) {
      fallback(client, record, "worker-disabled");
      return record;
    }
    client.pending[record.requestId] = record;
    try {
      client.worker.postMessage({
        type: "gb-docs-block-delta-normalize",
        requestId: record.requestId,
        revision: record.revision,
        input: input
      });
    } catch (error) {
      delete client.pending[record.requestId];
      fallback(client, record, "worker-unavailable");
    }
    return record;
  }
  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (message.type !== "gb-docs-block-delta-response" &&
        message.type !== "gb-docs-block-delta-error") {
      return null;
    }
    var record = client.pending[message.requestId];
    if (!record) return null;
    if (client.disabled || record.done || record.source === "fallback") return null;
    if (record.revision !== client.revision || message.revision !== record.revision) {
      record.stale = true;
      delete client.pending[message.requestId];
      return null;
    }
    delete client.pending[message.requestId];
    if (client.disabled || message.type === "gb-docs-block-delta-error" || !validOutcome(message.outcome)) {
      fallback(client, record, message.code || "malformed-response");
      return record;
    }
    record.source = message.mode === "wasm" ? "wasm" : (message.mode === "rules" ? "rules" : "worker");
    record.outcome = message.outcome;
    record.done = true;
    record.saved = false;
    notify(record);
    return record;
  }
  function validOutcome(outcome) {
    if (!outcome || typeof outcome !== "object" || typeof outcome.ok !== "boolean") return false;
    if (!outcome.ok) return typeof outcome.code === "string";
    return Array.isArray(outcome.delta) && Array.isArray(outcome.covered) &&
      Array.isArray(outcome.rejected);
  }
  function disable(client) {
    client.disabled = true;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (!record) return;
      fallback(client, record, "worker-disabled");
      delete client.pending[key];
    });
  }
  function warm(client) {
    if (!client || client.disabled || !client.worker) return false;
    if (client.warmed) return true;
    if (typeof client.worker.postMessage !== "function") return false;
    client.warmed = true;
    try {
      client.worker.postMessage({
        type: "gb-docs-block-delta-init",
        requestId: "bd-warm-1",
        wasmUrl: client.wasmUrl || undefined,
        saved: false
      });
    } catch (error) {
      client.warmed = false;
      return false;
    }
    return true;
  }
  function reset(client, revision) {
    client.revision = typeof revision === "number" ? revision : client.revision;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (record) record.stale = true;
      delete client.pending[key];
    });
  }
  function enqueueEdit(client, edit) {
    var source = edit || {};
    var entry = {
      block_id: source.block_id == null ? "" : String(source.block_id),
      actor: source.actor == null ? "" : String(source.actor),
      base_version: Number(source.base_version),
      seq: Number(source.seq),
      html: source.html == null ? "" : String(source.html)
    };
    if (client.pendingEdits.length >= 1024) {
      // Bound the unsent queue by coalescing the oldest matching block first;
      // the editor model still holds every change for whole-body fallback.
      var index = client.pendingEdits.findIndex(function (item) {
        return item.block_id === entry.block_id && item.actor === entry.actor &&
          item.base_version === entry.base_version;
      });
      if (index < 0) return null;
      client.pendingEdits.splice(index, 1);
    }
    client.pendingEdits.push(entry);
    return entry;
  }
  function beginBatch(client) {
    var request = {
      actor: client.pendingEdits.length ? client.pendingEdits[0].actor : "",
      base_version: client.pendingEdits.length ? client.pendingEdits[0].base_version : 0,
      entries: client.pendingEdits.slice()
    };
    client.inFlight = client.pendingEdits.slice();
    client.pendingEdits = [];
    return request;
  }
  function acknowledge(client, blockId, seq) {
    if (planner && typeof planner.acknowledgeBlockDelta === "function") {
      var acks = Array.isArray(blockId) || (blockId && typeof blockId === "object")
        ? blockId : [{ block_id: blockId, seq: seq }];
      client.pendingEdits = planner.acknowledgeBlockDelta(client.pendingEdits, acks);
      client.inFlight = planner.acknowledgeBlockDelta(client.inFlight, acks);
    }
    return { unsent: client.pendingEdits.slice(), inFlight: client.inFlight.slice() };
  }
  function enhance(client) {
    client.normalize = function (request, revision, onDone) {
      return normalize(client, request, revision, onDone);
    };
    client.receive = function (message) { return receive(client, message); };
    client.disable = function () { disable(client); };
    client.reset = function (revision) { reset(client, revision); };
    client.enqueueEdit = function (edit) { return enqueueEdit(client, edit); };
    client.beginBatch = function () { return beginBatch(client); };
    client.acknowledge = function (blockId, seq) { return acknowledge(client, blockId, seq); };
    client.warm = function () { return warm(client); };
    client.warmed = false;
    return client;
  }
  return {
    createClient: function (options) {
      return enhance(createClient(options));
    },
    createWorker: function (options) {
      var config = Object.assign({
        workerUrl: "/suite/docs/docs-block-delta-worker.js",
        wasmUrl: "/suite/docs/docs-block-delta.wasm"
      }, options || {});
      var client = enhance(createClient(config));
      warm(client);
      return client;
    },
    normalize: normalize,
    receive: receive,
    disable: disable,
    fallback: fallback,
    warm: warm
  };
});
