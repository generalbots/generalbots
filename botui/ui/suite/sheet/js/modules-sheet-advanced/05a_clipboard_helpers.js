"use strict";

(function () {
  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  const colName = window.SheetCore.colName;

  function colIdx(name) {
    let n = 0;
    for (let i = 0; i < name.length; i++) n = n * 26 + (name.charCodeAt(i) - 64);
    return n - 1;
  }

  function isNum(v) {
    if (v == null || v === "") return false;
    return !isNaN(Number(v));
  }

  function mod(n, m) {
    return ((n % m) + m) % m;
  }

  function adjustFormula(formula, dr, dc) {
    const re = /(\$?)([A-Z]+)(\$?)(\d+)/g;
    return formula.replace(re, function (m, c1, letters, c2, digits) {
      let col = letters;
      let row = parseInt(digits, 10);
      if (c1 !== "$") {
        let ci = colIdx(letters) + dc;
        ci = Math.max(0, ci);
        col = colName(ci);
      }
      if (c2 !== "$") {
        row = Math.max(1, row + dr);
      }
      return (c1 === "$" ? "$" : "") + col + (c2 === "$" ? "$" : "") + row;
    });
  }

  function computeFillCell(g, sel, targetRow, targetCol, srcH, srcW) {
    let si = 0;
    let sj = 0;
    if (srcH === 1 && srcW === 1) {
      si = 0;
      sj = 0;
    } else if (srcH === 1) {
      sj = mod(targetCol - sel.startCol, srcW);
    } else if (srcW === 1) {
      si = mod(targetRow - sel.startRow, srcH);
    } else {
      si = mod(targetRow - sel.startRow, srcH);
      sj = mod(targetCol - sel.startCol, srcW);
    }
    const srcR = sel.startRow + si;
    const srcC = sel.startCol + sj;
    const srcKey = srcR + "," + srcC;
    const cell = g.cells.get(srcKey);
    if (!cell) return null;
    if (cell.formula) {
      const dr = targetRow - srcR;
      const dc = targetCol - srcC;
      return { value: adjustFormula(cell.formula, dr, dc), isFormula: true };
    }
    if (srcW === 1 && srcH >= 2 && targetRow > sel.endRow) {
      const a = g.cells.get(sel.startRow + "," + sel.startCol);
      const b = g.cells.get((sel.startRow + 1) + "," + sel.startCol);
      if (a && b && isNum(a.value) && isNum(b.value)) {
        const step = Number(b.value) - Number(a.value);
        const count = targetRow - sel.endRow;
        return { value: String(Number(b.value) + step * count), isFormula: false };
      }
    }
    if (srcH === 1 && srcW >= 2 && targetCol > sel.endCol) {
      const a = g.cells.get(sel.startRow + "," + sel.startCol);
      const b = g.cells.get(sel.startRow + "," + (sel.startCol + 1));
      if (a && b && isNum(a.value) && isNum(b.value)) {
        const step = Number(b.value) - Number(a.value);
        const count = targetCol - sel.endCol;
        return { value: String(Number(b.value) + step * count), isFormula: false };
      }
    }
    return { value: cell.value != null ? cell.value : "", isFormula: false };
  }

  function beginBulk(label, touched) {
    window.__gbSuspendUndo = true;
    const u = window.SheetUndo;
    if (u && u.beforeBulk) u.beforeBulk(label, touched);
  }

  function endBulk() {
    const u = window.SheetUndo;
    if (u && u.recordBulk) u.recordBulk();
    window.__gbSuspendUndo = false;
  }

  function computeCopyCell(g, sel, targetRow, targetCol, srcH, srcW) {
    let si = 0;
    let sj = 0;
    if (srcH === 1 && srcW === 1) { si = 0; sj = 0; }
    else if (srcH === 1) sj = mod(targetCol - sel.startCol, srcW);
    else if (srcW === 1) si = mod(targetRow - sel.startRow, srcH);
    else {
      si = mod(targetRow - sel.startRow, srcH);
      sj = mod(targetCol - sel.startCol, srcW);
    }
    const srcR = sel.startRow + si;
    const srcC = sel.startCol + sj;
    const cell = g.cells.get(srcR + "," + srcC);
    if (!cell) return null;
    if (cell.formula) {
      return {
        value: adjustFormula(cell.formula, targetRow - srcR, targetCol - srcC),
        isFormula: true
      };
    }
    return { value: cell.value != null ? cell.value : "", isFormula: false };
  }

  function protectedRef(ref) {
    const guard = window.SheetControlsProtection;
    if (!guard || typeof guard.isAllowed !== "function") return false;
    return !guard.isAllowed("format", ref);
  }

  function buildPlan(sel, targetRow, targetCol, mode) {
    const g = grid();
    if (!sel || !g) return null;
    if (targetRow <= sel.endRow && targetCol <= sel.endCol) return null;
    const srcH = sel.endRow - sel.startRow + 1;
    const srcW = sel.endCol - sel.startCol + 1;
    const rTo = Math.max(sel.endRow, targetRow);
    const cTo = Math.max(sel.endCol, targetCol);
    const cells = [];
    const skipped = [];
    for (let r = sel.startRow; r <= rTo; r++) {
      for (let c = sel.startCol; c <= cTo; c++) {
        if (r <= sel.endRow && c <= sel.endCol) continue;
        const ref = colName(c) + (r + 1);
        if (protectedRef(ref)) { skipped.push(ref); continue; }
        const fill = mode === "copy"
          ? computeCopyCell(g, sel, r, c, srcH, srcW)
          : computeFillCell(g, sel, r, c, srcH, srcW);
        if (fill) cells.push({ row: r, col: c, ref: ref, value: fill.value, isFormula: fill.isFormula });
      }
    }
    if (!cells.length) return null;
    return {
      mode: mode === "copy" ? "copy" : "series",
      range: colName(sel.endCol + (targetCol > sel.endCol ? 1 : 0)) +
        (sel.endRow + (targetRow > sel.endRow ? 1 : 0)) + ":" +
        colName(cTo) + (rTo + 1),
      source: colName(sel.startCol) + (sel.startRow + 1) + ":" + colName(sel.endCol) + (sel.endRow + 1),
      cells: cells,
      skipped: skipped
    };
  }

  window.SheetClipboardHelpers = {
    adjustFormula: adjustFormula,
    computeFillCell: computeFillCell,
    beginBulk: beginBulk,
    endBulk: endBulk,
    computeCopyCell: computeCopyCell,
    protectedRef: protectedRef,
    buildPlan: buildPlan
  };
})();
