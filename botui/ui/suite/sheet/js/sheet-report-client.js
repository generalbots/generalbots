"use strict";
/*
 * #4841 — report-schedule time preview transport with worker fallback.
 *
 * Requests are read-only previews: every record carries executed:false and
 * never creates a job or mutates a schedule. Disabling the worker, a worker
 * error or a late/stale response falls back to the identical local rules
 * planner while preserving the requested policy. Revision-bound request IDs
 * discard late responses.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(typeof globalThis !== "undefined" ? globalThis : root,
      require("./sheet-report-rules.js"));
  } else {
    root.GBSheetReportClient = factory(root, root.GBSheetReportRules);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root, rules) {
  "use strict";
  function clonePolicy(policy) {
    var source = policy || {};
    return JSON.parse(JSON.stringify({
      frequency: source.frequency == null ? "" : String(source.frequency),
      time_of_day: source.time_of_day != null ? String(source.time_of_day)
        : (source.timeOfDay != null ? String(source.timeOfDay) : ""),
      day_of_week: source.day_of_week != null ? source.day_of_week : source.dayOfWeek,
      day_of_month: source.day_of_month != null ? source.day_of_month : source.dayOfMonth,
      timezone: source.timezone != null ? String(source.timezone)
        : (source.timeZone != null ? String(source.timeZone) : "UTC"),
      skipped_policy: source.skipped_policy != null ? String(source.skipped_policy)
        : (source.skippedPolicy != null ? String(source.skippedPolicy) : "skip"),
      repeated_policy: source.repeated_policy != null ? String(source.repeated_policy)
        : (source.repeatedPolicy != null ? String(source.repeatedPolicy) : "first")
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
  function localOutcome(policy, nowMs) {
    var outcome = rules && typeof rules.previewOccurrence === "function"
      ? rules.previewOccurrence(policy, nowMs) : null;
    return outcome && typeof outcome.ok === "boolean" ? outcome : {
      ok: false, error: "worker-unavailable"
    };
  }
  function fallback(client, record, code) {
    record.source = "fallback";
    record.outcome = localOutcome(record.policy, record.nowMs);
    record.done = true;
    record.executed = false;
    record.error = code || record.error || null;
    notify(record);
    return record;
  }
  function preview(client, policy, nowMs, revision, onDone) {
    var input = clonePolicy(policy);
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var record = {
      requestId: "ssr-" + client.sequence,
      revision: client.revision,
      policy: input,
      nowMs: typeof nowMs === "number" ? nowMs : Date.now(),
      outcome: null,
      source: "",
      done: false,
      executed: false,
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
        type: "gb-sheet-report-preview",
        requestId: record.requestId,
        revision: record.revision,
        policy: input,
        nowMs: record.nowMs
      });
    } catch (error) {
      delete client.pending[record.requestId];
      fallback(client, record, "worker-unavailable");
    }
    return record;
  }
  function validOutcome(outcome) {
    if (!outcome || typeof outcome !== "object" || typeof outcome.ok !== "boolean") return false;
    if (!outcome.ok) return typeof outcome.error === "string";
    return typeof outcome.next_ms === "number" && isFinite(outcome.next_ms);
  }
  function normalizeOutcome(outcome) {
    if (outcome.ok === false) {
      return { ok: false, error: String(outcome.error || "invalid-policy") };
    }
    return {
      ok: true,
      next_ms: outcome.next_ms,
      next_local: String(outcome.next_local == null ? "" : outcome.next_local),
      timezone: String(outcome.timezone || "UTC"),
      skipped: Boolean(outcome.skipped),
      repeated: Boolean(outcome.repeated),
      skipped_policy: String(outcome.skipped_policy || "skip"),
      repeated_policy: String(outcome.repeated_policy || "first")
    };
  }
  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (typeof client.onInit === "function" &&
        (message.type === "gb-sheet-report-init-ok" || message.type === "gb-sheet-report-error")) {
      return client.onInit(message);
    }
    if (message.type !== "gb-sheet-report-response" &&
        message.type !== "gb-sheet-report-error") {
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
    if (message.type === "gb-sheet-report-error" || !validOutcome(message.outcome)) {
      fallback(client, record, message.code || "malformed-response");
      return record;
    }
    record.source = message.mode === "wasm" ? "wasm" : "worker";
    record.outcome = normalizeOutcome(message.outcome);
    record.done = true;
    record.executed = false;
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
      try { client.worker.postMessage({ type: "gb-sheet-report-cancel", requestId: id }); }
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
        try { client.worker.postMessage({ type: "gb-sheet-report-cancel", requestId: key }); }
        catch (error) { /* worker already gone */ }
      }
      delete client.pending[key];
    });
  }
  function init(client, wasmUrl, wasmBytes) {
    if (!client.worker || client.disabled) return Promise.resolve("fallback");
    return new Promise(function (resolve) {
      var requestId = "ssr-init-" + (client.sequence + 1);
      function finishInit(message) {
        delete client.onInit;
        if (message && message.mode === "wasm") client.wasmMode = "wasm";
        else client.wasmMode = "rules";
        resolve(message && message.mode === "wasm" ? "wasm" : "rules");
      }
      client.onInit = function (message) {
        if (!message || message.requestId !== requestId) return null;
        if (message.type === "gb-sheet-report-error") client.disable();
        finishInit(message);
        return message;
      };
      try {
        client.worker.postMessage({
          type: "gb-sheet-report-init",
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
    client.preview = function (policy, nowMs, revision, onDone) {
      return preview(client, policy, nowMs, revision, onDone);
    };
    client.previewOccurrence = function (policy, nowMs) {
      if (client.disabled || !client.worker) return localOutcome(clonePolicy(policy), nowMs);
      var done = null;
      preview(client, policy, nowMs, client.revision, function (record) { done = record; });
      return done && done.outcome ? done.outcome : localOutcome(clonePolicy(policy), nowMs);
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
      var config = Object.assign({ workerUrl: "/suite/sheet/js/sheet-report-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    clonePolicy: clonePolicy,
    fallback: fallback,
    preview: preview,
    receive: receive
  };
});
