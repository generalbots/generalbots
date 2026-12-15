"use strict";
(function () {
  function apply(payload) {
    var VG = (window.SheetDefaults && window.SheetDefaults.virtualGrid) || window.VirtualGrid;
    var ops = payload.ops || [];
    ops.forEach(function (op) {
      if (!op) return;
      if (op.op === "set_rows" && Array.isArray(op.rows) && VG) {
        var start = op.start || 0;
        op.rows.forEach(function (row, i) {
          var r = start + i;
          (row || []).forEach(function (val, c) {
            var key = r + "," + c;
            var next = Object.assign({}, VG.cells.get(key) || {}, { value: val == null ? "" : String(val) });
            if (VG.cells.applyServer) VG.cells.applyServer(key, next);
            else VG.cells.set(key, next);
          });
        });
        if (VG.lastRenderedRange != null || VG.lastSuccessRange != null) {
          VG.lastRenderedRange = null;
          VG.lastSuccessRange = null;
        }
        if (typeof VG.requestRange === "function") VG.requestRange();
      }
      if (op.op === "clear_rows" && VG && VG.cells) {
        if (typeof VG.invalidateAllCells === "function") VG.invalidateAllCells();
        else VG.cells.clear();
        if (typeof VG.requestRange === "function") VG.requestRange();
      }
      if (op.op === "set_col_widths" && Array.isArray(op.widths) && window.SheetCore && window.SheetCore.refreshWidths) {
        var w = window.__LOADED_SHEET;
        if (w && w.worksheets && w.worksheets[0]) w.worksheets[0].column_widths = op.widths;
        window.SheetCore.refreshWidths();
      }
      if (op.op === "finalize" && window.GBToasts) {
        window.GBToasts.show("Sheet", "Generation complete", "success");
      }
    });
  }
  if (window.GBDocDelta) window.GBDocDelta.register("sheet", apply);
  else document.addEventListener("DOMContentLoaded", function () { if (window.GBDocDelta) window.GBDocDelta.register("sheet", apply); });
})();
