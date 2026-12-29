"use strict";
/*
 * #4842 — chart binding preview transport with worker fallback.
 *
 * The client only computes previews for the chart editor; it never reports a
 * saved edit. Disabling the worker or receiving a late/stale/error response
 * falls back to the local rules with the user's input preserved and
 * `saved:false`. Revision-bound request IDs discard late responses.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("./slides-chart-binding-rules.js"), typeof globalThis !== "undefined" ? globalThis : this);
  } else {
    root.GBSlidesChartBinding = factory(root.GBSlidesChartBindingRules, root);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (rules, root) {
  "use strict";
  function createClient(options) {
    var config = options || {};
    var client = {
      worker: config.worker || null,
      workerUrl: config.workerUrl || "",
      disabled: !!config.disabled || (!config.worker && !(config.workerUrl && root && typeof root.Worker === "function")),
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
  function fallback(client, record) {
    record.source = "fallback";
    record.output = rules && typeof rules.planText === "function" ? rules.planText(record.input) : "";
    record.done = true;
    record.saved = false;
    notify(record);
    return record;
  }
  function preview(client, input, revision, onDone) {
    var text = String(input || "");
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var record = {
      requestId: "cb-" + client.sequence,
      revision: client.revision,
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
      fallback(client, record);
      record.error = "worker-disabled";
      return record;
    }
    client.pending[record.requestId] = record;
    try {
      client.worker.postMessage({
        type: "gb-chart-binding-plan",
        requestId: record.requestId,
        revision: record.revision,
        input: text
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
    if (message.type !== "gb-chart-binding-response" && message.type !== "gb-chart-binding-error") {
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
        message.type === "gb-chart-binding-error" ||
        typeof message.output !== "string" ||
        !message.output.length ||
        message.output.length > 262144) {
      fallback(client, record);
      record.error = message.code || "malformed-response";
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
    client.preview = function (input, revision, onDone) { return preview(client, input, revision, onDone); };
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
      var config = Object.assign({ workerUrl: "/suite/slides/slides-chart-binding-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    fallback: fallback,
    preview: preview,
    receive: receive
  };
});
