"use strict";
/*
 * #3705 — local workbook/grid state helpers for Sheet row insert/delete.
 * Kept separate from 05e_row_ops.js so both files stay under the size limit.
 */
(function (window) {
  function shiftLib() { return window.GBSheetRowShift || null; }
  function defaults() { return window.SheetDefaults || {}; }
  function activeInstance(opts) {
    if (opts && opts.inst) return opts.inst;
    var d = defaults();
    return d.getActiveSheetInstance ? d.getActiveSheetInstance() : null;
  }
  function gridOf(inst, opts) {
    if (opts && opts.grid) return opts.grid;
    if (inst && inst.grid) return inst.grid;
    return window.SheetVirtualGrid || defaults().virtualGrid || null;
  }
  function sheetModel(inst) {
    return (inst && inst.loadedSheet) || window.__LOADED_SHEET || null;
  }
  function sheetId(inst) {
    var model = sheetModel(inst);
    if (model && model.id) return String(model.id);
    if (inst && inst.sheetId) return String(inst.sheetId);
    var d = defaults();
    return d.currentSheetId ? String(d.currentSheetId()) : "current";
  }
  function cellEntries(cells) {
    var list = [];
    if (!cells) return list;
    if (typeof cells.forEach === "function") {
      cells.forEach(function (value, key) { list.push([key, value]); });
    } else if (typeof cells === "object") {
      Object.keys(cells).forEach(function (key) { list.push([key, cells[key]]); });
    }
    return list;
  }
  function clearCells(cells) {
    if (!cells) return;
    if (typeof cells.clear === "function") { cells.clear(); return; }
    Object.keys(cells).forEach(function (key) { delete cells[key]; });
  }
  function putCell(cells, key, value) {
    if (!cells) return;
    if (typeof cells.set === "function") cells.set(key, value);
    else cells[key] = value;
  }
  function clone(value) {
    if (value == null) return value;
    try { return JSON.parse(JSON.stringify(value)); } catch (_) { return Object.assign({}, value); }
  }
  function shiftAnchors(wsIndex, op, at, count) {
    var kind = op === "insert" ? "insertRows" : "deleteRows";
    var anchors = window.SheetAnchors;
    if (anchors && typeof anchors.shift === "function" && typeof anchors.space === "function" &&
        anchors.space() === wsIndex) {
      anchors.shift(kind, at, count);
      return;
    }
    var engine = window.GBUndoEngine;
    if (!engine || typeof engine[kind] !== "function") return;
    engine[kind](wsIndex, at, count);
    if (typeof engine.saveAnchors === "function") {
      var id = engine.__gbDocId || (window.__LOADED_SHEET && window.__LOADED_SHEET.id) ||
        (defaults().currentSheetId ? defaults().currentSheetId() : "current");
      engine.saveAnchors(String(id));
    }
  }
  function shiftNamedRanges(sheet, wsIndex, targetName, op, at, count) {
    var lib = shiftLib();
    if (!sheet || !Array.isArray(sheet.named_ranges) || !lib) return;
    sheet.named_ranges = sheet.named_ranges.filter(function (range) {
      if (!range) return false;
      var applies = range.worksheet_index === wsIndex ||
        (range.worksheet_index == null && range.scope &&
          String(range.scope).toLowerCase() === String(targetName).toLowerCase());
      if (!applies) return true;
      var rows = lib.mapRange(range.start_row, range.end_row, op, at, count);
      if (!rows) return false;
      range.start_row = rows[0];
      range.end_row = rows[1];
      return true;
    });
  }
  function refreshGrid(grid) {
    if (!grid) return;
    var sv = window.SheetVersion;
    if (sv && typeof sv.forceRangeRefresh === "function") {
      sv.forceRangeRefresh(grid);
      return;
    }
    grid.lastRenderedRange = null;
    if (typeof grid.requestRange === "function") grid.requestRange(null, { force: true });
  }
  function observeVersion(inst, version) {
    if (typeof version !== "number") return;
    var sv = window.SheetVersion;
    if (sv && typeof sv.observe === "function") sv.observe(sheetId(inst), version);
  }

  function snapshotLocal(inst, grid) {
    var model = sheetModel(inst);
    var cells = cellEntries(grid && grid.cells).map(function (entry) {
      return [entry[0], clone(entry[1])];
    });
    var anchors = window.GBUndoEngine && typeof window.GBUndoEngine.anchorSnapshot === "function"
      ? window.GBUndoEngine.anchorSnapshot() : null;
    return {
      model: model ? clone({ worksheets: model.worksheets, named_ranges: model.named_ranges }) : null,
      modelRef: model,
      cells: cells,
      selectedRow: grid ? grid.selectedRow : null,
      selectedCol: grid ? grid.selectedCol : null,
      anchors: anchors,
    };
  }
  function restoreLocal(snapshot, inst, grid) {
    if (!snapshot) return;
    if (snapshot.model && snapshot.modelRef) {
      snapshot.modelRef.worksheets = clone(snapshot.model.worksheets);
      snapshot.modelRef.named_ranges = clone(snapshot.model.named_ranges);
      if (inst) inst.loadedSheet = snapshot.modelRef;
    }
    if (grid && grid.cells) {
      clearCells(grid.cells);
      snapshot.cells.forEach(function (entry) { putCell(grid.cells, entry[0], clone(entry[1])); });
    }
    if (grid) {
      if (snapshot.selectedRow != null) grid.selectedRow = snapshot.selectedRow;
      if (snapshot.selectedCol != null) grid.selectedCol = snapshot.selectedCol;
    }
    if (snapshot.anchors && window.GBUndoEngine && typeof window.GBUndoEngine.restoreAnchors === "function") {
      window.GBUndoEngine.restoreAnchors(snapshot.anchors);
    }
    refreshGrid(grid);
  }

  function applyLocal(inst, grid, wsIndex, op, at, count) {
    var lib = shiftLib();
    if (!lib) return false;
    var model = sheetModel(inst);
    var targetName = "Sheet1";
    if (model && Array.isArray(model.worksheets)) {
      var own = model.worksheets[wsIndex];
      if (own) {
        targetName = own.name || targetName;
        lib.shiftWorksheet(own, targetName, op, at, count);
      }
      model.worksheets.forEach(function (ws, index) {
        if (ws && index !== wsIndex) lib.shiftCrossSheetFormulas(ws, targetName, op, at, count);
      });
      shiftNamedRanges(model, wsIndex, targetName, op, at, count);
    }
    if (grid && grid.cells) {
      var entries = cellEntries(grid.cells);
      var next = [];
      entries.forEach(function (entry) {
        var pos = lib.parseKey(entry[0]);
        if (!pos) return;
        var row = lib.mapRow(pos.row, op, at, count);
        if (row === null) return;
        var cell = lib.shiftCell(entry[1], op, at, count,
          { currentSheet: targetName, targetSheet: targetName, formula: true });
        next.push([row + "," + pos.col, cell]);
      });
      clearCells(grid.cells);
      next.forEach(function (entry) { putCell(grid.cells, entry[0], entry[1]); });
    }
    shiftAnchors(wsIndex, op, at, count);
    if (grid && typeof grid.selectedRow === "number") {
      var row = lib.mapRow(grid.selectedRow, op, at, count);
      grid.selectedRow = row === null ? Math.min(at, (grid.totalRows || lib.MAX_ROWS) - 1) : row;
    }
    if (grid) {
      grid.lastRenderedRange = null;
      if (typeof grid.requestRange === "function") grid.requestRange(null, { force: true });
    }
    if (defaults().notifyChartDataChanged) defaults().notifyChartDataChanged(sheetId(inst));
    return true;
  }


  function refreshGrid(grid) {
    if (!grid) return;
    var sv = window.SheetVersion;
    if (sv && typeof sv.forceRangeRefresh === "function") {
      sv.forceRangeRefresh(grid);
      return;
    }
    grid.lastRenderedRange = null;
    if (typeof grid.requestRange === "function") grid.requestRange(null, { force: true });
  }
  window.GBSheetRowState = {
    activeInstance: activeInstance,
    gridOf: gridOf,
    sheetModel: sheetModel,
    sheetId: sheetId,
    refreshGrid: refreshGrid,
    snapshotLocal: snapshotLocal,
    restoreLocal: restoreLocal,
    applyLocal: applyLocal,
  };
})(typeof window !== "undefined" ? window : globalThis);
