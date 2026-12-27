"use strict";
/*
 * #4834 — validation preflight transport with worker fallback.
 *
 * The client only reports per-cell feedback before a write; it never writes a
 * cell and never reports a saved edit. Disabling the worker, a late/stale
 * response or a worker error falls back to the identical local rules while
 * preserving the user's proposed input and `saved:false`. Revision-bound
 * request IDs discard late responses.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(typeof globalThis !== "undefined" ? globalThis : root,
      require("./sheet-validation-rules.js"));
  } else {
    root.GBSheetValidationClient = factory(root, root.GBSheetValidationRules);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root, rules) {
  "use strict";
  function cloneBatch(batch) {
    return (Array.isArray(batch) ? batch : []).map(function (item) {
      var entry = item || {};
      return {
        address: entry.address == null ? "" : String(entry.address),
        value: entry.value == null ? "" : String(entry.value),
        rule: entry.rule || null,
        allow_blank: entry.allow_blank === true
      };
    });
  }
  function createClient(options) {
    var config = options || {};
    var client = {
      worker: config.worker || null,
      workerUrl: config.workerUrl || "",
      disabled: !!config.disabled || !config.worker,
      revision: config.revision || 0,
      sequence: 0,
      pending: Object.create(null)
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
  function notify(record) {
    if (record && typeof record.onDone === "function") {
      try { record.onDone(record); } catch (error) { /* preflight listener is host-owned */ }
    }
  }
  function fallback(client, record) {
    record.source = "fallback";
    record.results = rules && typeof rules.evaluateBatch === "function"
      ? rules.evaluateBatch(record.input) : [];
    record.done = true;
    record.saved = false;
    record.ok = record.results.every(function (item) { return item.status !== "rejected"; });
    notify(record);
    return record;
  }
  function preview(client, batch, revision, onDone) {
    var input = cloneBatch(batch);
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var record = {
      requestId: "sv-" + client.sequence,
      revision: client.revision,
      input: input,
      results: [],
      source: "",
      done: false,
      saved: false,
      stale: false,
      error: null,
      onDone: typeof onDone === "function" ? onDone : null
    };
    if (!input.length) {
      record.done = true;
      record.source = "local";
      record.ok = true;
      return record;
    }
    if (client.disabled || !client.worker) {
      fallback(client, record);
      record.error = "worker-disabled";
      return record;
    }
    client.pending[record.requestId] = record;
    try {
      client.worker.postMessage({
        type: "gb-sheet-validation-evaluate",
        requestId: record.requestId,
        revision: record.revision,
        batch: input
      });
    } catch (error) {
      delete client.pending[record.requestId];
      fallback(client, record);
      record.error = "worker-unavailable";
    }
    return record;
  }
  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (message.type !== "gb-sheet-validation-response" &&
        message.type !== "gb-sheet-validation-error") {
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
    if (client.disabled ||
        message.type === "gb-sheet-validation-error" ||
        !Array.isArray(message.results) ||
        message.results.length !== record.input.length ||
        message.results.length > 10000 ||
        message.results.some(function (item) {
          return !item || (item.status !== "accepted" &&
            item.status !== "rejected" && item.status !== "unresolved");
        })) {
      fallback(client, record);
      record.error = message.code || "malformed-response";
      return record;
    }
    record.source = message.mode === "wasm" ? "wasm" : "worker";
    record.results = message.results;
    record.done = true;
    record.saved = false;
    record.ok = record.results.every(function (item) { return item.status !== "rejected"; });
    notify(record);
    return record;
  }
  function disable(client) {
    client.disabled = true;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (!record) return;
      fallback(client, record);
      record.error = "worker-disabled";
      delete client.pending[key];
    });
  }
  function reset(client, revision) {
    client.revision = typeof revision === "number" ? revision : client.revision;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (record) record.stale = true;
      delete client.pending[key];
    });
  }
  function enhance(client) {
    client.preview = function (batch, revision, onDone) {
      return preview(client, batch, revision, onDone);
    };
    client.receive = function (message) { return receive(client, message); };
    client.disable = function () { disable(client); };
    client.reset = function (revision) { reset(client, revision); };
    return client;
  }
  return {
    createClient: function (options) {
      return enhance(createClient(options));
    },
    createWorker: function (options) {
      var config = Object.assign({ workerUrl: "/suite/sheet/js/sheet-validation-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    fallback: fallback,
    preview: preview,
    receive: receive
  };
});
