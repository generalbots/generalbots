"use strict";
/*
 * #4853 — browser analytics summarizer transport with worker fallback.
 *
 * Only sanitized aggregate counts and stable slide IDs are posted to the
 * worker. No session/event IDs, actor IDs, emails, tokens or IP addresses are
 * included. Summarizing is a preview only: it never saves or records a view.
 * Disabling the worker or receiving a late/stale/error reply falls back to the
 * local rules while preserving the newest permitted result.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("./slides-analytics-rules.js"), typeof globalThis !== "undefined" ? globalThis : this);
  } else {
    root.GBSlidesAnalyticsClient = factory(root.GBSlidesAnalyticsRules, root);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (rules, root) {
  "use strict";
  var NATIVE_CUTOFF_BYTES = 512;

  function nowMs() {
    if (root && root.performance && typeof root.performance.now === "function") {
      return root.performance.now();
    }
    return Date.now();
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
      latest: null,
      cutoffBytes: NATIVE_CUTOFF_BYTES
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
      try { record.onDone(record); } catch (error) { /* listener is host-owned */ }
    }
  }
  function fallback(client, record) {
    record.source = "fallback";
    try {
      record.output = record.error ?
        "refused\t" + record.error + "\n" : rules.summarizeText(record.input);
    } catch (error) {
      record.output = "refused\tmalformed-encoding\n";
    }
    record.summary = rules.outcomeFromText(record.output);
    record.outputBytes = record.output.length;
    record.transferBytes = record.inputBytes + record.outputBytes;
    record.durationMs = Math.max(0, nowMs() - record.startedAt);
    record.done = true;
    record.preview = true;
    record.recorded = false;
    record.saved = false;
    if (record.revision === client.revision) client.latest = record;
    notify(record);
    return record;
  }
  function sanitize(input) {
    if (rules && typeof rules.sanitizeAggregate === "function") {
      return rules.sanitizeAggregate(input);
    }
    return input;
  }
  function summarize(client, input, revision, onDone) {
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var clean = null;
    var encoded = "";
    var encodeError = "";
    try {
      clean = sanitize(input);
      encoded = rules.encodeRequest(clean);
    } catch (error) {
      encodeError = error && error.code ? error.code : "malformed-encoding";
    }
    var record = {
      requestId: "sa-counts-" + client.sequence,
      revision: client.revision,
      input: encoded,
      payload: clean,
      output: "",
      summary: null,
      source: "",
      done: false,
      preview: true,
      recorded: false,
      saved: false,
      stale: false,
      error: encodeError || null,
      inputBytes: encoded.length,
      outputBytes: 0,
      transferBytes: encoded.length,
      durationMs: 0,
      startedAt: nowMs(),
      onDone: typeof onDone === "function" ? onDone : null
    };
    if (encodeError || client.disabled || !client.worker ||
        encoded.length <= client.cutoffBytes) {
      if (encodeError) record.input = "";
      fallback(client, record);
      record.mode = "native";
      if (encodeError) record.error = encodeError;
      return record;
    }
    client.pending[record.requestId] = record;
    try {
      client.worker.postMessage({
        type: "gb-slide-counts-summarize",
        requestId: record.requestId,
        revision: record.revision,
        payload: clean,
        input: encoded,
        preview: true,
        recorded: false,
        saved: false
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
    if (message.type !== "gb-slide-counts-response" && message.type !== "gb-slide-counts-error") {
      return null;
    }
    var record = client.pending[message.requestId];
    if (!record) return null;
    if (client.disabled || record.done) return null;
    if (record.revision !== client.revision || message.revision !== record.revision) {
      record.stale = true;
      delete client.pending[message.requestId];
      return null;
    }
    delete client.pending[message.requestId];
    if (client.disabled ||
        message.type === "gb-slide-counts-error" ||
        typeof message.output !== "string" ||
        !message.output.length ||
        message.output.length > 262144) {
      fallback(client, record);
      record.error = message.code || "malformed-response";
      return record;
    }
    record.source = "worker";
    record.mode = message.mode || "wasm";
    record.output = message.output;
    record.summary = rules.outcomeFromText(message.output);
    record.outputBytes = message.output.length;
    record.transferBytes = record.inputBytes + record.outputBytes;
    record.durationMs = Math.max(0, nowMs() - record.startedAt);
    record.done = true;
    record.preview = true;
    record.recorded = false;
    record.saved = false;
    client.latest = record;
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
    client.summarize = function (input, revision, onDone) {
      return summarize(client, input, revision, onDone);
    };
    client.receive = function (message) { return receive(client, message); };
    client.disable = function () { disable(client); };
    client.reset = function (revision) { reset(client, revision); };
    client.shouldUseWorker = function (input) {
      try { return rules.encodeRequest(sanitize(input)).length > client.cutoffBytes; }
      catch (error) { return false; }
    };
    return client;
  }
  return {
    CUTOFF_BYTES: NATIVE_CUTOFF_BYTES,
    createClient: function (options) {
      return enhance(createClient(options));
    },
    createWorker: function (options) {
      var config = Object.assign({ workerUrl: "/suite/slides/slides-analytics-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    fallback: fallback,
    summarize: summarize,
    receive: receive
  };
});
