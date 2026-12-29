"use strict";
/*
 * #4840 — scenario plan transport with worker fallback.
 *
 * The client requests a read-only change-set plan: every record carries
 * saved:false and never writes cells. Disabling the worker, a worker error or
 * a late/stale response falls back to the identical local planner while
 * preserving the user's proposed input. Revision-bound request IDs discard
 * late responses; a preview can never report a successful write on its own.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(typeof globalThis !== "undefined" ? globalThis : root,
      require("./sheet-scenario-plan.js"));
  } else {
    root.GBSheetScenarioClient = factory(root, root.GBSheetScenarioPlan);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root, planner) {
  "use strict";
  function cloneRequest(request) {
    var source = request || {};
    return JSON.parse(JSON.stringify({
      base_revision: source.base_revision == null ? "" : String(source.base_revision),
      snapshot_revision: source.snapshot_revision == null
        ? (source.base_revision == null ? "" : String(source.base_revision))
        : String(source.snapshot_revision),
      cells: Array.isArray(source.cells) ? source.cells : [],
      edits: Array.isArray(source.edits) ? source.edits : [],
      protected: Array.isArray(source.protected) ? source.protected : []
    }));
  }
  function notify(record) {
    if (record && typeof record.onDone === "function") {
      try { record.onDone(record); } catch (error) { /* preview listener is host-owned */ }
    }
  }
  function createClient(options) {
    var config = options || {};
    var client = {
      worker: config.worker || null,
      workerUrl: config.workerUrl || "",
      disabled: !!config.disabled,
      revision: config.revision || 0,
      sequence: 0,
      pending: Object.create(null),
      wasmMode: "unknown"
    };
    if (!client.worker && client.workerUrl && typeof root.Worker === "function" && !client.disabled) {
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
  function localOutcome(request) {
    var outcome = planner && typeof planner.stageScenario === "function"
      ? planner.stageScenario(request) : null;
    return outcome && typeof outcome.ok === "boolean" ? outcome : {
      ok: false, code: "worker-unavailable", detail: "The scenario planner is unavailable."
    };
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
  function plan(client, request, revision, onDone) {
    var input = cloneRequest(request);
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var record = {
      requestId: "ssc-" + client.sequence,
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
        type: "gb-sheet-scenario-plan",
        requestId: record.requestId,
        revision: record.revision,
        request: input
      });
    } catch (error) {
      delete client.pending[record.requestId];
      fallback(client, record, "worker-unavailable");
    }
    return record;
  }
  function validOutcome(outcome) {
    if (!outcome || typeof outcome !== "object" || typeof outcome.ok !== "boolean") return false;
    if (!outcome.ok) return typeof outcome.code === "string";
    return !!outcome.plan && typeof outcome.plan.base_revision === "string" &&
      Array.isArray(outcome.plan.changes);
  }
  function normalizeOutcome(outcome) {
    if (outcome.ok === false) {
      return {
        ok: false,
        code: String(outcome.code || "invalid-plan"),
        detail: String(outcome.detail || "")
      };
    }
    return {
      ok: true,
      plan: {
        base_revision: String(outcome.plan.base_revision == null ? "" : outcome.plan.base_revision),
        changes: outcome.plan.changes.map(function (change) {
          var item = change || {};
          return {
            sheet_id: String(item.sheet_id == null ? "" : item.sheet_id),
            address: String(item.address == null ? "" : item.address),
            before: String(item.before == null ? "" : item.before),
            after: String(item.after == null ? "" : item.after)
          };
        })
      }
    };
  }
  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (typeof client.onInit === "function" &&
        (message.type === "gb-sheet-scenario-init-ok" || message.type === "gb-sheet-scenario-error")) {
      return client.onInit(message);
    }
    if (message.type !== "gb-sheet-scenario-response" &&
        message.type !== "gb-sheet-scenario-error") {
      return null;
    }
    var record = client.pending[message.requestId];
    if (!record) return null;
    if (client.disabled || record.done || record.source === "fallback") {
      delete client.pending[message.requestId];
      return null;
    }
    if (record.revision !== client.revision || message.revision !== record.revision) {
      record.stale = true;
      delete client.pending[message.requestId];
      return null;
    }
    delete client.pending[message.requestId];
    if (message.type === "gb-sheet-scenario-error" ||
        !validOutcome(message.outcome)) {
      fallback(client, record, message.code || "malformed-response");
      return record;
    }
    record.source = message.mode === "wasm" ? "wasm" : "worker";
    record.outcome = normalizeOutcome(message.outcome);
    record.done = true;
    record.saved = false;
    notify(record);
    return record;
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
      try { client.worker.postMessage({ type: "gb-sheet-scenario-cancel", requestId: id }); }
      catch (error) { /* worker already gone */ }
    }
    return !!record;
  }
  function disable(client) {
    client.disabled = true;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      delete client.pending[key];
      if (!record) return;
      fallback(client, record, "worker-disabled");
    });
  }
  function reset(client, revision) {
    client.revision = typeof revision === "number" ? revision : client.revision;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (record) record.stale = true;
      if (client.worker) {
        try { client.worker.postMessage({ type: "gb-sheet-scenario-cancel", requestId: key }); }
        catch (error) { /* worker already gone */ }
      }
      delete client.pending[key];
    });
  }
  function init(client, wasmUrl, wasmBytes) {
    if (!client.worker || client.disabled) return Promise.resolve("fallback");
    return new Promise(function (resolve) {
      var requestId = "ssc-init-" + (client.sequence + 1);
      function finishInit(message) {
        delete client.onInit;
        if (message && message.mode === "wasm") client.wasmMode = "wasm";
        resolve(message && message.mode === "wasm" ? "wasm" : "rules");
      }
      client.onInit = function (message) {
        if (!message || message.requestId !== requestId) return null;
        if (message.type === "gb-sheet-scenario-error") client.disable();
        finishInit(message);
        return message;
      };
      try {
        client.worker.postMessage({
          type: "gb-sheet-scenario-init",
          requestId: requestId,
          wasmUrl: wasmUrl || "",
          wasmBytes: wasmBytes || null
        });
      } catch (error) {
        client.disable();
        delete client.onInit;
        resolve("fallback");
      }
    });
  }
  function enhance(client) {
    client.plan = function (request, revision, onDone) {
      return plan(client, request, revision, onDone);
    };
    client.receive = function (message) { return receive(client, message); };
    client.cancel = function (recordOrId) { return cancel(client, recordOrId); };
    client.disable = function () { disable(client); };
    client.reset = function (revision) { reset(client, revision); };
    client.init = function (wasmUrl, wasmBytes) { return init(client, wasmUrl, wasmBytes); };
    return client;
  }
  return {
    createClient: function (options) {
      return enhance(createClient(options));
    },
    createWorker: function (options) {
      var config = Object.assign({ workerUrl: "/suite/sheet/js/sheet-scenario-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    cloneRequest: cloneRequest,
    fallback: fallback,
    plan: plan,
    receive: receive
  };
});
