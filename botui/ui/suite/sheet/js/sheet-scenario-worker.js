"use strict";
/*
 * #4840 — classic Web Worker for the shared Rust scenario planner.
 *
 * Messages:
 *   gb-sheet-scenario-init   -> gb-sheet-scenario-init-ok {mode:"wasm"|"rules"}
 *   gb-sheet-scenario-plan   -> gb-sheet-scenario-response {outcome, saved:false}
 *   gb-sheet-scenario-cancel -> no response
 * The worker loads the WASM build of the same Rust `stage_scenario` function
 * when available and otherwise falls back to the identical JS planner. A plan
 * is read-only: it never writes cells and always carries saved:false.
 */
(function (scope) {
  "use strict";
  var MAX_REQUEST_CHARS = 524288;
  if (typeof importScripts === "function") {
    try {
      importScripts("sheet-scenario-plan.js", "sheet-scenario-wasm.js");
    } catch (error) { /* planner/WASM helper unavailable */ }
  }
  var planner = scope.GBSheetScenarioPlan || null;
  var wasmApi = scope.GBSheetScenarioWasm || null;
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
      type: "gb-sheet-scenario-error",
      requestId: validRequestId(requestId) ? requestId : null,
      revision: typeof revision === "number" ? revision : null,
      code: /^[a-z0-9-]+$/.test(String(code)) ? String(code) : "worker-unavailable",
      saved: false
    });
  }
  function validExports(exports) {
    if (!exports || !exports.memory ||
        typeof exports.gb_sheet_scenario_eval !== "function" ||
        typeof exports.gb_sheet_scenario_alloc !== "function" ||
        typeof exports.gb_sheet_scenario_free !== "function") {
      return false;
    }
    return typeof exports.gb_sheet_scenario_protocol_version !== "function" ||
      exports.gb_sheet_scenario_protocol_version() === 1;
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
      return planner ? { mode: "rules" } : Promise.reject({ code: "worker-unavailable" });
    });
  }
  function normalizeOutcome(outcome) {
    if (!outcome || typeof outcome !== "object" || typeof outcome.ok !== "boolean") {
      throw { code: "malformed-response" };
    }
    if (outcome.ok) {
      var plan = outcome.plan || {};
      if (typeof plan.base_revision !== "string" || !Array.isArray(plan.changes)) {
        throw { code: "malformed-response" };
      }
      return {
        ok: true,
        plan: {
          base_revision: plan.base_revision,
          changes: plan.changes.map(function (change) {
            var item = change || {};
            return {
              sheet_id: String(item.sheet_id == null ? "" : item.sheet_id),
              address: String(item.address == null ? "" : item.address),
              before: String(item.before == null ? "" : item.before),
              after: String(item.after == null ? "" : item.after)
            };
          })
        }
      };
    }
    return {
      ok: false,
      code: String(outcome.code || "invalid-plan"),
      detail: String(outcome.detail || "")
    };
  }
  function planWithWasm(request) {
    if (!planner || !wasmApi || typeof planner.encodeRequest !== "function" ||
        typeof planner.decodeResponse !== "function" || typeof wasmApi.evaluate !== "function") {
      throw { code: "worker-unavailable" };
    }
    var input = planner.encodeRequest(request);
    if (input.length > MAX_REQUEST_CHARS) throw { code: "too-large" };
    return normalizeOutcome(planner.decodeResponse(wasmApi.evaluate(wasmExports, input)));
  }
  function handlePlan(message) {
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
    var request = message.request;
    if (!request || typeof request !== "object") {
      postError(requestId, "malformed-encoding", revision);
      return;
    }
    try {
      var outcome;
      var mode = "rules";
      if (wasmExports) {
        try {
          outcome = planWithWasm(request);
          mode = "wasm";
        } catch (wasmError) {
          wasmExports = null;
          if (!planner || typeof planner.stageScenario !== "function") throw wasmError;
        }
      }
      if (!outcome) {
        if (!planner || typeof planner.stageScenario !== "function") {
          throw { code: "worker-unavailable" };
        }
        outcome = normalizeOutcome(planner.stageScenario(request));
        mode = "rules";
      }
      if (cancelled[requestId]) { delete cancelled[requestId]; return; }
      post({
        type: "gb-sheet-scenario-response",
        requestId: requestId,
        revision: revision,
        outcome: outcome,
        mode: mode,
        saved: false
      });
    } catch (error) {
      postError(requestId, error && error.code ? error.code : "worker-unavailable", revision);
    }
  }
  scope.onmessage = function (event) {
    var message = event && event.data ? event.data : null;
    if (!message || typeof message !== "object") return;
    if (message.type === "gb-sheet-scenario-init") {
      initQueue = initWasm(message).then(function (result) {
        post({
          type: "gb-sheet-scenario-init-ok",
          requestId: validRequestId(message.requestId) ? message.requestId : null,
          protocolVersion: 1,
          mode: result.mode,
          saved: false
        });
      }).catch(function (error) {
        postError(message.requestId, error && error.code ? error.code : "worker-unavailable", null);
      }).then(function () { initQueue = null; });
    } else if (message.type === "gb-sheet-scenario-plan") {
      if (initQueue) initQueue.then(function () { handlePlan(message); });
      else handlePlan(message);
    } else if (message.type === "gb-sheet-scenario-cancel") {
      if (validRequestId(message.requestId)) cancelled[message.requestId] = true;
    } else {
      postError(message.requestId, "malformed-encoding", message.revision);
    }
  };
})(typeof self !== "undefined" ? self : this);
