"use strict";
/*
 * #4834 — clipboard paste commit path split from 05_clipboard.
 *
 * Runs the browser preflight for the whole batch before mutating any cell or
 * sending any write; a refused batch leaves the grid and undo history at the
 * last committed values. A failed server write rolls every optimistic cell
 * back to its previous snapshot.
 */
(function () {
  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }
  function api() {
    if (window.SheetCore && window.SheetCore.api) return window.SheetCore.api();
    return window.SheetAPI || null;
  }
  function colName(index) {
    if (window.SheetCore && typeof window.SheetCore.colName === "function") {
      return window.SheetCore.colName(index);
    }
    var n = index + 1, out = "";
    while (n > 0) { out = String.fromCharCode(65 + ((n - 1) % 26)) + out; n = Math.floor((n - 1) / 26); }
    return out;
  }
  function tr(key, fallback, params) {
    var text = fallback;
    if (typeof window.gbT === "function") {
      var value = window.gbT(key, fallback, params || {});
      if (value != null && value !== "" && value !== key) text = String(value);
    }
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        var replace = new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g");
        text = text.replace(replace, String(params[name] == null ? "" : params[name]));
      });
    }
    return text;
  }
  function beginBulk(label, touched) {
    window.__gbSuspendUndo = true;
    var u = window.SheetUndo;
    if (u && u.beforeBulk) u.beforeBulk(label, touched);
  }
  function endBulk() {
    var u = window.SheetUndo;
    if (u && u.recordBulk) u.recordBulk();
    window.__gbSuspendUndo = false;
  }

  async function run() {
    const g = grid();
    const sel = window.SheetAdvanced ? window.SheetAdvanced.getSelection() : null;
    if (!sel || !g) return;
    let text = "";
    try {
      text = await navigator.clipboard.readText();
    } catch (_) {
      text = window.__gbClipboard || "";
    }
    if (!text) return;
    const lines = text.split(/\r?\n/);
    while (lines.length && lines[lines.length - 1] === "") lines.pop();
    const proposals = [];
    const touched = [];
    for (let i = 0; i < lines.length; i++) {
      const cols = lines[i].split("\t");
      for (let j = 0; j < cols.length; j++) {
        const r = sel.startRow + i;
        const c = sel.startCol + j;
        if (r >= g.totalRows || c >= g.totalCols) continue;
        const val = cols[j];
        const ref = colName(c) + (r + 1);
        touched.push(r + "," + c);
        proposals.push({ row: r, col: c, address: ref, value: val });
      }
    }
    if (!touched.length) return;
    // #4834 — validate the whole paste before touching the grid or sending a
    // single write. Rejected cells leave the grid at its last committed value.
    if (window.SheetValidationPreflight && typeof window.SheetValidationPreflight.evaluateBatch === "function") {
      const preflight = await window.SheetValidationPreflight.evaluateBatch(proposals);
      if (preflight && preflight.ok === false) {
        if (window.sheetNotify) {
          const blocked = preflight.blocked || {};
          window.sheetNotify(tr("sheet-validation-refused", "{address}: {message}",
            { address: blocked.address || "", message: (blocked.result && blocked.result.message) || "" }), true);
        }
        return preflight;
      }
    }
    const snapshots = new Map();
    proposals.forEach(function (item) {
      const key = item.row + "," + item.col;
      const before = g.cells.get(key);
      snapshots.set(key, before ? Object.assign({}, before) : null);
    });
    beginBulk("Paste", touched);
    proposals.forEach(function (item) {
      const key = item.row + "," + item.col;
      g.cells.set(key, item.value.startsWith("=") ? { value: "", formula: item.value } : { value: item.value });
    });
    const updates = proposals.map(function (item) {
      return api().updateCell(item.address, item.value);
    });
    return Promise.all(updates).then(function (results) {
      const failed = results.some(function (result) {
        return result && result.queued !== true &&
          (result.ok === false || result.success === false || result.stale === true);
      });
      if (failed) {
        snapshots.forEach(function (before, key) {
          if (before) g.cells.set(key, before);
          else if (g.cells && typeof g.cells.delete === "function") g.cells.delete(key);
          else g.cells.set(key, { value: "" });
        });
        const undo = window.SheetUndo;
        if (undo && typeof undo.cancelBulk === "function") undo.cancelBulk();
        window.__gbSuspendUndo = false;
        if (window.SheetCore && window.SheetCore.refreshGrid) window.SheetCore.refreshGrid();
        const failedResult = results.filter(function (result) {
          return result && result.ok === false && result.queued !== true;
        })[0] || {};
        const message = failedResult.error || tr("status-error", "Error");
        if (window.sheetNotify) window.sheetNotify(message, true);
        return { ok: false, results: results };
      }
      if (window.SheetCore && window.SheetCore.refreshGrid) window.SheetCore.refreshGrid();
      endBulk();
      return { ok: true, results: results };
    });
  }

  window.SheetClipboardPaste = { run: run };
  if (window.SheetClipboard) window.SheetClipboard.paste = run;
  if (window.SheetCore) window.SheetCore.pasteToSelection = run;
})();
