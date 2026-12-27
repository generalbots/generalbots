"use strict";
/*
 * #4835 — bounded preview transport for sheet sorting.
 *
 * A complete, bounded selection is planned by the shipped worker (WASM when
 * available, identical JS planner otherwise). The preview only reports the
 * row order and formula changes; it never writes cells and never reports a
 * save. Incomplete or oversized selections skip the local preview and let the
 * native `/api/sheet/sort` plan decide the final result.
 */
(function () {
  "use strict";
  const MAX_PREVIEW_ROWS = 500;
  const MAX_PREVIEW_FORMULAS = 5000;
  let client = null;
  let revision = 0;
  let lastPreview = null;

  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  function worksheet() {
    if (!window.__LOADED_SHEET || !Array.isArray(window.__LOADED_SHEET.worksheets)) return null;
    const index = window.SheetCore && window.SheetCore.wsIndex
      ? window.SheetCore.wsIndex()
      : 0;
    return window.__LOADED_SHEET.worksheets[index] || null;
  }

  function sheetId() {
    if (window.SheetCore && window.SheetCore.currentSheetId) {
      return window.SheetCore.currentSheetId();
    }
    return window.__SHEET_INITIAL_ID || "current";
  }

  function wsIndex() {
    if (window.SheetCore && window.SheetCore.wsIndex) return window.SheetCore.wsIndex();
    if (window.SheetDefaults && typeof window.SheetDefaults.WORKSHEET_INDEX === "number") {
      return window.SheetDefaults.WORKSHEET_INDEX;
    }
    return 0;
  }

  function typedNumber(cell) {
    if (!cell || !cell.typed || typeof cell.typed !== "object" || cell.typed.t !== "number") {
      return null;
    }
    const value = Number(cell.typed.v);
    return isFinite(value) ? value : null;
  }

  function cellText(cell) {
    return cell && cell.value != null ? String(cell.value) : "";
  }

  function formulaCells() {
    const sheet = window.__LOADED_SHEET;
    if (!sheet || !Array.isArray(sheet.worksheets)) return null;
    const formulas = [];
    for (let index = 0; index < sheet.worksheets.length; index += 1) {
      const worksheet = sheet.worksheets[index];
      const data = worksheet && worksheet.data;
      if (!data || typeof data !== "object") continue;
      const keys = Object.keys(data);
      for (let k = 0; k < keys.length; k += 1) {
        const key = keys[k];
        const cell = data[key];
        if (!cell || cell.formula == null || String(cell.formula) === "") continue;
        const parts = String(key).split(",");
        const row = parseInt(parts[0], 10);
        const col = parseInt(parts[1], 10);
        if (isNaN(row) || isNaN(col)) continue;
        formulas.push({
          sheet: worksheet.name != null ? String(worksheet.name) : "",
          row: row,
          col: col,
          formula: String(cell.formula),
        });
        if (formulas.length > MAX_PREVIEW_FORMULAS) return null;
      }
    }
    return formulas;
  }

  function buildRequest(range, sortCol, ascending, followReferences) {
    if (!range) return null;
    if (range.end_row < range.start_row || range.end_col < range.start_col) return null;
    if (sortCol < range.start_col || sortCol > range.end_col) return null;
    if (range.end_row - range.start_row + 1 > MAX_PREVIEW_ROWS) return null;
    const g = grid();
    const sheet = worksheet();
    if (!g || !g.cells || typeof g.cells.get !== "function" || !sheet) return null;
    const rows = [];
    for (let row = range.start_row; row <= range.end_row; row += 1) {
      const cell = g.cells.get(row + "," + sortCol);
      rows.push({
        row: row,
        typed_number: typedNumber(cell),
        text: cellText(cell),
      });
    }
    const formulas = formulaCells();
    if (!formulas) return null;
    return {
      sheet_id: sheetId(),
      sheet_name: sheet.name != null ? String(sheet.name) : "",
      start_row: range.start_row,
      start_col: range.start_col,
      end_row: range.end_row,
      end_col: range.end_col,
      sort_col: sortCol,
      ascending: !!ascending,
      mode: followReferences ? "follow" : "address",
      rows: rows,
      formulas: formulas,
    };
  }

  function ensureClient() {
    if (client) return client;
    if (!window.GBSheetSortClient || typeof window.GBSheetSortClient.createWorker !== "function") {
      return null;
    }
    const options = { workerUrl: "/suite/sheet/js/sheet-sort-worker.js" };
    if (typeof document !== "undefined" && typeof document.querySelector === "function") {
      const meta = document.querySelector('meta[name="gb-sheet-sort-wasm-url"]');
      if (meta && meta.content) options.wasmUrl = meta.content;
    }
    client = window.GBSheetSortClient.createWorker(options);
    if (client.worker && options.wasmUrl && typeof client.worker.postMessage === "function") {
      try {
        client.worker.postMessage({
          type: "gb-sheet-sort-init",
          requestId: "ss-init",
          wasmUrl: options.wasmUrl,
        });
      } catch (error) { /* worker initialization falls back to rules */ }
    }
    return client;
  }

  function preview(range, sortCol, ascending, followReferences, onDone) {
    const request = buildRequest(range, sortCol, ascending, followReferences);
    const active = ensureClient();
    if (!request || !active) {
      lastPreview = null;
      if (typeof onDone === "function") onDone(null);
      return null;
    }
    revision += 1;
    lastPreview = active.plan(request, revision, onDone);
    return lastPreview;
  }

  function last() {
    return lastPreview;
  }

  // Menu helper shared with 11_sort.js: the follow option defaults to
  // address-based and the status region names the preview or native fallback.
  function appendFollowControls(menu, item, t, reopen) {
    const ranges = window.SheetSortRange;
    const on = !!(ranges && typeof ranges.followReferences === "function" && ranges.followReferences());
    const follow = item(t("sheet-sort-follow-label", "Follow moved records") + (on ? " ✓" : ""), function () {
      if (ranges && typeof ranges.setFollowReferences === "function") {
        ranges.setFollowReferences(!on);
      }
      reopen();
    }, "ss-sort-follow");
    follow.setAttribute("role", "menuitemcheckbox");
    follow.setAttribute("aria-checked", on ? "true" : "false");
    menu.appendChild(follow);
    const hint = document.createElement("div");
    hint.className = "ss-sort-scope";
    hint.textContent = t("sheet-sort-follow-hint",
      "External single-cell references follow the moved record; off keeps cell addresses.");
    menu.appendChild(hint);
    const status = document.createElement("div");
    status.className = "ss-sort-scope";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.textContent = t("sheet-sort-preview-pending", "Calculating preview…");
    menu.appendChild(status);
    return status;
  }

  function describePreview(record, t) {
    const outcome = record && record.outcome;
    if (!outcome) return t("sheet-sort-preview-native", "Full selection needs the server plan.");
    if (outcome.ok === false) {
      return t("sheet-sort-preview-refused", "Sort refused: {reason}",
        { reason: outcome.detail || outcome.code || "" });
    }
    const plan = outcome.plan || { permutation: [], edits: [] };
    return t("sheet-sort-preview-ready", "Preview: {rows} row(s), {edits} reference change(s)", {
      rows: (plan.permutation || []).length,
      edits: (plan.edits || []).length,
    });
  }

  window.SheetSortPreview = {
    buildRequest: buildRequest,
    preview: preview,
    lastPreview: last,
    appendFollowControls: appendFollowControls,
    describePreview: describePreview,
    maxRows: MAX_PREVIEW_ROWS,
    maxFormulas: MAX_PREVIEW_FORMULAS,
  };
})();
