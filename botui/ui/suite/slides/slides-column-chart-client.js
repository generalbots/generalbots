"use strict";
/*
 * #4843 — column chart preview transport with worker fallback.
 *
 * The client computes a column chart preview for the editor and snaps its
 * frame bounds/cell bindings before the server persists anything. Disabling
 * the worker or receiving a late/stale/error response falls back to the local
 * rules with the user's input preserved and `saved:false`. Revision-bound
 * request IDs discard outdated results; a preview never reports a save.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("./slides-column-chart-rules.js"));
  } else {
    root.GBSlidesColumnChart = factory(root.GBSlidesColumnChartRules);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (rules) {
  "use strict";
  var host = typeof globalThis !== "undefined" ? globalThis : {};
  function createClient(options) {
    var config = options || {};
    var initialWorker = config.worker || null;
    var client = {
      worker: initialWorker,
      workerUrl: config.workerUrl || "",
      disabled: !!config.disabled || !initialWorker,
      revision: config.revision || 0,
      sequence: 0,
      pending: Object.create(null)
    };
    if (!client.worker && client.workerUrl && !config.disabled &&
        typeof host.Worker === "function") {
      try { client.worker = new host.Worker(client.workerUrl); } catch (error) { client.worker = null; }
    }
    client.disabled = !!config.disabled || !client.worker;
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
  function fallback(client, record, error) {
    record.source = "fallback";
    record.error = error || record.error || null;
    record.output = rules && typeof rules.planText === "function" ? rules.planText(record.input) : "";
    record.done = true;
    record.saved = false;
    notify(record);
    return record;
  }
  function plan(client, input, revision, onDone, elementId) {
    var text = String(input || "");
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var record = {
      requestId: "cc-" + client.sequence,
      revision: client.revision,
      elementId: typeof elementId === "string" ? elementId : "",
      input: text,
      output: "",
      source: "",
      done: false,
      saved: false,
      stale: false,
      error: null,
      onDone: typeof onDone === "function" ? onDone : null
    };
    if (client.disabled || !client.worker) {
      return fallback(client, record, "worker-disabled");
    }
    client.pending[record.requestId] = record;
    try {
      client.worker.postMessage({
        type: "gb-column-chart-plan",
        requestId: record.requestId,
        revision: record.revision,
        elementId: record.elementId,
        input: text
      });
    } catch (error) {
      delete client.pending[record.requestId];
      fallback(client, record, "worker-unavailable");
    }
    return record;
  }
  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (message.type !== "gb-column-chart-response" && message.type !== "gb-column-chart-error") {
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
        message.type === "gb-column-chart-error" ||
        typeof message.output !== "string" ||
        !message.output.length ||
        message.output.length > 524288) {
      var reason = client.disabled
        ? "worker-disabled"
        : (message.type === "gb-column-chart-error" ? message.code : "malformed-response");
      fallback(client, record, reason || "malformed-response");
      return record;
    }
    record.source = "worker";
    record.output = message.output;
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
    client.preview = function (input, revision, onDone, elementId) {
      return plan(client, input, revision, onDone, elementId);
    };
    client.plan = client.preview;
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
      var config = Object.assign({ workerUrl: "/suite/slides/slides-column-chart-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    fallback: fallback,
    preview: plan,
    receive: receive
  };
});
