"use strict";
/*
 * #4836 — Paste Special commit path. HTML flavours (including the internal
 * copy payload) post to the atomic server paste handler so styles, formulas,
 * validation and recalc obey the same rules as every other write; plain-text
 * clipboards fall back to the batch cell endpoint. Undo records mixed
 * text+format snapshots only after the server accepts the paste.
 */
(function () {
  var H = window.GBSheetPasteHost || {};
  var grid = H.grid;
  var api = H.api;
  var pure = H.pure;
  var tr = H.tr;
  var sheetId = H.sheetId;
  var worksheetIndex = H.worksheetIndex;
  var postJson = H.postJson;
  var refreshAfterPaste = H.refreshAfterPaste;
  var readClipboard = H.readClipboard;
  var planFor = H.planFor;
  var pasteHtmlForPayload = H.pasteHtmlForPayload;
  var hasHtmlFormatting = H.hasHtmlFormatting;

  async function applyPlainText(mode, plan, sel) {
    var writer = api();
    if (!writer) throw new Error(tr("sheet-paste-special-failed", "Paste failed: {message}", { message: "editor unavailable" }));
    if (!plan || !plan.cells.length) return { count: 0 };
    var items = [];
    plan.cells.forEach(function (cell) {
      if (!cell.hasValue) return;
      items.push({ ref: cell.ref, value: cell.isFormula ? cell.formula : cell.value });
    });
    if (!items.length) {
      if (mode.indexOf("formats") >= 0) {
        return { noFormats: true };
      }
      return { count: 0 };
    }
    var g = grid();
    var keys = plan.cells.filter(function (cell) { return cell.hasValue; }).map(function (cell) {
      return cell.row + "," + cell.col;
    });
    var undo = window.SheetUndo;
    if (undo && typeof undo.beforeBulk === "function") undo.beforeBulk("Paste Special", keys);
    var result;
    if (typeof writer.updateCells === "function") {
      result = await writer.updateCells(items);
    } else {
      var results = await Promise.all(items.map(function (item) {
        return writer.updateCell(item.ref, item.value);
      }));
      var failed = results.filter(function (r) { return r && r.ok === false && !r.queued; })[0];
      result = failed || { ok: true, success: true };
    }
    if (result && result.ok === false && !result.queued) {
      if (undo && typeof undo.cancelBulk === "function") undo.cancelBulk();
      throw new Error(result.error || tr("sheet-paste-special-failed", "Paste failed: {message}", { message: "rejected" }));
    }
    if (g) {
      plan.cells.forEach(function (cell) {
        if (!cell.hasValue) return;
        var existing = g.cells.get(cell.row + "," + cell.col) || {};
        var next = Object.assign({}, existing);
        if (cell.isFormula) {
          next.value = "";
          next.formula = cell.formula;
        } else {
          next.value = cell.value == null ? "" : String(cell.value);
          delete next.formula;
        }
        delete next.typed;
        if (cell.hasFormat) {
          if (cell.style) next.style = cell.style;
          else delete next.style;
          if (cell.format) next.format = cell.format;
          else delete next.format;
        }
        g.cells.set(cell.row + "," + cell.col, next);
      });
      if (undo && typeof undo.recordBulk === "function") undo.recordBulk();
      refreshAfterPaste(sheetId(), result);
    }
    return { count: items.length, queued: !!(result && result.queued) };
  }


  function snapshotFromRange(cells, keys) {
    var out = {};
    keys.forEach(function (key) {
      var cell = cells ? cells[key] : null;
      out[key] = cell ? {
        value: cell.value != null ? String(cell.value) : "",
        formula: cell.formula ? String(cell.formula) : "",
        style: cell.style ? Object.assign({}, cell.style) : null,
        format: cell.format != null ? String(cell.format) : ""
      } : null;
    });
    return out;
  }

  function expectedPostSnapshot(before, plan, keys) {
    var out = {};
    keys.forEach(function (key) {
      var entry = before[key];
      out[key] = entry ? Object.assign({}, entry, {
        style: entry.style ? Object.assign({}, entry.style) : null
      }) : null;
    });
    if (!plan || !plan.cells) return out;
    plan.cells.forEach(function (cell) {
      var key = cell.row + "," + cell.col;
      if (!Object.prototype.hasOwnProperty.call(out, key)) out[key] = null;
      var current = out[key] ? Object.assign({}, out[key]) : {
        value: "", formula: "", style: null, format: ""
      };
      if (cell.hasValue) {
        if (cell.isFormula) {
          current.formula = cell.formula || "";
        } else {
          current.formula = "";
          current.value = cell.value == null ? "" : String(cell.value);
        }
      }
      if (cell.hasFormat) {
        current.style = cell.style ? Object.assign({}, cell.style) : null;
        current.format = cell.format != null ? String(cell.format) : "";
      }
      out[key] = current;
    });
    return out;
  }

  function htmlExtent(html, sel) {
    var source = String(html || "");
    var rows = (source.match(/<tr\b/gi) || []).length;
    if (rows < 1) rows = 1;
    var maxCols = 1;
    source.split(/<tr\b[^>]*>/i).slice(1).forEach(function (chunk) {
      var body = chunk.split(/<\/tr\s*>/i)[0];
      var tags = body.match(/<t[dh]\b[^>]*>/gi) || [];
      var width = 0;
      tags.forEach(function (tag) {
        var span = /colspan\s*=\s*["']?(\d+)/i.exec(tag);
        width += span ? Math.max(1, parseInt(span[1], 10) || 1) : 1;
      });
      if (width > maxCols) maxCols = width;
    });
    return {
      startRow: sel.startRow,
      startCol: sel.startCol,
      endRow: sel.startRow + rows - 1,
      endCol: sel.startCol + maxCols - 1
    };
  }

  function destinationExtent(sel, clip, plan, html) {
    var range = clip && clip.payload ? clip.payload.range : null;
    if (range && range.start_row != null && range.start_col != null &&
        range.end_row != null && range.end_col != null) {
      var rows = Number(range.end_row) - Number(range.start_row) + 1;
      var cols = Number(range.end_col) - Number(range.start_col) + 1;
      if (rows > 0 && cols > 0) {
        return {
          startRow: sel.startRow, startCol: sel.startCol,
          endRow: sel.startRow + rows - 1, endCol: sel.startCol + cols - 1
        };
      }
    }
    if (plan && plan.cells && plan.cells.length) {
      var startRow = plan.cells[0].row, endRow = startRow;
      var startCol = plan.cells[0].col, endCol = startCol;
      plan.cells.forEach(function (cell) {
        startRow = Math.min(startRow, cell.row);
        endRow = Math.max(endRow, cell.row);
        startCol = Math.min(startCol, cell.col);
        endCol = Math.max(endCol, cell.col);
      });
      return { startRow: startRow, startCol: startCol, endRow: endRow, endCol: endCol };
    }
    return htmlExtent(html, sel);
  }

  function keysForExtent(extent) {
    var keys = [];
    for (var r = extent.startRow; r <= extent.endRow; r += 1) {
      for (var c = extent.startCol; c <= extent.endCol; c += 1) {
        keys.push(r + "," + c);
        if (keys.length >= 10000) return keys;
      }
    }
    return keys;
  }

  async function applyMode(mode, sel, box) {
    var g = grid();
    if (!sel || !g) throw new Error(tr("sheet-paste-special-empty", "The clipboard is empty."));
    var clip = await readClipboard();
    if (!clip.text && !clip.html && !clip.payload) {
      throw new Error(tr("sheet-paste-special-empty", "The clipboard is empty."));
    }
    if (clip.html || clip.payload) {
      if (mode.indexOf("formats") >= 0 && mode.indexOf("all") < 0 && !clip.payload && !hasHtmlFormatting(clip.html)) {
        return { noFormats: true };
      }
      var plan = planFor(mode, sel, clip);
      var html = clip.payload && (!clip.html || clip.html === clip.payload.html)
        ? pasteHtmlForPayload(mode, sel, clip, plan) : clip.html;
      var body = {
        sheet_id: sheetId(),
        worksheet_index: worksheetIndex(),
        start_row: sel.startRow,
        start_col: sel.startCol,
        html: html,
        mode: mode
      };
      var undo = window.SheetUndo;
      var extent = destinationExtent(sel, clip, plan, html);
      var keys = keysForExtent(extent);
      var snapshotter = window.SheetPasteUndo;
      var before = snapshotter && typeof snapshotter.snapshot === "function"
        ? snapshotter.snapshot(keys) : null;
      var out = await postJson("/api/sheet/paste", body);
      if (before) {
        var after = null;
        var writer = api();
        if (writer && typeof writer.getRange === "function") {
          try {
            var rangeData = await writer.getRange(
              extent.startRow, extent.startCol, extent.endRow, extent.endCol, grid()
            );
            if (rangeData && rangeData.cells) after = snapshotFromRange(rangeData.cells, keys);
          } catch (_) { /* fall back to the local plan snapshot */ }
        }
        if (!after) after = expectedPostSnapshot(before, plan, keys);
        if (undo && typeof undo.recordPaste === "function") {
          undo.recordPaste("Paste Special", before, after);
        }
      }
      refreshAfterPaste(body.sheet_id, out);
      var count = plan && plan.cells ? plan.cells.length : 0;
      return { count: count, message: out.message || "" };
    }
    var P = pure();
    var flags = P ? P.parseMode(mode) : null;
    if (!flags || !flags.contents) {
      return { noFormats: true };
    }
    // Plain text carries no styling, so paste contents without wiping the
    // destination formatting.
    var contentsMode = flags.contents === "formulas" ? "formulas" : "values";
    var textPlan = planFor(contentsMode, sel, clip);
    if (!textPlan) throw new Error(tr("sheet-paste-special-empty", "The clipboard is empty."));
    return applyPlainText(contentsMode, textPlan, sel);
  }


  window.GBSheetPasteApply = {
    applyMode: applyMode,
    applyPlainText: applyPlainText
  };
})();
