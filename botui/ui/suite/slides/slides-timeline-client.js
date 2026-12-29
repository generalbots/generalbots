"use strict";
/*
 * #4849 — slide timeline transport with worker fallback.
 *
 * The client computes deterministic timelines only; it never writes a deck.
 * Disabling the worker, a transport error, a refusal or a late/stale response
 * preserves the user's input and always carries `saved:false`.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("./slides-timeline-rules.js"), typeof globalThis !== "undefined" ? globalThis : this);
  } else {
    root.GBSlidesTimelineClient = factory(root.GBSlidesTimelineRules, root);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (rules, root) {
  "use strict";
  var MAX_INPUT_CHARS = 262144;
  var MAX_OUTPUT_CHARS = 262144;

  function createClient(options) {
    var config = options || {};
    var hasWorkerUrl = typeof config.workerUrl === "string" && config.workerUrl.length > 0;
    var client = {
      worker: config.worker || null,
      workerUrl: config.workerUrl || "",
      disabled: !!config.disabled || (!config.worker && !hasWorkerUrl),
      revision: config.revision || 0,
      sequence: 0,
      pending: Object.create(null),
      active: null,
      latest: null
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
      try { record.onDone(record); } catch (error) { /* preview listener is host-owned */ }
    }
  }
  function outputFor(input, errorCode) {
    if (errorCode) return "refused\t" + errorCode + "\n";
    try {
      return rules && typeof rules.planText === "function" ? rules.planText(input) : "refused\tworker-unavailable\n";
    } catch (error) {
      return "refused\tmalformed-encoding\n";
    }
  }
  function fallback(client, record, code) {
    record.source = "fallback";
    record.output = outputFor(record.input, code || "");
    record.plan = rules && rules.parseOutput ? rules.parseOutput(record.output) : null;
    record.done = true;
    record.preview = true;
    record.saved = false;
    if (record.revision === client.revision) client.latest = record;
    notify(record);
    return record;
  }
  function preview(client, input, revision, onDone) {
    var text = "";
    var encodeError = "";
    try {
      text = typeof input === "string" ? input : rules.encodeInput(input);
      if (!text || text.length > MAX_INPUT_CHARS) throw { code: "too-large" };
    } catch (error) {
      encodeError = error && error.code ? error.code : "malformed-encoding";
      text = "";
    }
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var record = {
      requestId: "tl-" + client.sequence,
      revision: client.revision,
      input: text,
      output: "",
      plan: null,
      source: "",
      done: false,
      preview: true,
      saved: false,
      stale: false,
      cancelled: false,
      error: null,
      onDone: typeof onDone === "function" ? onDone : null
    };
    if (encodeError) {
      record.input = typeof input === "string" ? input.slice(0, MAX_INPUT_CHARS) : "";
      fallback(client, record, encodeError);
      record.error = encodeError;
      return record;
    }
    if (client.disabled || !client.worker) {
      fallback(client, record);
      record.error = "worker-disabled";
      return record;
    }
    client.pending[record.requestId] = record;
    client.active = record;
    try {
      client.worker.postMessage({
        type: "gb-timeline-plan",
        requestId: record.requestId,
        revision: record.revision,
        input: text
      });
    } catch (error) {
      delete client.pending[record.requestId];
      if (client.active === record) client.active = null;
      fallback(client, record, "worker-unavailable");
      record.error = "worker-unavailable";
    }
    return record;
  }
  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (message.type !== "gb-timeline-response" && message.type !== "gb-timeline-error") {
      return null;
    }
    var record = client.pending[message.requestId];
    if (!record) return null;
    if (client.disabled || record.done || record.cancelled || record.source === "fallback") return null;
    if (record.revision !== client.revision || message.revision !== record.revision) {
      record.stale = true;
      delete client.pending[message.requestId];
      if (client.active === record) client.active = null;
      return null;
    }
    delete client.pending[message.requestId];
    if (client.active === record) client.active = null;
    if (client.disabled ||
        message.type === "gb-timeline-error" ||
        typeof message.output !== "string" ||
        !message.output.length ||
        message.output.length > MAX_OUTPUT_CHARS) {
      fallback(client, record, message.code || "malformed-response");
      record.error = message.code || "malformed-response";
      return record;
    }
    record.source = "worker";
    record.output = message.output;
    record.plan = rules.parseOutput(message.output);
    record.mode = message.mode || "wasm";
    record.done = true;
    record.preview = true;
    record.saved = false;
    if (record.revision === client.revision) client.latest = record;
    notify(record);
    return record;
  }
  function cancel(client, requestId) {
    var cancelled = 0;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (!record) return;
      if (requestId && record.requestId !== requestId) return;
      record.cancelled = true;
      record.done = true;
      record.saved = false;
      record.stale = true;
      cancelled += 1;
      delete client.pending[key];
      if (client.worker && typeof client.worker.postMessage === "function") {
        try {
          client.worker.postMessage({ type: "gb-timeline-cancel", requestId: record.requestId });
        } catch (error) { /* worker already gone */ }
      }
    });
    if (!requestId || (client.active && client.active.requestId === requestId)) client.active = null;
    return cancelled;
  }
  function disable(client) {
    client.disabled = true;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (!record) return;
      delete client.pending[key];
      fallback(client, record);
      record.error = "worker-disabled";
    });
    client.active = null;
  }
  function reset(client, revision, keepPending) {
    if (typeof revision === "number") client.revision = revision;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (record) record.stale = true;
      if (!keepPending) delete client.pending[key];
    });
    if (!keepPending) client.active = null;
  }
  function enhance(client) {
    client.preview = function (input, revision, onDone) { return preview(client, input, revision, onDone); };
    client.plan = function (input, revision, onDone) { return preview(client, input, revision, onDone); };
    client.receive = function (message) { return receive(client, message); };
    client.cancel = function (requestId) { return cancel(client, requestId); };
    client.disable = function () { return disable(client); };
    client.reset = function (revision, keepPending) { return reset(client, revision, keepPending); };
    return client;
  }
  return {
    createClient: function (options) { return enhance(createClient(options)); },
    createWorker: function (options) {
      var config = Object.assign({ workerUrl: "/suite/slides/slides-timeline-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    fallback: fallback, preview: preview, receive: receive,
    cancel: cancel, disable: disable, reset: reset
  };
});
