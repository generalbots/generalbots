"use strict";
/*
 * #4836 — clipboard/transport helpers shared by the Paste Special host dialog.
 * Keeps the dialog module below the size budget while every network call and
 * preview still goes through the same paste/serialization path.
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
  function pure() {
    return window.GBSheetPasteSpecial || null;
  }
  function tr(key, fallback, params) {
    var text = fallback;
    if (window.SheetI18n && typeof window.SheetI18n.t === "function") {
      text = window.SheetI18n.t(key, fallback, params || {});
    } else if (typeof window.gbT === "function") {
      text = window.gbT(key, fallback, params || {}) || fallback;
    }
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        var re = new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g");
        text = String(text).replace(re, String(params[name] == null ? "" : params[name]));
      });
    }
    return String(text == null ? fallback : text);
  }
  function selection() {
    if (window.SheetAdvanced && typeof window.SheetAdvanced.getSelection === "function") {
      var sel = window.SheetAdvanced.getSelection();
      if (sel) return sel;
    }
    var g = grid();
    if (!g || g.selectedRow == null || g.selectedCol == null) return null;
    return {
      startRow: g.selectedRow, startCol: g.selectedCol,
      endRow: g.selectedRow, endCol: g.selectedCol
    };
  }
  function colName(index) {
    if (window.SheetCore && typeof window.SheetCore.colName === "function") return window.SheetCore.colName(index);
    var n = Number(index) + 1, out = "";
    while (n > 0) { out = String.fromCharCode(65 + ((n - 1) % 26)) + out; n = Math.floor((n - 1) / 26); }
    return out;
  }
  function selectionRange(sel) {
    if (!sel) return "";
    return colName(sel.startCol) + (sel.startRow + 1) + ":" + colName(sel.endCol) + (sel.endRow + 1);
  }
  function sheetId() {
    if (window.SheetCore && typeof window.SheetCore.currentSheetId === "function") {
      var id = window.SheetCore.currentSheetId();
      if (id) return String(id);
    }
    if (window.__LOADED_SHEET && window.__LOADED_SHEET.id) return String(window.__LOADED_SHEET.id);
    return "current";
  }
  function worksheetIndex() {
    if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") {
      return Math.max(0, Math.floor(Number(window.SheetCore.wsIndex()) || 0));
    }
    return Math.max(0, Number(window.SheetDefaults && window.SheetDefaults.WORKSHEET_INDEX) || 0);
  }
  function notify(message, isError) {
    if (window.sheetNotify) window.sheetNotify(message, Boolean(isError));
  }
  function announce(message) {
    var g = grid();
    if (g && typeof g.announce === "function") g.announce(message, false);
    var live = document.querySelector ? document.querySelector(".sheet-a11y-live") : null;
    if (live) live.textContent = message;
  }
  function selectedCells(sel) {
    var g = grid();
    var cells = [];
    if (!g || !sel) return cells;
    for (var r = sel.startRow; r <= sel.endRow; r += 1) {
      for (var c = sel.startCol; c <= sel.endCol; c += 1) {
        var data = g.cells && g.cells.get ? g.cells.get(r + "," + c) : null;
        cells.push({
          row: r,
          col: c,
          value: data && data.value != null ? String(data.value) : "",
          formula: data && data.formula ? String(data.formula) : null,
          style: data && data.style ? Object.assign({}, data.style) : null,
          format: data && data.format != null ? String(data.format) : null
        });
      }
    }
    return cells;
  }
  function blobText(blob) {
    if (!blob) return Promise.resolve("");
    if (typeof blob.text === "function") return blob.text();
    return new Promise(function (resolve) {
      if (typeof FileReader !== "function") return resolve("");
      var reader = new FileReader();
      reader.onload = function () { resolve(String(reader.result || "")); };
      reader.onerror = function () { resolve(""); };
      reader.readAsText(blob);
    });
  }
  async function readClipboard(overridePayload) {
    var result = { text: "", html: "", payload: null };
    var nav = typeof navigator !== "undefined" ? navigator : null;
    if (nav && nav.clipboard && typeof nav.clipboard.read === "function") {
      try {
        var items = await nav.clipboard.read();
        for (var i = 0; i < (items || []).length; i += 1) {
          var item = items[i];
          var types = Array.prototype.slice.call(item.types || []);
          if (!result.html && types.indexOf("text/html") >= 0 && item.getType) {
            result.html = await blobText(await item.getType("text/html"));
          }
          if (!result.text && types.indexOf("text/plain") >= 0 && item.getType) {
            result.text = await blobText(await item.getType("text/plain"));
          }
        }
      } catch (_) { /* permission denied: fall back to text and internal payload */ }
    }
    if (!result.text && !result.html && nav && nav.clipboard && typeof nav.clipboard.readText === "function") {
      try { result.text = await nav.clipboard.readText(); } catch (_) {}
    }
    var payload = overridePayload !== undefined ? overridePayload : window.__gbClipboardPayload;
    if (!result.text && !result.html && window.__gbClipboard) result.text = String(window.__gbClipboard);
    if (payload && payload.version === 1 && payload.html) {
      if (!result.text || result.text === payload.tsv) {
        result.payload = payload;
        result.html = payload.html;
        if (!result.text && payload.tsv) result.text = payload.tsv;
      }
    }
    return result;
  }

  function hasHtmlFormatting(html) {
    return /<td[^>]*(?:style=|data-format=|data-formula=)/i.test(String(html || ""));
  }
  function postJson(url, body) {
    var fetcher = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch.bind(window.GBSession)
      : (typeof fetch === "function" ? fetch : null);
    if (!fetcher) return Promise.reject(new Error("network unavailable"));
    return fetcher(url, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    }).then(function (response) {
      return response.json().catch(function () { return {}; }).then(function (data) {
        if (!response.ok || (data && data.success === false)) {
          var detail = data && (data.error || data.message) ? String(data.error || data.message) : "Request failed";
          if (data && data.address && detail.indexOf(data.address) < 0) detail = data.address + ": " + detail;
          var error = new Error(detail);
          error.code = data && data.code;
          error.status = response.status;
          throw error;
        }
        return data || {};
      });
    });
  }
  function refreshAfterPaste(sheet, out) {
    if (window.SheetVersion && typeof window.SheetVersion.observe === "function" && out && typeof out.seq === "number") {
      window.SheetVersion.observe(sheet, out.seq);
    }
    var g = grid();
    if (g) {
      if (typeof g.invalidateAllCells === "function") g.invalidateAllCells();
      else if (typeof g.invalidateCell === "function") g.invalidateCell(0, 0);
      g.lastRenderedRange = null;
      if (typeof g.requestRange === "function") g.requestRange(null, { force: true });
      if (typeof g.render === "function") g.render();
    }
    var D = window.SheetDefaults;
    if (D && typeof D.notifyChartDataChanged === "function") D.notifyChartDataChanged(sheet);
  }
  function planFor(mode, sel, clip) {
    var P = pure();
    if (!P) return null;
    if (clip.payload) {
      var range = clip.payload.range || {};
      return P.buildPlan({
        mode: mode,
        startRow: sel.startRow,
        startCol: sel.startCol,
        sourceRange: {
          startRow: range.start_row, startCol: range.start_col,
          endRow: range.end_row, endCol: range.end_col
        },
        sourceCells: clip.payload.cells || [],
        totalRows: grid() ? grid().totalRows : undefined,
        totalCols: grid() ? grid().totalCols : undefined,
        protectedRef: function (ref) {
          var guard = window.SheetControlsProtection;
          return !!(guard && typeof guard.isAllowed === "function" && !guard.isAllowed("format", ref));
        }
      });
    }
    if (!clip.html) {
      var cells = P.fromTsv(clip.text || "");
      if (!cells.length) return null;
      return P.buildPlan({
        mode: mode,
        startRow: sel.startRow,
        startCol: sel.startCol,
        sourceCells: cells,
        totalRows: grid() ? grid().totalRows : undefined,
        totalCols: grid() ? grid().totalCols : undefined,
        protectedRef: function (ref) {
          var guard = window.SheetControlsProtection;
          return !!(guard && typeof guard.isAllowed === "function" && !guard.isAllowed("format", ref));
        }
      });
    }
    return null;
  }

  function pasteHtmlForPayload(mode, sel, clip, plan) {
    var domain = pure();
    if (!clip.payload || !domain || typeof domain.serializeRange !== "function" || !plan) {
      return clip.payload ? clip.payload.html : clip.html;
    }
    if (plan.skipped && plan.skipped.length) return clip.payload.html;
    var range = clip.payload.range || {};
    var rows = Number(range.end_row) - Number(range.start_row) + 1;
    var cols = Number(range.end_col) - Number(range.start_col) + 1;
    if (!Number.isFinite(rows) || !Number.isFinite(cols) || rows < 1 || cols < 1) {
      return clip.payload.html;
    }
    var targetRange = {
      startRow: sel.startRow,
      startCol: sel.startCol,
      endRow: sel.startRow + rows - 1,
      endCol: sel.startCol + cols - 1
    };
    var cells = plan.cells.map(function (cell) {
      return {
        row: cell.row,
        col: cell.col,
        value: cell.hasValue ? cell.value : "",
        formula: cell.hasValue && cell.isFormula ? cell.formula : null,
        style: cell.hasFormat ? cell.style : null,
        format: cell.hasFormat ? cell.format : null
      };
    });
    return domain.serializeRange(cells, targetRange).html;
  }

  window.GBSheetPasteHost = {
    grid: grid,
    api: api,
    pure: pure,
    tr: tr,
    selection: selection,
    colName: colName,
    selectionRange: selectionRange,
    sheetId: sheetId,
    worksheetIndex: worksheetIndex,
    notify: notify,
    announce: announce,
    selectedCells: selectedCells,
    blobText: blobText,
    readClipboard: readClipboard,
    hasHtmlFormatting: hasHtmlFormatting,
    postJson: postJson,
    refreshAfterPaste: refreshAfterPaste,
    planFor: planFor,
    pasteHtmlForPayload: pasteHtmlForPayload
  };
})();
