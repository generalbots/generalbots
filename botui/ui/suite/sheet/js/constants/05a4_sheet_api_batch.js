"use strict";

/*
 * #4840 — SheetAPI batch cell writer. Lives in its own file so
 * 05_sheet_api.js stays under the 450-line guideline while sharing the same
 * workbook write tracker, cookie transport and version cursor.
 */
(function () {
  var D = window.SheetDefaults;
  var parseCellRef = D.parseCellRef;

  function ctxOf(ctx) {
    if (ctx && typeof ctx === "object" && (ctx.sheetId || ctx.windowId || ctx.host || ctx.body)) return ctx;
    return D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
  }
  function sheetIdFor(ctx) {
    if (ctx && ctx.sheetId) return ctx.sheetId;
    if (ctx && typeof ctx.id === "string" && Array.isArray(ctx.worksheets)) return ctx.id;
    var inst = ctxOf(ctx);
    if (inst) {
      if (inst.loadedSheet && inst.loadedSheet.id) return inst.loadedSheet.id;
      if (inst.sheetId) return inst.sheetId;
    }
    return D.currentSheetId(ctx || inst);
  }
  function wsIndexFor(ctx) {
    if (ctx && typeof ctx.worksheetIndex === "number") return ctx.worksheetIndex;
    var inst = ctxOf(ctx);
    if (inst && typeof inst.worksheetIndex === "number") return inst.worksheetIndex;
    return D.WORKSHEET_INDEX;
  }
  function acknowledged(result) {
    return !!result && (result.success === true || result.ok === true);
  }
  function track(id, request) {
    var writes = D.pendingWrites || (D.pendingWrites = new Map());
    var revisions = D.dirtyRevisions || (D.dirtyRevisions = new Map());
    var pending = writes.get(id) || new Set();
    writes.set(id, pending);
    pending.add(request);
    function done() {
      pending.delete(request);
      if (!pending.size) writes.delete(id);
    }
    request.then(function (result) {
      if (acknowledged(result)) revisions.set(id, (revisions.get(id) || 0) + 1);
      done();
    }, done);
    return request;
  }
  function post(url, body) {
    var options = {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    };
    return window.GBSession && window.GBSession.fetch
      ? window.GBSession.fetch(url, options) : fetch(url, options);
  }
  function cellInput(value) {
    var text = value == null ? "" : String(value);
    if (text.charAt(0) === "'") {
      return { value: text.slice(1), text: true, formula: null };
    }
    if (text.charAt(0) === "=") {
      return { value: text, text: false, formula: text };
    }
    return { value: text, text: false, formula: null };
  }
  function failureOut(body) {
    var out = { ok: false, success: false };
    if (!body || typeof body !== "object") return out;
    ["error", "code", "reason", "worksheet", "address", "worksheet_index", "row", "col", "advisory", "unresolved", "violations"].forEach(function (key) {
      if (body[key] !== undefined) out[key] = body[key];
    });
    if (body.code === "sheet_write_stale" && body.conflict) {
      out.stale = true;
      out.conflict = body.conflict;
    }
    return out;
  }

  if (D.SheetAPI) {
    D.SheetAPI.updateCells = function (cells, ctx) {
      const list = Array.isArray(cells) ? cells : [];
      if (!list.length) return Promise.resolve({ ok: true, success: true, changed: 0, total: 0 });
      const sheetId = sheetIdFor(ctx);
      const wsIndex = wsIndexFor(ctx);
      const payload = [];
      const keys = [];
      for (const cell of list) {
        const p = parseCellRef(cell && cell.ref);
        if (!p) return Promise.resolve({ ok: false, success: false, error: "invalid cell reference" });
        const input = cellInput(cell.value);
        const item = { row: p.row, col: p.col, value: input.value };
        if (input.formula) item.formula = input.formula;
        if (input.text) item.text = true;
        payload.push(item);
        keys.push(p.row + "," + p.col);
      }
      const body = { sheet_id: sheetId, worksheet_index: wsIndex, cells: payload };
      if (window.SheetVersion && window.SheetVersion.hasCursor(sheetId)) {
        body.since = window.SheetVersion.cursor(sheetId);
      }
      return track(sheetId, post("/api/sheet/cells/batch", body).then(function (r) {
        if (r.ok) return r.json();
        return r.json().then(failureOut).catch(function () { return { ok: false, success: false }; });
      }).then(function (out) {
        if (window.SheetRecalcWarning && typeof window.SheetRecalcWarning.report === "function") {
          window.SheetRecalcWarning.report(out);
        }
        if (window.SheetVersion && out && typeof out.seq === "number") {
          window.SheetVersion.observe(sheetId, out.seq);
          keys.forEach(function (key) { window.SheetVersion.markApplied(sheetId, key, out.seq); });
        }
        if (acknowledged(out)) D.notifyChartDataChanged?.(sheetId);
        return out;
      }).catch(function () {
        if (window.GBUndoEngine && typeof window.GBUndoEngine.enqueue === "function") {
          window.GBUndoEngine.setOnline(false);
          list.forEach(function (cell) {
            const p = parseCellRef(cell && cell.ref);
            if (p) window.GBUndoEngine.enqueue(p.row + "," + p.col, cell.value == null ? "" : String(cell.value));
          });
        }
        return { ok: false, success: false, queued: true };
      }));
    };
  }
})();
