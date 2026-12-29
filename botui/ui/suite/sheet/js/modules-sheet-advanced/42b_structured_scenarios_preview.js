"use strict";
/*
 * #4840 — preview transport for saved scenario recalls.
 *
 * A recall is planned through the shipped scenario worker (WASM when loaded,
 * identical JS planner otherwise) before it is committed. The plan is
 * read-only: it carries the ordered proposed change set with saved:false and
 * never writes cells. Stale revision changes cancel pending plans, a disabled
 * worker falls back with the same proposed input, and a late worker response
 * cannot replace the current preview.
 */
(function () {
  const S = window.SheetStructured;
  const Shared = window.SheetStructuredScenariosShared;
  let client = null;
  let revision = 0;
  let lastRecord = null;
  let lastPlan = null;
  let initPromise = null;
  let versionWatched = false;

  function notifyVersionChanged() {
    if (typeof document === "undefined" || typeof document.dispatchEvent !== "function") return;
    try {
      document.dispatchEvent(new CustomEvent("gb-sheet-scenario-version-changed"));
    } catch (error) { /* older browsers without CustomEvent */ }
  }
  function watchVersion() {
    if (versionWatched || !window.SheetVersion) return;
    versionWatched = true;
    ["observe", "reset"].forEach(function (name) {
      const original = window.SheetVersion[name];
      if (typeof original !== "function") return;
      window.SheetVersion[name] = function (docId) {
        const before = window.SheetVersion.cursor(docId);
        const result = original.apply(this, arguments);
        const after = window.SheetVersion.cursor(docId);
        if (after !== before) {
          invalidate();
          notifyVersionChanged();
        }
        return result;
      };
    });
  }

  function worksheetInfo(entry) {
    const sheet = window.__LOADED_SHEET || null;
    const index = S.worksheetIndex ? S.worksheetIndex() : 0;
    const ws = sheet && sheet.worksheets ? sheet.worksheets[index] : null;
    const id = entry && entry.worksheetId
      ? String(entry.worksheetId)
      : (ws && (ws.id || ws.name) ? String(ws.id || ws.name)
        : (S.scopeInfo ? String(S.scopeInfo().worksheet) : "current"));
    return { id: id, index: index, ws: ws };
  }
  function sheetIdFor(entry) {
    return entry && entry.sheetId ? String(entry.sheetId) : S.sheetId();
  }
  function currentRevision(sheetId) {
    if (window.SheetVersion && typeof window.SheetVersion.cursor === "function") {
      return String(window.SheetVersion.cursor(sheetId));
    }
    return "0";
  }
  function cellStringFor(thing, ref) {
    const pos = S.parseRef(ref);
    if (!pos) return "";
    if (thing) {
      const data = S.cellData(pos.row, pos.col);
      if (data && (data.value != null || data.formula)) {
        return data.value != null && String(data.value) !== ""
          ? String(data.value) : String(data.formula || "");
      }
    }
    return "";
  }
  function lockedRefs(entry, ws, refs) {
    const protection = ws && ws.protection;
    const locked = [];
    if (!protection || protection.protected !== true) return locked;
    const listed = Array.isArray(protection.locked_cells) ? protection.locked_cells : [];
    refs.forEach(function (ref) {
      const pos = S.parseRef(ref);
      if (!pos) return;
      const key = pos.row + "," + pos.col;
      if (!listed.length || listed.indexOf(key) >= 0) {
        locked.push({ sheet_id: worksheetInfo(entry).id, address: ref });
      }
    });
    return locked;
  }
  function buildRequest(entry) {
    const sheetId = sheetIdFor(entry);
    const info = worksheetInfo(entry);
    const snapshotRevision = currentRevision(sheetId);
    const baseRevision = entry && entry.baseRevision != null
      ? String(entry.baseRevision) : snapshotRevision;
    const values = entry && Array.isArray(entry.values) ? entry.values : [];
    const refs = [];
    const edits = [];
    values.forEach(function (item) {
      if (!item) return;
      const pos = S.parseRef(item.ref);
      if (!pos) return;
      const ref = S.refOf(pos.row, pos.col);
      if (refs.indexOf(ref) < 0) refs.push(ref);
      edits.push({
        sheet_id: info.id,
        address: ref,
        value: item.value == null ? "" : String(item.value),
      });
    });
    const cells = refs.map(function (ref) {
      return { sheet_id: info.id, address: ref, value: cellStringFor(true, ref) };
    });
    return {
      base_revision: baseRevision,
      snapshot_revision: snapshotRevision,
      cells: cells,
      edits: edits,
      protected: lockedRefs(entry, info.ws, refs),
    };
  }
  function ensureClient() {
    watchVersion();
    if (client) return client;
    if (!window.GBSheetScenarioClient || typeof window.GBSheetScenarioClient.createWorker !== "function") {
      return null;
    }
    const meta = typeof document !== "undefined" && document.querySelector
      ? document.querySelector('meta[name="gb-sheet-scenario-wasm-url"]') : null;
    const wasmUrl = window.GB_SHEET_SCENARIO_WASM_URL || (meta ? meta.content : "");
    const workerUrl = window.GBSheetScenarioWorkerUrl || "/suite/sheet/js/sheet-scenario-worker.js";
    client = window.GBSheetScenarioClient.createWorker({ workerUrl: workerUrl, revision: revision });
    if (client.worker && wasmUrl && typeof client.init === "function") {
      try {
        initPromise = client.init(wasmUrl).catch(function () { return "fallback"; });
      } catch (error) { initPromise = null; }
    }
    return client;
  }
  function cancelPending() {
    if (client && lastRecord && typeof client.cancel === "function") client.cancel(lastRecord);
    if (client && typeof client.reset === "function") client.reset(revision);
  }
  function preview(entry, options) {
    const active = ensureClient();
    const request = buildRequest(entry);
    revision += 1;
    cancelPending();
    if (!active) {
      lastPlan = null;
      lastRecord = null;
      if (options && typeof options.onDone === "function") options.onDone(null);
      return null;
    }
    const seq = revision;
    lastRecord = active.plan(request, seq, function (record) {
      if (seq !== revision) return;
      lastPlan = record && record.outcome ? record.outcome : null;
      if (options && typeof options.onDone === "function") options.onDone(record);
    });
    return lastRecord;
  }
  function invalidate() {
    revision += 1;
    cancelPending();
    lastRecord = null;
    lastPlan = null;
  }
  function disableWorker() {
    if (client && typeof client.disable === "function") client.disable();
  }
  function describe(record) {
    const outcome = record && record.outcome ? record.outcome : lastPlan;
    if (!outcome) return "";
    if (!outcome.ok) {
      return S.t("sheet-structured-scenario-preview-refused", "Preview refused: {reason}", {
        reason: outcome.detail || outcome.code || "",
      });
    }
    const changes = outcome.plan && Array.isArray(outcome.plan.changes)
      ? outcome.plan.changes : [];
    if (!changes.length) {
      return S.t("sheet-structured-scenario-preview-unchanged", "Preview: no cells will change.");
    }
    const parts = changes.map(function (change) {
      return change.address + ": " + (change.before === "" ? "∅" : change.before) +
        " → " + (change.after === "" ? "∅" : change.after);
    });
    return S.t("sheet-structured-scenario-preview-ready", "Preview: {count} cell(s) will change — {changes}", {
      count: String(changes.length),
      changes: parts.join(", "),
    });
  }
  window.SheetStructuredScenariosPreview = {
    buildRequest: buildRequest,
    preview: preview,
    invalidate: invalidate,
    describe: describe,
    currentRevision: currentRevision,
    client: function () { return ensureClient(); },
    init: function () { return initPromise; },
    last: function () { return lastRecord; },
    lastPlan: function () { return lastPlan; },
    disableWorker: disableWorker,
  };
  if (typeof window !== "undefined" && typeof window.Worker === "function" &&
      window.GBSheetScenarioClient) {
    try { ensureClient(); } catch (error) { /* the preview retries lazily */ }
  }
})();
