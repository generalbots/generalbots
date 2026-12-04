"use strict";
/*
 * Keyboard, navigation and fill for the sheet history (#3210).
 *
 * Split out of 04_undo.js so that file stays the history/adapters module and
 * this one owns the key bindings. Fill records one atomic entry through
 * `SheetUndo.pushEntry`, which also registers the change set on the shared
 * per-author engine, so Ctrl+D / Ctrl+R stay undoable as a single step.
 */
(function () {
  function undoApi() {
    return window.SheetUndo || null;
  }

  function grid() {
    const api = undoApi();
    return api && api.grid ? api.grid() : null;
  }

  function sheetApi() {
    const api = undoApi();
    return api && api.api ? api.api() : null;
  }

  function colName(idx) {
    const api = undoApi();
    if (api && api.colName) return api.colName(idx);
    let n = idx + 1;
    let s = "";
    while (n > 0) {
      const r = (n - 1) % 26;
      s = String.fromCharCode(65 + r) + s;
      n = Math.floor((n - 1) / 26);
    }
    return s;
  }

  function hasValue(r, c) {
    const data = grid().cells.get(r + "," + c);
    return !!(data && (data.value || data.formula));
  }

  function jumpEdge(dr, dc) {
    const g = grid();
    if (!g) return;
    let r = g.selectedRow || 0;
    let c = g.selectedCol || 0;
    const startHas = hasValue(r, c);
    if (dr !== 0) {
      if (startHas) {
        while (r + dr >= 0 && r + dr < g.totalRows && hasValue(r + dr, c)) r += dr;
      } else {
        while (r + dr >= 0 && r + dr < g.totalRows && !hasValue(r + dr, c)) r += dr;
      }
    }
    if (dc !== 0) {
      if (startHas) {
        while (c + dc >= 0 && c + dc < g.totalCols && hasValue(r, c + dc)) c += dc;
      } else {
        while (c + dc >= 0 && c + dc < g.totalCols && !hasValue(r, c + dc)) c += dc;
      }
    }
    g.selectCell(r, c);
  }

  function fillDirection(dr, dc) {
    const g = grid();
    const api = undoApi();
    if (!g || !api) return;
    if (g.selectedRow == null || g.selectedCol == null) return;
    const sel = window.SheetAdvanced && window.SheetAdvanced.getSelection
      ? window.SheetAdvanced.getSelection() : null;
    const r1 = sel ? sel.startRow : g.selectedRow;
    const c1 = sel ? sel.startCol : g.selectedCol;
    const r2 = sel ? sel.endRow : g.selectedRow;
    const c2 = sel ? sel.endCol : g.selectedCol;
    window.__gbSuspendUndo = true;
    const keys = [];
    const updates = [];
    const rangeKeys = [];
    for (let r = r1; r <= r2; r++) {
      for (let c = c1; c <= c2; c++) {
        rangeKeys.push(r + "," + c);
      }
    }
    const beforeSnapshot = api.snapshot(rangeKeys);
    const writer = sheetApi();
    for (let r = r1; r <= r2; r++) {
      for (let c = c1; c <= c2; c++) {
        const srcR = r - dr;
        const srcC = c - dc;
        if (srcR < 0 || srcC < 0) continue;
        const src = g.cells.get(srcR + "," + srcC);
        if (!src) continue;
        const val = src.formula || (src.value != null ? src.value : "");
        g.cells.set(r + "," + c, src.formula
          ? { value: "", formula: src.formula }
          : { value: src.value != null ? src.value : "" });
        keys.push(r + "," + c);
        if (writer) updates.push(writer.updateCell(colName(c) + (r + 1), val));
      }
    }
    Promise.all(updates).then(function () {
      window.__gbSuspendUndo = false;
      const after = {};
      keys.forEach(function (k) {
        const d = g.cells.get(k);
        after[k] = d ? { value: d.value != null ? String(d.value) : "", formula: d.formula || "" } : null;
      });
      api.pushEntry(dr !== 0 ? "Fill Down" : "Fill Right", beforeSnapshot, after);
      g.lastRenderedRange = null;
      g.requestRange();
      api.updateButtons();
    });
  }

  function onKeyDown(e) {
    const g = grid();
    if (!g) return;
    if (g.editingCell != null) return;
    const target = e.target;
    if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" ||
      target.tagName === "SELECT" || target.isContentEditable)) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = String(e.key || "").toLowerCase();

    if (mod && key === "z") {
      e.preventDefault();
      if (e.shiftKey) window.SheetUndo.redo();
      else window.SheetUndo.undo();
      return;
    }
    if (mod && key === "y") {
      e.preventDefault();
      window.SheetUndo.redo();
      return;
    }
    if (mod && key === "a") {
      e.preventDefault();
      if (window.SheetAdvanced && window.SheetAdvanced.setRange) {
        window.SheetAdvanced.setRange(0, 0, g.totalRows - 1, g.totalCols - 1);
      }
      g.selectCell(0, 0);
      return;
    }
    if (mod && key === "d") {
      e.preventDefault();
      fillDirection(1, 0);
      return;
    }
    if (mod && key === "r") {
      e.preventDefault();
      fillDirection(0, 1);
      return;
    }
    if (mod && e.key === "ArrowDown" && !e.shiftKey) { e.preventDefault(); jumpEdge(1, 0); return; }
    if (mod && e.key === "ArrowUp" && !e.shiftKey) { e.preventDefault(); jumpEdge(-1, 0); return; }
    if (mod && e.key === "ArrowRight" && !e.shiftKey) { e.preventDefault(); jumpEdge(0, 1); return; }
    if (mod && e.key === "ArrowLeft" && !e.shiftKey) { e.preventDefault(); jumpEdge(0, -1); return; }
    if (mod && e.key === "Home") {
      e.preventDefault();
      g.selectCell(g.selectedRow, 0);
      return;
    }
    if (mod && e.key === "End") {
      e.preventDefault();
      g.selectCell(g.selectedRow, g.totalCols - 1);
      return;
    }
    if (mod && e.key === "PageUp") {
      e.preventDefault();
      g.selectCell(Math.max(0, g.selectedRow - 40), g.selectedCol);
      return;
    }
    if (mod && e.key === "PageDown") {
      e.preventDefault();
      g.selectCell(Math.min(g.totalRows - 1, g.selectedRow + 40), g.selectedCol);
      return;
    }
  }

  function bind() {
    if (document.__saUndoKeysBound) return;
    document.__saUndoKeysBound = true;
    document.addEventListener("keydown", onKeyDown, true);
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();
})();
