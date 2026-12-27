"use strict";
/*
 * #4847 — slide group translation preview transport with worker fallback.
 *
 * The client only computes geometry previews; it never reports a saved edit.
 * Disabling the worker, a transport error, Escape/cancel or a late/stale
 * response preserves the user's input and falls back to local rules with
 * `saved:false`. Pointer coalescing keeps only the newest pending snapshot.
 * Revision-bound request ids discard late responses from earlier revisions.
 */
(function (root, factory) {
  "use strict";
  var host = typeof globalThis !== "undefined" ? globalThis : root;
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("./slides-group-move-rules.js"), host);
  } else {
    root.GBSlidesGroupMove = factory(root.GBSlidesGroupMoveRules, root);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (rules, root) {
  "use strict";
  var MAX_INPUT_CHARS = 65536;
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
      queued: null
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
  function fallback(client, record) {
    record.source = "fallback";
    record.output = rules && typeof rules.translateText === "function" ? rules.translateText(record.input) : "";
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
      requestId: "gm-" + client.sequence,
      revision: client.revision,
      input: text,
      output: "",
      source: "",
      done: false,
      saved: false,
      stale: false,
      cancelled: false,
      error: null,
      onDone: typeof onDone === "function" ? onDone : null
    };
    if (text.length === 0 || text.length > MAX_INPUT_CHARS) {
      record.done = true;
      record.error = "malformed-encoding";
      record.output = rules ? rules.encodeRefusal("malformed-encoding") : "";
      record.source = "fallback";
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
        type: "gb-group-move-translate",
        requestId: record.requestId,
        revision: record.revision,
        input: text
      });
    } catch (error) {
      delete client.pending[record.requestId];
      if (client.active === record) client.active = null;
      fallback(client, record);
      record.error = "worker-unavailable";
    }
    return record;
  }
  function receive(client, message) {
    if (!message || typeof message !== "object") return null;
    if (message.type !== "gb-group-move-response" && message.type !== "gb-group-move-error") {
      return null;
    }
    var record = client.pending[message.requestId];
    if (!record) return null;
    if (client.disabled || record.done || record.cancelled || record.source === "fallback") return null;
    if (record.revision !== client.revision || message.revision !== record.revision) {
      record.stale = true;
      delete client.pending[message.requestId];
      if (client.active === record) client.active = null;
      drain(client);
      return null;
    }
    delete client.pending[message.requestId];
    if (client.active === record) client.active = null;
    if (client.disabled ||
        message.type === "gb-group-move-error" ||
        typeof message.output !== "string" ||
        !message.output.length ||
        message.output.length > MAX_OUTPUT_CHARS) {
      fallback(client, record);
      record.error = message.code || "malformed-response";
      drain(client);
      return record;
    }
    record.source = "worker";
    record.output = message.output;
    record.done = true;
    record.saved = false;
    if (!client.queued) notify(record);
    drain(client);
    return record;
  }
  function drain(client) {
    if (!client.queued) return null;
    var next = client.queued;
    client.queued = null;
    return preview(client, next.input, next.revision, next.onDone);
  }
  function coalesce(client, input, revision, onDone) {
    var text = String(input || "");
    if (client.disabled || !client.worker) {
      return preview(client, text, revision, onDone);
    }
    if (client.active && !client.active.done && !client.active.cancelled) {
      client.queued = { input: text, revision: revision, onDone: onDone };
      return null;
    }
    return preview(client, text, revision, onDone);
  }
  function cancel(client, requestId) {
    var cancelled = 0;
    client.queued = null;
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
          client.worker.postMessage({ type: "gb-group-move-cancel", requestId: record.requestId });
        } catch (error) { /* worker already gone */ }
      }
    });
    if (!requestId || (client.active && client.active.requestId === requestId)) {
      client.active = null;
    }
    return cancelled;
  }
  function disable(client) {
    client.disabled = true;
    var queued = client.queued;
    client.queued = null;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (!record) return;
      fallback(client, record);
      record.error = "worker-disabled";
      delete client.pending[key];
    });
    client.active = null;
    if (queued) preview(client, queued.input, queued.revision, queued.onDone);
  }
  function reset(client, revision) {
    client.revision = typeof revision === "number" ? revision : client.revision;
    client.queued = null;
    Object.keys(client.pending).forEach(function (key) {
      var record = client.pending[key];
      if (record) record.stale = true;
      delete client.pending[key];
    });
  }
  function enhance(client) {
    client.preview = function (input, revision, onDone) { return preview(client, input, revision, onDone); };
    client.coalesce = function (input, revision, onDone) { return coalesce(client, input, revision, onDone); };
    client.receive = function (message) { return receive(client, message); };
    client.cancel = function (requestId) { return cancel(client, requestId); };
    client.disable = function () { disable(client); };
    client.reset = function (revision) { reset(client, revision); };
    return client;
  }
  return {
    createClient: function (options) {
      return enhance(createClient(options));
    },
    createWorker: function (options) {
      var config = Object.assign({ workerUrl: "/suite/slides/slides-group-move-worker.js" }, options || {});
      return enhance(createClient(config));
    },
    fallback: fallback,
    preview: preview,
    coalesce: coalesce,
    receive: receive,
    cancel: cancel,
    disable: disable,
    reset: reset
  };
});
