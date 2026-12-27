"use strict";

// #4774 — when a workbook has no table/autofilter, derive sort/filter columns
// from the cells that actually carry data (visible grid first, then the model).
(function () {
  function addCell(columns, cell, key) {
    if (!cell) return;
    const value = cell.value != null ? String(cell.value) : "";
    const formula = cell.formula != null ? String(cell.formula) : "";
    if (value === "" && formula === "") return;
    const parts = String(key || "").split(",");
    const col = parseInt(parts[1], 10);
    if (!isNaN(col) && col >= 0) columns.add(col);
  }

  function columns(target, grid, worksheet) {
    if (!target) return target;
    if (grid && grid.cells && typeof grid.cells.forEach === "function") {
      grid.cells.forEach(function (cell, key) { addCell(target, cell, key); });
    }
    if (!target.size && worksheet && worksheet.data && typeof worksheet.data === "object") {
      Object.keys(worksheet.data).forEach(function (key) {
        addCell(target, worksheet.data[key], key);
      });
    }
    return target;
  }

  window.SheetColumnFallback = { columns: columns };
})();
