"use strict";
/*
 * #4835 — row-sort plan transport with worker fallback.
 *
 * The client requests a preview plan and never writes cells: every record has
 * saved:false. Disabling the worker, a late/stale response or a worker error
 * falls back to the same local planner while preserving the user's input.
 * Revision-bound request IDs discard late responses; a preview can never
 * report a successful write on its own.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(typeof globalThis !== "undefined" ? globalThis : root,
      require("./sheet-sort-plan.js"));
  } else {
    root.GBSheetSortClient = factory(root, root.GBSheetSortPlan);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root, planner) {
  "use strict";
  function cloneRequest(request) {
    var source = request || {};
    return {
      sheet_id: source.sheet_id == null ? "" : String(source.sheet_id),
      sheet_name: source.sheet_name == null ? "" : String(source.sheet_name),
      start_row: Number(source.start_row),
      start_col: Number(source.start_col),
      end_row: Number(source.end_row),
      end_col: Number(source.end_col),
      sort_col: Number(source.sort_col),
      ascending: source.ascending === true,
      mode: source.mode === "follow" || source.mode === "follow-records" ? "follow" : "address",
      rows: (Array.isArray(source.rows) ? source.rows : []).map(function (row) {
        return {
          row: Number(row && row.row),
          typed_number: row && row.typed_number != null ? Number(row.typed_number) : null,
          text: row && row.text != null ? String(row.text) : ""
        };
      }),
      formulas: (Array.isArray(source.formulas) ? source.formulas : []).map(function (cell) {
        return {
          sheet: cell && cell.sheet != null ? String(cell.sheet) : "",
          row: Number(cell && cell.row),
          col: Number(cell && cell.col),
          formula: cell && cell.formula != null ? String(cell.formula) : ""
        };
      })
    };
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
      try { record.onDone(record); } catch (error) { /* preview listener is host-owned */ }
    }
  }
  function localOutcome(request) {
    var outcome = planner && typeof planner.planRowSort === "function"
      ? planner.planRowSort(request) : null;
    return outcome && typeof outcome.ok === "boolean" ? outcome : {
      ok: false, code: "worker-unavailable", detail: "The sort planner is unavailable"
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
      requestId: "ss-" + client.sequence,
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
        type: "gb-sheet-sort-plan",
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
    return !!outcome.plan && Array.isArray(outcome.plan.permutation) &&
      Array.isArray(outcome.plan.edits);
  }
  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (message.type !== "gb-sheet-sort-response" &&
        message.type !== "gb-sheet-sort-error") {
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
    if (client.disabled || message.type === "gb-sheet-sort-error" ||
        !validOutcome(message.outcome)) {
      fallback(client, record, message.code || "malformed-response");
      return record;
    }
    record.source = message.mode === "wasm" ? "wasm" : "worker";
    record.outcome = {
      ok: message.outcome.ok === true,
      plan: message.outcome.plan || null,
      code: message.outcome.code,
      detail: message.outcome.detail
    };
    if (record.outcome.ok === false) {
      record.outcome = {
        ok: false,
        code: String(message.outcome.code || "invalid-range"),
        detail: String(message.outcome.detail || "")
      };
    } else {
      record.outcome = { ok: true, plan: message.outcome.plan };
    }
    record.done = true;
    record.saved = false;
    notify(record);
    return record;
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
  function reset(client, revision) {
    client.revision = typeof revision === "number" ? revision : client.revision;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (record) record.stale = true;
      delete client.pending[key];
    });
  }
  function enhance(client) {
    client.plan = function (request, revision, onDone) {
      return plan(client, request, revision, onDone);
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
      var config = Object.assign({ workerUrl: "/suite/sheet/js/sheet-sort-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    cloneRequest: cloneRequest,
    fallback: fallback,
    plan: plan,
    receive: receive
  };
});
