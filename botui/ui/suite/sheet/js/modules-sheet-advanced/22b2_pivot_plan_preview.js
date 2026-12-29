"use strict";
/*
 * #4838 — pivot preview planner bridge.
 *
 * Builds a bounded request from the COMPLETE loaded source range (never a
 * partial viewport) and sends it through the shipped pivot worker (WASM when
 * available, identical JS mirror otherwise). If the range exceeds the worker
 * budget, preview defers cache planning to the service instead of silently
 * grouping a partial view. Records are preview-only and always save nothing.
 */
(function () {
  "use strict";
  var MAX_PLAN_ROWS = 5000;
  var MAX_PLAN_CELLS = 25000;
  var TIMEOUT_MS = 3000;
  var client = null;
  var revision = 0;
  var sequence = 0;
  var lastRecord = null;
  var pending = null;

  function planner() {
    return window.GBSheetPivotPlan || null;
  }
  function fieldsApi() {
    return window.SheetPivotFields || null;
  }
  function valueFromCell(cell) {
    var api = planner();
    if (api && typeof api.valueFromCell === "function") return api.valueFromCell(cell);
    if (cell === null || cell === undefined) return { kind: "blank" };
    if (cell.value === undefined || cell.value === null) return { kind: "blank" };
    return { kind: "text", value: String(cell.value) };
  }
  function sheetCell(ws, row, col) {
    var F = fieldsApi();
    if (F && typeof F.cell === "function") return F.cell(ws, row, col);
    return ws && ws.data ? ws.data[row + "," + col] || null : null;
  }
  function buildRequest(ws, bounds) {
    if (!ws || !bounds || typeof bounds !== "object") return null;
    var r1 = Number(bounds.r1), c1 = Number(bounds.c1);
    var r2 = Number(bounds.r2), c2 = Number(bounds.c2);
    if (!isFinite(r1) || !isFinite(c1) || !isFinite(r2) || !isFinite(c2)) return null;
    if (r1 < 0 || c1 < 0 || r2 < r1 || c2 < c1) return null;
    var columns = c2 - c1 + 1;
    var dataRows = Math.max(0, r2 - r1);
    if (columns < 1 || dataRows > MAX_PLAN_ROWS || columns * dataRows > MAX_PLAN_CELLS) return null;
    var api = planner();
    if (api && columns > api.MAX_COLUMNS) return null;
    var rows = [];
    for (var r = r1 + 1; r <= r2; r += 1) {
      var row = [];
      for (var c = c1; c <= c2; c += 1) row.push(valueFromCell(sheetCell(ws, r, c)));
      rows.push(row);
    }
    return { columns: columns, rows: rows };
  }
  function ensureClient() {
    if (client) return client;
    var api = window.GBSheetPivotClient;
    if (!api || typeof api.createWorker !== "function") return null;
    var options = { workerUrl: "/suite/sheet/js/pivot-cache-worker.js" };
    if (typeof document !== "undefined" && typeof document.querySelector === "function") {
      var meta = document.querySelector('meta[name="gb-pivot-cache-wasm-url"]');
      if (meta && meta.content) options.wasmUrl = meta.content;
    }
    if (!options.wasmUrl && window.GB_SHEET_PIVOT_WASM_URL) {
      options.wasmUrl = window.GB_SHEET_PIVOT_WASM_URL;
    }
    client = api.createWorker(options);
    if (client.worker && options.wasmUrl && typeof client.init === "function") {
      try {
        client.init(options.wasmUrl).catch(function () { /* JS fallback remains active */ });
      } catch (error) { /* worker initialization falls back to JS planner */ }
    }
    return client;
  }
  function serviceRecord(input, reason) {
    sequence += 1;
    return {
      requestId: "pv-service-" + sequence,
      revision: revision,
      input: input || null,
      outcome: null,
      plan: null,
      source: "service",
      deferred: true,
      done: true,
      saved: false,
      stale: false,
      error: reason || "worker-budget"
    };
  }
  function localRecord(input, revisionValue, error) {
    var api = planner();
    var outcome;
    if (api && typeof api.planPivot === "function") {
      outcome = api.planPivot(input);
    } else {
      outcome = { ok: false, code: "worker-unavailable", detail: "The pivot planner is unavailable" };
    }
    sequence += 1;
    return {
      requestId: "pv-local-" + sequence,
      revision: revisionValue,
      input: input,
      outcome: outcome,
      plan: outcome && outcome.ok ? outcome.plan : null,
      source: "fallback",
      deferred: false,
      done: true,
      saved: false,
      stale: false,
      error: error || null
    };
  }
  function requestWithinBudget(request) {
    var api = planner();
    if (!api || typeof api.encodePlanRequest !== "function") return true;
    try {
      return api.encodePlanRequest(request).length <= api.MAX_INPUT_CHARS;
    } catch (error) {
      return false;
    }
  }
  function rowMapFor(request) {
    if (!request || !Array.isArray(request.rows)) return null;
    var map = [], recordIndex = 0;
    request.rows.forEach(function (row) {
      var blank = !row || !row.length;
      if (!blank) {
        blank = true;
        for (var i = 0; i < row.length; i += 1) {
          var cell = row[i];
          if (!cell || cell.kind !== "blank") { blank = false; break; }
        }
      }
      if (blank) map.push(null);
      else { map.push(recordIndex); recordIndex += 1; }
    });
    return map;
  }
  function attachRowMap(record, request) {
    if (!record || !request) return record;
    var map = rowMapFor(request);
    if (!map) return record;
    var plan = record.plan || (record.outcome && record.outcome.ok ? record.outcome.plan : null);
    if (plan && typeof plan === "object") plan.recordByRow = map;
    return record;
  }
  function abortPending(reason) {
    if (!pending) return;
    var item = pending;
    pending = null;
    if (item.timer !== null) clearTimeout(item.timer);
    if (client && item.record && typeof client.cancel === "function") {
      try { client.cancel(item.record); } catch (error) { /* worker already gone */ }
    }
    if (item.record) {
      item.record.stale = true;
      item.record.saved = false;
      item.record.error = reason || "cancelled";
    }
    item.resolve(item.record || null);
  }
  function finishRecord(record, resolve, request) {
    attachRowMap(record, request);
    lastRecord = record;
    if (record) record.saved = false;
    resolve(record);
    return record;
  }
  function preview(ws, bounds, requestedRevision, onDone) {
    if (typeof requestedRevision === "number" && isFinite(requestedRevision)) {
      revision = requestedRevision;
    } else {
      revision += 1;
    }
    abortPending("superseded");
    var request = buildRequest(ws, bounds);
    if (!request || !requestWithinBudget(request)) {
      var deferredRecord = serviceRecord(request, "worker-budget");
      lastRecord = deferredRecord;
      if (typeof onDone === "function") {
        try { onDone(deferredRecord); } catch (error) { /* preview listener is host-owned */ }
      }
      return Promise.resolve(deferredRecord);
    }
    var active = ensureClient();
    if (!active) {
      var local = attachRowMap(localRecord(request, revision, "worker-unavailable"), request);
      lastRecord = local;
      if (typeof onDone === "function") {
        try { onDone(local); } catch (error) { /* preview listener is host-owned */ }
      }
      return Promise.resolve(local);
    }
    return new Promise(function (resolve) {
      var settled = false;
      var timer = null;
      function done(record) {
        if (settled) return;
        settled = true;
        if (timer !== null) clearTimeout(timer);
        if (pending && pending.record === record) pending = null;
        finishRecord(record, resolve, request);
        if (typeof onDone === "function") {
          try { onDone(record); } catch (error) { /* preview listener is host-owned */ }
        }
      }
      var record = active.plan(request, revision, function (finished) { done(finished); });
      if (!record) {
        done(serviceRecord(request, "worker-unavailable"));
        return;
      }
      if (record.done) {
        done(record);
        return;
      }
      pending = { record: record, resolve: resolve, timer: null };
      if (typeof setTimeout === "function") {
        timer = setTimeout(function () {
          if (settled || record.done) return;
          active.disable();
          if (!record.done) {
            record.stale = true;
            record.error = record.error || "worker-timeout";
          }
          if (!settled) done(record);
        }, TIMEOUT_MS);
        if (pending && pending.record === record) pending.timer = timer;
      }
    });
  }
  function validate(planned, requestedRevision, onDone) {
    if (typeof requestedRevision === "number" && isFinite(requestedRevision)) {
      revision = requestedRevision;
    } else {
      revision += 1;
    }
    var active = ensureClient();
    if (!active) {
      var api = planner();
      var outcome = api && typeof api.validatePlan === "function"
        ? api.validatePlan(planned)
        : { ok: false, code: "worker-unavailable", detail: "The pivot planner is unavailable" };
      var local = {
        requestId: "pv-local-validate-" + (++sequence),
        kind: "validate",
        revision: revision,
        input: planned,
        outcome: outcome.ok ? { ok: true } : {
          ok: false, code: outcome.code, detail: outcome.detail || ""
        },
        source: "fallback",
        done: true,
        saved: false,
        stale: false,
        error: null
      };
      if (typeof onDone === "function") {
        try { onDone(local); } catch (error) { /* preview listener is host-owned */ }
      }
      return Promise.resolve(local);
    }
    return new Promise(function (resolve) {
      var settled = false;
      var timer = null;
      function done(record) {
        if (settled) return;
        settled = true;
        if (timer !== null) clearTimeout(timer);
        resolve(record);
        if (typeof onDone === "function") {
          try { onDone(record); } catch (error) { /* preview listener is host-owned */ }
        }
      }
      var record = active.validate(planned, revision, function (finished) { done(finished); });
      if (!record || record.done) {
        done(record || {
          requestId: "pv-service-validate", kind: "validate", revision: revision,
          input: planned, outcome: { ok: false, code: "worker-unavailable", detail: "" },
          source: "fallback", done: true, saved: false, stale: false, error: "worker-unavailable"
        });
        return;
      }
      if (typeof setTimeout === "function") {
        timer = setTimeout(function () {
          if (settled || record.done) return;
          active.disable();
          if (!record.done) done(record);
        }, TIMEOUT_MS);
      }
    });
  }
  function disableWorker() {
    var active = client || ensureClient();
    if (active) active.disable();
  }
  function reset(nextRevision) {
    abortPending("reset");
    if (typeof nextRevision === "number" && isFinite(nextRevision)) revision = nextRevision;
    else revision += 1;
    if (client) client.reset(revision);
  }
  function cancel(recordOrId) {
    if (!client) return false;
    return client.cancel(recordOrId);
  }

  function cancelState(state) {
    abortPending("cancelled");
    if (state && state.planRecord && client && typeof client.cancel === "function") {
      try { client.cancel(state.planRecord); } catch (error) { /* worker already gone */ }
    }
    if (state) { state.planRecord = null; state.cachePlan = null; state.planSource = ""; }
  }
  function run(ws, bounds, seq, token, state) {
    cancelState(state);
    if (typeof preview !== "function") return Promise.resolve(null);
    var request;
    try {
      request = preview(ws, bounds, seq);
    } catch (error) {
      return Promise.resolve(null);
    }
    return Promise.resolve(request).then(function (record) {
      var latest = !state || (seq === state.previewSeq && !(token && token.cancelled));
      if (!latest) {
        if (record && client && typeof client.cancel === "function") {
          try { client.cancel(record); } catch (error) { /* ignore */ }
        }
        return null;
      }
      if (!record) return null;
      record.saved = false;
      state.planRecord = record;
      state.planSource = record.source || "fallback";
      state.cachePlan = record.plan || (record.outcome && record.outcome.ok ? record.outcome.plan || null : null) || null;
      return record;
    }, function () { return null; });
  }
  function mark(modal, state) {
    var box = modal && modal.querySelector ? modal.querySelector("#pivot-result") : null;
    if (!box || !box.setAttribute) return;
    var record = state && state.planRecord ? state.planRecord : null;
    box.setAttribute("data-pivot-plan-source", state && state.planSource ? state.planSource : "none");
    box.setAttribute("data-pivot-plan-applied", state && state.cachePlan ? "true" : "false");
    box.setAttribute("data-pivot-plan-saved", "false");
    box.setAttribute("data-pivot-plan-request", record && record.requestId ? record.requestId : "");
  }

  window.SheetPivotPlanPreview = {
    buildRequest: buildRequest,
    preview: preview,
    validate: validate,
    run: run,
    cancel: cancelState,
    mark: mark,
    lastRecord: function () { return lastRecord; },
    client: function () { return ensureClient(); },
    disableWorker: disableWorker,
    reset: reset,
    maxRows: MAX_PLAN_ROWS,
    maxCells: MAX_PLAN_CELLS,
    timeoutMs: TIMEOUT_MS
  };
})();
