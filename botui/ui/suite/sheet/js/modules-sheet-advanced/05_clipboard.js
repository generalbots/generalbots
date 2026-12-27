"use strict";

(function () {
  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  function api() {
    if (window.SheetCore && window.SheetCore.api) return window.SheetCore.api();
    return window.SheetAPI || null;
  }

  const colName = window.SheetCore.colName;

  function colIdx(name) {
    let n = 0;
    for (let i = 0; i < name.length; i++) n = n * 26 + (name.charCodeAt(i) - 64);
    return n - 1;
  }

  function cellValue(r, c) {
    const g = grid();
    const d = g.cells.get(r + "," + c);
    if (!d) return "";
    return d.value != null ? String(d.value) : d.formula || "";
  }

  function isNum(v) {
    if (v == null || v === "") return false;
    return !isNaN(Number(v));
  }

  function mod(n, m) {
    return ((n % m) + m) % m;
  }

  function tr(key, fallback, params) {
    if (typeof window.gbT !== "function") return fallback;
    const value = window.gbT(key, fallback, params || {});
    return value == null ? fallback : String(value);
  }

  // #3538 — a fill writes the value/formula only; every presentation field the
  // destination already carried (style, number format, note, protection) stays
  // on the cell. Replacing the object here was what wiped workbook formatting.
  function writeCell(g, row, col, value, isFormula) {
    if (!g || !g.cells) return null;
    const key = row + "," + col;
    const existing = g.cells.get(key) || {};
    const next = Object.assign({}, existing);
    next.value = isFormula ? "" : (value == null ? "" : String(value));
    if (isFormula) next.formula = value;
    else delete next.formula;
    delete next.typed;
    g.cells.set(key, next);
    return next;
  }

  function shorten(value) {
    const text = value == null ? "" : String(value);
    return text.length > 16 ? text.slice(0, 16) + "…" : text;
  }

  // One description for the drag tooltip and the Fill menu: mode, destination
  // range and the first values the series would produce (the live preview).
  function describeFillPreview(mode, plan) {
    const label = mode === "copy"
      ? tr("sheet-fill-copy", "Copy")
      : tr("sheet-fill-series", "Series");
    if (!plan) return label;
    const parts = [label + " · " + plan.range];
    const sample = (plan.sample || []).map(function (cell) { return shorten(cell.value); })
      .filter(function (text) { return text !== ""; });
    if (sample.length) parts.push(sample.join(", "));
    if (plan.skipped && plan.skipped.length) {
      parts.push(tr("sheet-fill-protected", "{count} protected", { count: plan.skipped.length }));
    }
    return parts.join(" · ");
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

  function previewFill(targetRow, targetCol, mode) {
    const sel = window.SheetAdvanced ? window.SheetAdvanced.getSelection() : null;
    const plan = buildPlan(sel, targetRow, targetCol, mode);
    if (!plan) return null;
    const sample = plan.cells.slice(0, 6).map(function (cell) {
      return { ref: cell.ref, value: cell.value };
    });
    return {
      mode: plan.mode,
      range: plan.range,
      source: plan.source,
      count: plan.cells.length,
      skipped: plan.skipped,
      sample: sample
    };
  }

  function applyPlan(plan) {
    if (!plan || !plan.cells || !plan.cells.length) return Promise.resolve(null);
    const g = grid();
    if (!g) return Promise.resolve(null);
    beginBulk("Fill", plan.cells.map(function (cell) { return cell.row + "," + cell.col; }));
    const updates = [];
    plan.cells.forEach(function (cell) {
      writeCell(g, cell.row, cell.col, cell.value, cell.isFormula);
      updates.push(api().updateCell(cell.ref, cell.value));
    });
    return Promise.all(updates).then(function () {
      if (window.SheetCore && window.SheetCore.refreshGrid) window.SheetCore.refreshGrid();
      endBulk();
    });
  }

  function applyFill(targetRow, targetCol, mode) {
    const sel = window.SheetAdvanced ? window.SheetAdvanced.getSelection() : null;
    if (!sel) return Promise.resolve(null);
    const plan = buildPlan(sel, targetRow, targetCol, mode || "series");
    return applyPlan(plan);
  }

  function buildClipboardText() {
    const g = grid();
    const sel = window.SheetAdvanced ? window.SheetAdvanced.getSelection() : null;
    if (!sel || !g) return "";
    const rows = [];
    for (let r = sel.startRow; r <= sel.endRow; r++) {
      const cells = [];
      for (let c = sel.startCol; c <= sel.endCol; c++) {
        const v = cellValue(r, c);
        cells.push(v.indexOf("\t") >= 0 || v.indexOf("\n") >= 0 ? '"' + v.replace(/"/g, '""') + '"' : v);
      }
      rows.push(cells.join("\t"));
    }
    return rows.join("\n");
  }

  // #4836 — write TSV plus styled HTML and keep a structured payload for
  // Paste Special so formulas, formats and values survive in-app copy/paste.
  function buildClipboardPayload() {
    const g = grid();
    const sel = window.SheetAdvanced ? window.SheetAdvanced.getSelection() : null;
    const P = window.GBSheetPasteSpecial;
    if (!g || !sel || !P || typeof P.serializeRange !== "function") return null;
    const cells = [];
    for (let r = sel.startRow; r <= sel.endRow; r++) {
      for (let c = sel.startCol; c <= sel.endCol; c++) {
        const d = g.cells.get(r + "," + c) || {};
        cells.push({
          row: r,
          col: c,
          value: d.value != null ? String(d.value) : "",
          formula: d.formula || null,
          style: d.style ? Object.assign({}, d.style) : null,
          format: d.format != null ? String(d.format) : null
        });
      }
    }
    return P.serializeRange(cells, {
      startRow: sel.startRow, startCol: sel.startCol,
      endRow: sel.endRow, endCol: sel.endCol
    });
  }

  async function writeClipboardFlavors(text, html) {
    const nav = typeof navigator !== "undefined" ? navigator : null;
    if (html && nav && nav.clipboard && typeof nav.clipboard.write === "function" &&
        typeof ClipboardItem !== "undefined") {
      try {
        await nav.clipboard.write([new ClipboardItem({
          "text/plain": new Blob([text], { type: "text/plain" }),
          "text/html": new Blob([html], { type: "text/html" })
        })]);
        return;
      } catch (_) { /* clipboard.write can be denied; fall back to text */ }
    }
    if (typeof gbCopyText === "function") {
      await gbCopyText(text);
      return;
    }
    if (nav && nav.clipboard && typeof nav.clipboard.writeText === "function") {
      await nav.clipboard.writeText(text);
    }
  }

  async function copySelection() {
    const text = buildClipboardText();
    if (!text) return;
    const payload = buildClipboardPayload();
    if (payload) window.__gbClipboardPayload = payload;
    else delete window.__gbClipboardPayload;
    window.__gbClipboard = text;
    await writeClipboardFlavors(text, payload ? payload.html : "");
  }

  function cutSelection() {
    copySelection();
    const g = grid();
    const sel = window.SheetAdvanced ? window.SheetAdvanced.getSelection() : null;
    if (!sel || !g) return;
    const touched = [];
    for (let r = sel.startRow; r <= sel.endRow; r++) {
      for (let c = sel.startCol; c <= sel.endCol; c++) touched.push(r + "," + c);
    }
    if (!touched.length) return;
    beginBulk("Cut", touched);
    const updates = [];
    for (let r = sel.startRow; r <= sel.endRow; r++) {
      for (let c = sel.startCol; c <= sel.endCol; c++) {
        const ref = colName(c) + (r + 1);
        g.cells.set(r + "," + c, { value: "" });
        updates.push(api().updateCell(ref, ""));
      }
    }
    return Promise.all(updates).then(function () {
      if (window.SheetCore && window.SheetCore.refreshGrid) window.SheetCore.refreshGrid();
      endBulk();
    });
  }

  async function pasteToSelection() {
    if (window.SheetClipboardPaste && typeof window.SheetClipboardPaste.run === "function") {
      return window.SheetClipboardPaste.run();
    }
    return null;
  }

  function clearSelectionCells() {
    const g = grid();
    const sel = window.SheetAdvanced ? window.SheetAdvanced.getSelection() : null;
    if (!sel || !g) return;
    const touched = [];
    for (let r = sel.startRow; r <= sel.endRow; r++) {
      for (let c = sel.startCol; c <= sel.endCol; c++) touched.push(r + "," + c);
    }
    if (!touched.length) return;
    beginBulk("Clear", touched);
    const updates = [];
    for (let r = sel.startRow; r <= sel.endRow; r++) {
      for (let c = sel.startCol; c <= sel.endCol; c++) {
        const ref = colName(c) + (r + 1);
        g.cells.set(r + "," + c, { value: "" });
        updates.push(api().updateCell(ref, ""));
      }
    }
    return Promise.all(updates).then(function () {
      if (window.SheetCore && window.SheetCore.refreshGrid) window.SheetCore.refreshGrid();
      endBulk();
    });
  }

  window.SheetClipboard = {
    copy: copySelection,
    cut: cutSelection,
    paste: pasteToSelection,
    clear: clearSelectionCells,
    fill: applyFill,
    previewFill: previewFill,
    fillPlan: function (targetRow, targetCol, mode) {
      const sel = window.SheetAdvanced ? window.SheetAdvanced.getSelection() : null;
      return buildPlan(sel, targetRow, targetCol, mode);
    },
    applyPlan: applyPlan,
    writeCell: writeCell,
    describeFillPreview: describeFillPreview,
  };

  function onKeyDown(e) {
    const g = grid();
    if (!g) return;
    if (g.editingCell != null) return;
    const t = e.target;
    if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable)) return;
    const mod = e.ctrlKey || e.metaKey;
    if (mod && window.GBBotPlugin) {
      window.GBBotPlugin.onClipboardShortcut(e, { app: "sheets", surface: g.root || g.body || null });
    }
    if (mod && e.key.toLowerCase() === "c") {
      e.preventDefault();
      copySelection();
    } else if (mod && e.key.toLowerCase() === "x") {
      e.preventDefault();
      cutSelection();
    } else if (mod && e.key.toLowerCase() === "v" && (e.altKey || e.shiftKey)) {
      e.preventDefault();
      if (window.SheetPasteSpecial && typeof window.SheetPasteSpecial.open === "function") {
        window.SheetPasteSpecial.open();
      }
    } else if (mod && e.key.toLowerCase() === "v") {
      e.preventDefault();
      pasteToSelection();
    } else if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      clearSelectionCells();
    } else if (e.key === "Escape") {
      if (window.SheetAdvanced && window.SheetAdvanced.clearSelection) window.SheetAdvanced.clearSelection();
    }
  }

  function wire() {
    const g = grid();
    if (!g) {
      setTimeout(wire, 100);
      return;
    }
    if (!document.__saClipBound) {
      document.__saClipBound = true;
      document.addEventListener("keydown", onKeyDown, true);
    }
  }

  setTimeout(wire, 0);

  if (window.SheetCore) {
    window.SheetCore.applyFill = applyFill;
    window.SheetCore.copySelection = copySelection;
    window.SheetCore.cutSelection = cutSelection;
    window.SheetCore.pasteToSelection = pasteToSelection;
    window.SheetCore.clearSelectionCells = clearSelectionCells;
  }
})();