/*
 * Suite-native selection readers for Docs/Sheets/Slides (#4798).
 * Reads only the current selection/slide on explicit user action. Speaker
 * notes are excluded from slide context; no document content is logged.
 */
(function (global) {
  "use strict";

  var core = global.GBOffice;
  if (!core) return;

  function columnName(index) {
    var n = Number(index);
    var name = "";
    if (!isFinite(n) || n < 0) return "A";
    n = Math.floor(n) + 1;
    while (n > 0) {
      var remainder = (n - 1) % 26;
      name = String.fromCharCode(65 + remainder) + name;
      n = Math.floor((n - 1) / 26);
    }
    return name;
  }

  function coord(value) {
    var n = Number(value);
    return isFinite(n) && n >= 0 ? Math.floor(n) : null;
  }

  function sheetBounds(selection) {
    if (!selection || typeof selection !== "object") return null;
    var startRow = coord(selection.startRow);
    var startCol = coord(selection.startCol);
    var endRow = coord(selection.endRow);
    var endCol = coord(selection.endCol);
    if (startRow === null || startCol === null || endRow === null || endCol === null) {
      return null;
    }
    return {
      startRow: Math.min(startRow, endRow),
      startCol: Math.min(startCol, endCol),
      endRow: Math.max(startRow, endRow),
      endCol: Math.max(startCol, endCol)
    };
  }

  function sheetCell(win, row, col) {
    var grid = win.SheetVirtualGrid || null;
    var sheet = win.__LOADED_SHEET || null;
    var key = row + "," + col;
    var data = null;
    try {
      if (grid && grid.cells && typeof grid.cells.get === "function") {
        data = grid.cells.get(key) || null;
      } else if (grid && grid.cells) {
        data = grid.cells[key] || null;
      }
      if (!data && sheet && sheet.data) data = sheet.data[key] || null;
    } catch (error) {
      data = null;
    }
    if (!data) return { value: "", formula: "" };
    var value = data.value != null ? data.value : (data.v != null ? data.v : "");
    var formula = data.formula != null ? data.formula : (data.f != null ? data.f : "");
    return { value: String(value), formula: String(formula) };
  }

  /* Reads the suite-native grid selection when available (GB Sheets). Returns
     null outside that surface so callers can use their DOM fallback. */
  function collectSheetSelection(win, maxCells) {
    if (!win) return null;
    var raw = null;
    try {
      if (win.SheetAdvanced && typeof win.SheetAdvanced.getSelection === "function") {
        raw = win.SheetAdvanced.getSelection();
      }
    } catch (error) {
      raw = null;
    }
    var bounds = sheetBounds(raw);
    if (!bounds) return null;
    var sameCell = bounds.startRow === bounds.endRow && bounds.startCol === bounds.endCol;
    var limit = Math.min(Number(maxCells) || core.MAX_SHEET_CELLS, core.MAX_SHEET_CELLS);
    var sheet = win.__LOADED_SHEET || {};
    var idValue = sheet.id != null && String(sheet.id).trim() && String(sheet.id) !== "loading"
      ? String(sheet.id)
      : "";
    var worksheetIndex = 0;
    if (win.SheetAdvanced && typeof win.SheetAdvanced.worksheetIndex === "number") {
      worksheetIndex = Math.max(0, Math.floor(win.SheetAdvanced.worksheetIndex));
    } else if (win.SheetDefaults && typeof win.SheetDefaults.WORKSHEET_INDEX === "number") {
      worksheetIndex = Math.max(0, Math.floor(win.SheetDefaults.WORKSHEET_INDEX));
    }
    var worksheet = sheet.worksheets && sheet.worksheets[worksheetIndex];
    var first = columnName(bounds.startCol) + (bounds.startRow + 1);
    var last = columnName(bounds.endCol) + (bounds.endRow + 1);
    var range = sameCell ? first : first + ":" + last;
    var total = (bounds.endRow - bounds.startRow + 1) * (bounds.endCol - bounds.startCol + 1);
    var cells = [];
    for (var row = bounds.startRow; row <= bounds.endRow && cells.length < limit; row += 1) {
      for (var col = bounds.startCol; col <= bounds.endCol && cells.length < limit; col += 1) {
        var cell = sheetCell(win, row, col);
        var entry = {
          address: columnName(col) + (row + 1),
          row: row,
          col: col,
          value: cell.value
        };
        if (cell.formula) entry.formula = cell.formula;
        cells.push(entry);
      }
    }
    var grid = win.SheetVirtualGrid || {};
    var activeRow = coord(grid.selectedRow);
    var activeCol = coord(grid.selectedCol);
    if (activeRow === null || activeCol === null ||
        activeRow < bounds.startRow || activeRow > bounds.endRow ||
        activeCol < bounds.startCol || activeCol > bounds.endCol) {
      activeRow = bounds.startRow;
      activeCol = bounds.startCol;
    }
    var active = sheetCell(win, activeRow, activeCol);
    var activeCell = {
      address: columnName(activeCol) + (activeRow + 1),
      row: activeRow,
      col: activeCol,
      value: active.value
    };
    if (active.formula) activeCell.formula = active.formula;
    var lines = cells.filter(function (c) {
      return c.value || c.formula;
    }).slice(0, 80).map(function (c) {
      return c.address + ": " + (c.formula || c.value);
    });
    return {
      sheetId: idValue,
      range: range,
      text: lines.join("\n"),
      activeCell: activeCell,
      sheetSelection: {
        sheet_id: idValue,
        worksheet_index: worksheetIndex,
        worksheet_name: worksheet && worksheet.name ? String(worksheet.name) : "",
        range: range,
        start_row: bounds.startRow,
        start_col: bounds.startCol,
        end_row: bounds.endRow,
        end_col: bounds.endCol,
        addresses: cells.map(function (c) { return c.address; }),
        cells: cells,
        active_cell: activeCell,
        truncated: total > cells.length
      }
    };
  }

  function isNotesNode(node) {
    if (!node) return false;
    var type = typeof node.getAttribute === "function"
      ? String(node.getAttribute("data-type") || "")
      : "";
    if (type === "notes" || type === "speaker-notes") return true;
    if (node.closest) {
      try {
        if (node.closest(".sl-notes, .speaker-notes, textarea")) return true;
      } catch (error) {
        return false;
      }
    }
    return false;
  }

  /* Reads the active GB Slides slide. Speaker notes are excluded unless the
     presenter explicitly supplies them in context. */
  function collectSlidesContext(doc, win) {
    if (!doc || typeof doc.getElementById !== "function") return null;
    var canvas = doc.getElementById("slide-canvas");
    if (!canvas || typeof canvas.querySelectorAll !== "function") return null;
    var rawIndex = typeof canvas.getAttribute === "function"
      ? canvas.getAttribute("data-slide-id")
      : null;
    var index = parseInt(String(rawIndex == null ? "" : rawIndex), 10);
    if (!isFinite(index) || index < 0) return null;
    var elements = canvas.querySelectorAll(".sl-element");
    var title = "";
    var lines = [];
    var ids = [];
    var size = 0;
    for (var i = 0; i < elements.length; i += 1) {
      var element = elements[i];
      if (isNotesNode(element)) continue;
      var id = typeof element.getAttribute === "function" ? element.getAttribute("data-id") : "";
      if (id) ids.push(String(id));
      var text = core.cleanText(element.textContent).slice(0, 240);
      if (!text) continue;
      var type = typeof element.getAttribute === "function"
        ? String(element.getAttribute("data-type") || "text")
        : "text";
      if (!title && type === "title") title = text;
      var line = type + ": " + text;
      if (size + line.length > core.MAX_SLIDE_CHARS) break;
      lines.push(line);
      size += line.length + 1;
    }
    var content = lines.join("\n");
    return {
      presentationId: core.cleanText(win && win.__SLIDES_PRESENTATION_ID),
      slideIndex: index,
      slideTitle: title,
      slideContent: content,
      slideIdentity: ids.length ? ids.join(",") : String(index),
      text: title || content
    };
  }

  core.columnName = columnName;
  core.collectSheetSelection = collectSheetSelection;
  core.collectSlidesContext = collectSlidesContext;
})(globalThis);
