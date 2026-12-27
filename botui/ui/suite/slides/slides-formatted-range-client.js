"use strict";
/*
 * #4845 — formatted-range worker transport with local rules fallback.
 *
 * The client only plans/previews the styled split across two adjacent runs;
 * it never reports a saved edit. Disabling the worker or receiving a
 * late/stale/error response falls back to the local rules with the user's
 * request preserved and `saved:false`. Revision-bound request IDs discard
 * late responses.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(
      typeof globalThis !== "undefined" ? globalThis : this,
      require("./slides-formatted-range-rules.js")
    );
  } else {
    root.GBSlidesFormattedRange = factory(root, root.GBSlidesFormattedRangeRules);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root, rules) {
  "use strict";
  function clone(value) {
    return JSON.parse(JSON.stringify(value || {}));
  }
  function createClient(options) {
    var config = options || {};
    var client = {
      worker: config.worker || null,
      workerUrl: config.workerUrl || "",
      disabled: !!config.disabled,
      revision: config.revision || 0,
      sequence: 0,
      pending: Object.create(null)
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
  function notify(record) {
    if (record && typeof record.onDone === "function") {
      try { record.onDone(record); } catch (error) { /* preview listener is host-owned */ }
    }
  }
  function applyOutcome(record, outcome) {
    if (outcome && outcome.status === "ok" && outcome.result) {
      record.outcome = outcome;
      record.ok = true;
      record.fragments = outcome.result.fragments || [];
      record.combinedText = outcome.result.combined_text || "";
      record.refusal = null;
    } else {
      record.outcome = { status: "refused", refusal: outcome && outcome.refusal ? outcome.refusal : { code: "invalid-encoding" } };
      record.ok = false;
      record.fragments = [];
      record.combinedText = "";
      record.refusal = record.outcome.refusal.code;
    }
    record.saved = false;
  }
  function fallback(client, record, errorCode) {
    record.source = "fallback";
    if (errorCode) record.error = errorCode;
    if (rules && typeof rules.replaceFormattedRange === "function") {
      applyOutcome(record, rules.replaceFormattedRange(record.request));
    } else {
      record.ok = false;
      record.refusal = "worker-unavailable";
      record.saved = false;
    }
    record.done = true;
    notify(record);
    return record;
  }
  function preview(client, request, revision, onDone) {
    var source = clone(request);
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.sequence += 1;
    var record = {
      requestId: "fr-" + client.sequence,
      revision: client.revision,
      request: source,
      input: "",
      source: "",
      done: false,
      saved: false,
      ok: false,
      fragments: [],
      combinedText: "",
      refusal: null,
      stale: false,
      error: null,
      outcome: null,
      onDone: typeof onDone === "function" ? onDone : null
    };
    try {
      record.input = rules && typeof rules.encodeRequest === "function"
        ? rules.encodeRequest(source) : "";
    } catch (error) {
      record.input = "";
      record.done = true;
      record.ok = false;
      record.refusal = error && error.code ? error.code : "invalid-encoding";
      record.source = "rules";
      record.saved = false;
      notify(record);
      return record;
    }
    if (client.disabled || !client.worker) {
      fallback(client, record, "worker-disabled");
      return record;
    }
    client.pending[record.requestId] = record;
    try {
      client.worker.postMessage({
        type: "gb-formatted-range-plan",
        requestId: record.requestId,
        revision: record.revision,
        input: record.input
      });
    } catch (error) {
      delete client.pending[record.requestId];
      fallback(client, record, "worker-unavailable");
    }
    return record;
  }
  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (message.type !== "gb-formatted-range-response" &&
        message.type !== "gb-formatted-range-error") {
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
    if (message.type === "gb-formatted-range-error" || typeof message.output !== "string" ||
        !message.output.length || message.output.length > 2097152) {
      fallback(client, record, message.code || "malformed-response");
      return record;
    }
    var decoded;
    try {
      decoded = rules.decodeResult(message.output);
    } catch (error) {
      fallback(client, record, error && error.code ? error.code : "malformed-response");
      return record;
    }
    applyOutcome(record, decoded.ok
      ? { status: "ok", result: { fragments: decoded.fragments, combined_text: decoded.combined_text } }
      : { status: "refused", refusal: { code: decoded.code } });
    record.source = "worker";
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
    client.preview = function (request, revision, onDone) {
      return preview(client, request, revision, onDone);
    };
    client.receive = function (message) { return receive(client, message); };
    client.disable = function () { return disable(client); };
    client.reset = function (revision) { return reset(client, revision); };
    return client;
  }
  return {
    createClient: function (options) {
      return enhance(createClient(options));
    },
    createWorker: function (options) {
      var config = Object.assign({ workerUrl: "/suite/slides/slides-formatted-range-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    fallback: fallback,
    preview: preview,
    receive: receive
  };
});
