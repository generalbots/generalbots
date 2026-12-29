"use strict";
/*
 * #4841 — classic Web Worker for the shared report-schedule time rules.
 *
 * Messages:
 *   gb-sheet-report-init    -> gb-sheet-report-init-ok {mode:"wasm"|"rules"}
 *   gb-sheet-report-preview -> gb-sheet-report-response {outcome, executed:false}
 *   gb-sheet-report-cancel  -> no response
 * The worker loads the WASM build of the same Rust `preview_report_occurrence`
 * when available and otherwise falls back to the identical JS rules. A preview
 * is read-only: it never creates a job or mutates a schedule.
 */
(function (scope) {
  "use strict";
  var MAX_POLICY_CHARS = 16384;
  if (typeof importScripts === "function") {
    try {
      importScripts("sheet-report-rules.js", "sheet-report-wasm.js");
    } catch (error) { /* rules/WASM helper unavailable */ }
  }
  var rules = scope.GBSheetReportRules || null;
  var wasmApi = scope.GBSheetReportWasm || null;
  var wasmExports = null;
  var initQueue = null;
  var cancelled = Object.create(null);

  function post(message) {
    if (typeof scope.postMessage === "function") scope.postMessage(message);
  }
  function validRequestId(value) {
    return typeof value === "string" && value.length > 0 && value.length <= 128;
  }
  function postError(requestId, code, revision) {
    post({
      type: "gb-sheet-report-error",
      requestId: validRequestId(requestId) ? requestId : null,
      revision: typeof revision === "number" ? revision : null,
      code: /^[a-z0-9-]+$/.test(String(code)) ? String(code) : "worker-unavailable",
      executed: false
    });
  }
  function validExports(exports) {
    if (!exports || !exports.memory ||
        typeof exports.gb_sheet_report_preview !== "function" ||
        typeof exports.gb_sheet_report_alloc !== "function" ||
        typeof exports.gb_sheet_report_free !== "function") {
      return false;
    }
    return typeof exports.gb_sheet_report_protocol_version !== "function" ||
      exports.gb_sheet_report_protocol_version() === 1;
  }
  function initWasm(message) {
    if (!message.wasmUrl && !message.wasmBytes) return Promise.resolve({ mode: "rules" });
    var source = Promise.resolve(message.wasmBytes ? message.wasmBytes : null);
    if (!message.wasmBytes) {
      if (typeof scope.fetch !== "function") return Promise.resolve({ mode: "rules" });
      source = scope.fetch(message.wasmUrl).then(function (response) {
        if (!response || !response.ok) throw new Error("fetch");
        return response.arrayBuffer();
      }).then(function (buffer) { return new Uint8Array(buffer); });
    }
    return source.then(function (bytes) {
      if (wasmApi && typeof wasmApi.instantiate === "function") {
        return wasmApi.instantiate(bytes);
      }
      return WebAssembly.instantiate(bytes, {}).then(function (result) {
        var instance = result && result.instance ? result.instance : result;
        var exports = instance && instance.exports;
        if (!validExports(exports)) throw new Error("exports");
        return exports;
      });
    }).then(function (exports) {
      if (!validExports(exports)) throw new Error("exports");
      wasmExports = exports;
      return { mode: "wasm" };
    }).catch(function () {
      wasmExports = null;
      return rules ? { mode: "rules" } : Promise.reject({ code: "worker-unavailable" });
    });
  }
  function normalizeOutcome(outcome) {
    if (!outcome || typeof outcome !== "object" || typeof outcome.ok !== "boolean") {
      throw { code: "malformed-response" };
    }
    if (outcome.ok) {
      if (typeof outcome.next_ms !== "number" || !isFinite(outcome.next_ms)) {
        throw { code: "malformed-response" };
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
    return {
      ok: false,
      error: String(outcome.error || "invalid-policy")
    };
  }
  function previewWithWasm(policy, nowMs) {
    if (!rules || !wasmApi || typeof rules.encodeRequest !== "function" ||
        typeof rules.decodeResponse !== "function" || typeof wasmApi.evaluate !== "function") {
      throw { code: "worker-unavailable" };
    }
    var input = rules.encodeRequest(policy, nowMs);
    if (input.length > MAX_POLICY_CHARS) throw { code: "too-large" };
    return normalizeOutcome(rules.decodeResponse(wasmApi.evaluate(wasmExports, input)));
  }
  function handlePreview(message) {
    var requestId = message.requestId;
    var revision = message.revision;
    if (!validRequestId(requestId) || typeof revision !== "number" || revision < 0) {
      postError(requestId, "malformed-encoding", revision);
      return;
    }
    if (cancelled[requestId]) {
      delete cancelled[requestId];
      return;
    }
    var policy = message.policy;
    var nowMs = Number(message.nowMs);
    if (!policy || typeof policy !== "object" || !isFinite(nowMs)) {
      postError(requestId, "malformed-encoding", revision);
      return;
    }
    try {
      var outcome;
      var mode = "rules";
      if (wasmExports) {
        try {
          outcome = previewWithWasm(policy, nowMs);
          mode = "wasm";
        } catch (wasmError) {
          wasmExports = null;
          if (!rules || typeof rules.previewOccurrence !== "function") throw wasmError;
        }
      }
      if (!outcome) {
        if (!rules || typeof rules.previewOccurrence !== "function") {
          throw { code: "worker-unavailable" };
        }
        outcome = normalizeOutcome(rules.previewOccurrence(policy, nowMs));
        mode = "rules";
      }
      if (cancelled[requestId]) { delete cancelled[requestId]; return; }
      post({
        type: "gb-sheet-report-response",
        requestId: requestId,
        revision: revision,
        outcome: outcome,
        mode: mode,
        executed: false
      });
    } catch (error) {
      postError(requestId, error && error.code ? error.code : "worker-unavailable", revision);
    }
  }
  scope.onmessage = function (event) {
    var message = event && event.data ? event.data : null;
    if (!message || typeof message !== "object") return;
    if (message.type === "gb-sheet-report-init") {
      initQueue = initWasm(message).then(function (result) {
        post({
          type: "gb-sheet-report-init-ok",
          requestId: validRequestId(message.requestId) ? message.requestId : null,
          protocolVersion: 1,
          mode: result.mode,
          executed: false
        });
      }).catch(function (error) {
        postError(message.requestId, error && error.code ? error.code : "worker-unavailable", null);
      }).then(function () { initQueue = null; });
    } else if (message.type === "gb-sheet-report-preview") {
      if (initQueue) initQueue.then(function () { handlePreview(message); });
      else handlePreview(message);
    } else if (message.type === "gb-sheet-report-cancel") {
      if (validRequestId(message.requestId)) cancelled[message.requestId] = true;
    } else {
      postError(message.requestId, "malformed-encoding", message.revision);
    }
  };
})(typeof self !== "undefined" ? self : this);
