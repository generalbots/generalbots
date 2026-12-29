"use strict";
/*
 * #4838 — pivot cache preview transport with worker fallback.
 *
 * The client plans typed pivot cache items/records only. It never writes a
 * cell, never persists a pivot and never reports a saved edit: every record
 * carries saved:false, even if a worker message claims otherwise. Disabling
 * the worker, a worker error, a malformed/late response falls back to the
 * identical local Rust-mirror planner while preserving the user's typed
 * input. Revision-bound request IDs discard late responses; cancelling marks
 * pending results stale.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(typeof globalThis !== "undefined" ? globalThis : root,
      require("./pivot-cache-plan.js"));
  } else {
    root.GBSheetPivotClient = factory(root, root.GBSheetPivotPlan);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root, planner) {
  "use strict";
  function cloneRequest(request) {
    if (!planner) return JSON.parse(JSON.stringify(request == null ? {} : request));
    try {
      return planner.normalizeRequest(request);
    } catch (error) {
      return request;
    }
  }
  function clonePlan(plan) {
    if (plan === null || plan === undefined) return null;
    try {
      return JSON.parse(JSON.stringify(plan));
    } catch (error) {
      return null;
    }
  }
  function normalizeOutcome(kind, outcome) {
    if (!outcome || typeof outcome !== "object") throw new Error("malformed-response");
    if (outcome.ok === false) {
      if (typeof outcome.code !== "string" || !outcome.code) throw new Error("malformed-response");
      return {
        ok: false,
        code: outcome.code,
        detail: outcome.detail == null ? "" : String(outcome.detail)
      };
    }
    if (outcome.ok !== true) throw new Error("malformed-response");
    if (kind === "validate") return { ok: true };
    if (!outcome.plan || typeof outcome.plan !== "object") throw new Error("malformed-response");
    var checked = planner && typeof planner.validatePlan === "function"
      ? planner.validatePlan(outcome.plan) : { ok: true };
    if (!checked.ok) throw new Error("malformed-response");
    return { ok: true, plan: outcome.plan };
  }
  function localOutcome(kind, input) {
    if (!planner) {
      return { ok: false, code: "worker-unavailable", detail: "The pivot planner is unavailable" };
    }
    try {
      if (kind === "validate") {
        var checked = planner.validatePlan(input);
        return checked.ok ? { ok: true } : {
          ok: false, code: checked.code, detail: checked.detail || ""
        };
      }
      var result = planner.planPivot(input);
      return normalizeOutcome(kind, result);
    } catch (error) {
      return {
        ok: false,
        code: error && error.code ? error.code : "worker-unavailable",
        detail: error && error.message ? error.message : "The pivot planner is unavailable"
      };
    }
  }
  function notify(record) {
    if (record && typeof record.onDone === "function") {
      try { record.onDone(record); } catch (error) { /* preview listener is host-owned */ }
    }
  }
  function fallback(client, record, code) {
    record.source = "fallback";
    record.outcome = localOutcome(record.kind, record.input);
    record.plan = record.outcome && record.outcome.ok ? (record.outcome.plan || null) : null;
    record.done = true;
    record.saved = false;
    record.error = code || record.error || null;
    notify(record);
    return record;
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
  function begin(client, kind, request, input, revision, onDone) {
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var record = {
      requestId: "pv-" + client.sequence,
      kind: kind,
      revision: client.revision,
      input: input,
      request: request,
      outcome: null,
      plan: null,
      source: "",
      done: false,
      saved: false,
      stale: false,
      error: null,
      onDone: typeof onDone === "function" ? onDone : null
    };
    return send(client, record);
  }
  function send(client, record) {
    if (client.disabled || !client.worker) {
      fallback(client, record, "worker-disabled");
      return record;
    }
    client.pending[record.requestId] = record;
    try {
      if (record.kind === "validate") {
        client.worker.postMessage({
          type: "gb-pivot-cache-validate",
          requestId: record.requestId,
          revision: record.revision,
          plan: record.request
        });
      } else {
        client.worker.postMessage({
          type: "gb-pivot-cache-plan",
          requestId: record.requestId,
          revision: record.revision,
          request: record.input
        });
      }
    } catch (error) {
      delete client.pending[record.requestId];
      fallback(client, record, "worker-unavailable");
    }
    return record;
  }
  function plan(client, request, revision, onDone) {
    var input = cloneRequest(request);
    return begin(client, "plan", input, input, revision, onDone);
  }
  function validate(client, planToCheck, revision, onDone) {
    var input = clonePlan(planToCheck);
    return begin(client, "validate", input, input, revision, onDone);
  }
  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (typeof client.onInit === "function" &&
        (message.type === "gb-pivot-cache-init-ok" || message.type === "gb-pivot-cache-error") &&
        !client.pending[message.requestId]) {
      return client.onInit(message);
    }
    if (message.type !== "gb-pivot-cache-response" &&
        message.type !== "gb-pivot-cache-error") {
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
    if (client.disabled || message.type === "gb-pivot-cache-error") {
      fallback(client, record, message.code || "worker-unavailable");
      return record;
    }
    try {
      record.outcome = normalizeOutcome(record.kind, message.outcome);
    } catch (error) {
      fallback(client, record, "malformed-response");
      return record;
    }
    record.plan = record.outcome && record.outcome.ok ? (record.outcome.plan || null) : null;
    record.source = message.mode === "wasm" ? "wasm" : "worker";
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
      try { client.worker.postMessage({ type: "gb-pivot-cache-cancel", requestId: id }); }
      catch (error) { /* worker already gone */ }
    }
    return !!record;
  }
  function reset(client, revision) {
    client.revision = typeof revision === "number" ? revision : client.revision;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (record) record.stale = true;
      delete client.pending[key];
      if (client.worker) {
        try { client.worker.postMessage({ type: "gb-pivot-cache-cancel", requestId: key }); }
        catch (error) { /* worker already gone */ }
      }
    });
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
  function init(client, wasmUrl, wasmBytes) {
    if (!client.worker || client.disabled) return Promise.resolve("fallback");
    return new Promise(function (resolve) {
      var requestId = "pv-init-" + (client.sequence + 1);
      function finishInit(message) {
        delete client.onInit;
        var mode = message && message.mode === "wasm" ? "wasm" : "plan";
        client.wasmMode = mode;
        resolve(mode);
      }
      client.onInit = function (message) {
        if (!message || message.requestId !== requestId) return null;
        if (message.type === "gb-pivot-cache-error") client.disable();
        finishInit(message);
        return message;
      };
      try {
        client.worker.postMessage({
          type: "gb-pivot-cache-init",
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
    client.validate = function (planned, revision, onDone) {
      return validate(client, planned, revision, onDone);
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
      var config = Object.assign({ workerUrl: "/suite/sheet/js/pivot-cache-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    cloneRequest: cloneRequest,
    fallback: fallback,
    plan: plan,
    validate: validate,
    receive: receive
  };
});
