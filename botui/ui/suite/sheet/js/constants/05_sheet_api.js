"use strict";

(function () {
  var D = window.SheetDefaults;
  var parseCellRef = D.parseCellRef;

  function ctxOf(ctx) {
    if (ctx && typeof ctx === "object" && (ctx.sheetId || ctx.windowId || ctx.host || ctx.body)) return ctx;
    return D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
  }
  function sheetIdFor(ctx) {
    if (ctx && ctx.sheetId) return ctx.sheetId;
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

  const SheetAPI = {
    updateCell: function (ref, value, ctx) {
      const p = parseCellRef(ref);
      if (!p) return Promise.resolve(null);
      const key = p.row + "," + p.col;
      const sheetId = sheetIdFor(ctx);
      // #3208 — send the version this browser last applied. The server rejects
      // a write based on an older version instead of overwriting silently.
      const body = {
        sheet_id: sheetId,
        worksheet_index: wsIndexFor(ctx),
        row: p.row,
        col: p.col,
        value: value
      };
      if (window.SheetVersion && window.SheetVersion.hasCursor(sheetId)) {
        body.since = window.SheetVersion.cursor(sheetId);
      }
      return fetch("/api/sheet/cell", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body)
      }).then(function (r) {
        if (r.ok) return r.json();
        return r.json().then(function (body) {
          const out = { ok: false };
          if (body && typeof body.error === "string") out.error = body.error;
          if (body && body.code === "sheet_write_stale" && body.conflict) {
            out.stale = true;
            out.code = body.code;
            out.conflict = body.conflict;
          }
          return out;
        }).catch(function () { return { ok: false }; });
      }).then(function (out) {
        // #3309 — the cap does not refuse the edit: the cells it did not
        // reach keep their previous value and the reply carries them in
        // `recalc.skipped`. Surface that report instead of losing it.
        if (window.SheetRecalcWarning && typeof window.SheetRecalcWarning.report === "function") {
          window.SheetRecalcWarning.report(out);
        }
        // The accepted write advanced the sheet version: move the cursor to it
        // and remember the cell's own version, so a late (older) peer frame
        // cannot overwrite this edit.
        if (window.SheetVersion && out && typeof out.seq === "number") {
          window.SheetVersion.observe(sheetId, out.seq);
          window.SheetVersion.markApplied(sheetId, key, out.seq);
        }
        return out;
      }).catch(function () {
        // Offline: keep the edit instead of swallowing it. The queue replays on
        // reconnect and rebases local intent above this browser's last clock.
        if (window.GBUndoEngine && typeof window.GBUndoEngine.enqueue === "function") {
          window.GBUndoEngine.setOnline(false);
          window.GBUndoEngine.enqueue(key, value == null ? "" : String(value));
        }
        return { ok: false, queued: true };
      });
    },

    /** Version of the live workbook, used to seed the client cursor. */
    sheetVersion: function (id) {
      return fetch("/api/sheet/" + encodeURIComponent(id) + "/version")
        .then(function (r) { return r.ok ? r.json() : null; })
        .catch(function () { return null; });
    },

    evaluateFormula: function (formula, ctx) {
      return fetch("/api/sheet/formula", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          sheet_id: sheetIdFor(ctx),
          worksheet_index: wsIndexFor(ctx),
          formula: formula
        })
      })
        .then(function (r) { return r.json(); })
        .then(function (j) { return j && j.value !== undefined ? j.value : (j && j.error ? "#ERR: " + j.error : ""); })
        .catch(function () { return "#ERR: network"; });
    },

    getRange: function (startRow, startCol, endRow, endCol, ctx) {
      return fetch("/api/sheet/range", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          sheet_id: sheetIdFor(ctx),
          worksheet_index: wsIndexFor(ctx),
          start_row: startRow,
          start_col: startCol,
          end_row: endRow,
          end_col: endCol
        })
      }).then(function (r) { return r.json(); }).catch(function () { return { cells: {} }; });
    },

    load: function (id) {
      const url = "/api/sheet/load" + (id ? "?id=" + encodeURIComponent(id) : "");
      return fetch(url, { method: "GET" })
        .then(function (r) { return r.json(); }).catch(function () { return null; });
    },

    addWorksheet: function (ctx) {
      return fetch("/api/sheet/worksheets/add", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: sheetIdFor(ctx) })
      }).then(function (r) { return r.text(); });
    },

    switchWorksheet: function (index, ctx) {
      D.WORKSHEET_INDEX = index;
      var inst = ctxOf(ctx);
      if (inst) inst.worksheetIndex = index;
      return fetch("/api/sheet/worksheets/switch", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: sheetIdFor(ctx), index: index })
      }).then(function (r) { return r.text(); });
    },

    deleteWorksheet: function (index, ctx) {
      return fetch("/api/sheet/worksheets/delete", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: sheetIdFor(ctx), index: index })
      }).then(function (r) { return r.text(); });
    },

    renameWorksheet: function (index, name, ctx) {
      return fetch("/api/sheet/worksheets/rename", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: sheetIdFor(ctx), index: index, name: name })
      }).then(function (r) { return r.json(); });
    }
  };

  window.addEventListener("gb-sheet-tab", function (e) {
    const idx = e && e.detail && typeof e.detail.index === "number" ? e.detail.index : 0;
    D.WORKSHEET_INDEX = idx;
    var inst = D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
    if (inst) inst.worksheetIndex = idx;
    try { sessionStorage.setItem("sheet_active_index", String(idx)); } catch (_) { window.gbLogError ? gbLogError(_, "renameWorksheet") : console.error("renameWorksheet", _); }
  });

  try {
    const saved = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
    if (!isNaN(saved) && saved >= 0) D.WORKSHEET_INDEX = saved;
  } catch (_) { window.gbLogError ? gbLogError(_, "renameWorksheet") : console.error("renameWorksheet", _); }

  D.SheetAPI = SheetAPI;
})();
