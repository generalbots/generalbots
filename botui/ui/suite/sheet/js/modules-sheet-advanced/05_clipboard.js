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

  function cellValue(r, c) {
    const g = grid();
    const d = g.cells.get(r + "," + c);
    if (!d) return "";
    return d.value != null ? String(d.value) : d.formula || "";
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

  const helpers = window.SheetClipboardHelpers;
  const beginBulk = helpers.beginBulk;
  const endBulk = helpers.endBulk;
  const buildPlan = helpers.buildPlan;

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