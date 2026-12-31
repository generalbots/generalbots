"use strict";

(function () {
  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  const wsIndex = window.SheetCore.wsIndex;

  function worksheet() {
    const sheet = window.__LOADED_SHEET;
    if (!sheet || !sheet.worksheets) return null;
    return sheet.worksheets[wsIndex()] || null;
  }

  function selection() {
    const adv = window.SheetAdvanced;
    return adv && adv.getSelection ? adv.getSelection() : null;
  }

  const colName = window.SheetCore.colName;

  function colIdx(name) {
    let n = 0;
    const text = String(name || "").toUpperCase();
    for (let i = 0; i < text.length; i++) n = n * 26 + (text.charCodeAt(i) - 64);
    return n - 1;
  }

  function rangeLabel(range) {
    if (!range) return "";
    return colName(range.start_col) + (range.start_row + 1) + ":" +
      colName(range.end_col) + (range.end_row + 1);
  }

  function parseA1Range(text) {
    const m = String(text || "").trim().match(/^\$?([A-Za-z]{1,3})\$?(\d+)(?::\$?([A-Za-z]{1,3})\$?(\d+))?$/);
    if (!m) return null;
    const startCol = colIdx(m[1]);
    const startRow = parseInt(m[2], 10) - 1;
    const endCol = m[3] ? colIdx(m[3]) : startCol;
    const endRow = m[4] ? parseInt(m[4], 10) - 1 : startRow;
    if (!isFinite(startCol) || !isFinite(startRow) || !isFinite(endCol) || !isFinite(endRow)) return null;
    if (startCol < 0 || startRow < 0 || endCol < 0 || endRow < 0) return null;
    return {
      start_row: Math.min(startRow, endRow),
      start_col: Math.min(startCol, endCol),
      end_row: Math.max(startRow, endRow),
      end_col: Math.max(startCol, endCol),
    };
  }

  function hasData(cell) {
    if (!cell) return false;
    if (cell.formula != null && String(cell.formula) !== "") return true;
    return cell.value != null && String(cell.value) !== "";
  }

  function cellText(g, row, col) {
    if (!g || !g.cells) return "";
    const cell = g.cells.get(row + "," + col);
    if (!cell) return "";
    if (cell.value != null) return String(cell.value);
    return cell.formula != null ? String(cell.formula) : "";
  }

  function isNumeric(text) {
    if (text == null || text === "") return false;
    return !isNaN(Number(text));
  }

  function containsCell(range, row, col) {
    return !!range && row >= range.start_row && row <= range.end_row &&
      col >= range.start_col && col <= range.end_col;
  }

  function tableBody(table) {
    const startRow = Number(table.start_row);
    const endRow = Number(table.end_row);
    const startCol = Number(table.start_col);
    const endCol = Number(table.end_col);
    if (!isFinite(startRow) || !isFinite(endRow) || !isFinite(startCol) || !isFinite(endCol)) return null;
    let first = Math.min(startRow, endRow);
    let last = Math.max(startRow, endRow);
    if (table.has_header_row !== false) first += 1;
    if (table.has_totals_row === true || table.show_totals === true || table.totals_row === true) last -= 1;
    if (first > last) return null;
    return {
      start_row: first,
      start_col: Math.min(startCol, endCol),
      end_row: last,
      end_col: Math.max(startCol, endCol),
    };
  }

  function trimTotalsRow(range) {
    if (!range || range.end_row <= range.start_row) return range;
    const g = grid();
    const label = cellText(g, range.end_row, range.start_col);
    if (/^(total|totals|subtotal)\b/i.test(label)) range.end_row -= 1;
    return range.end_row >= range.start_row ? range : null;
  }

  function tableForCell(row, col) {
    const ws = worksheet();
    const tables = ws && Array.isArray(ws.tables) ? ws.tables : [];
    let found = null;
    let area = Infinity;
    tables.forEach(function (table) {
      if (!containsCell({
        start_row: Number(table.start_row),
        start_col: Number(table.start_col),
        end_row: Number(table.end_row),
        end_col: Number(table.end_col),
      }, row, col)) return;
      const body = trimTotalsRow(tableBody(table));
      if (!body) return;
      const size = (body.end_row - body.start_row + 1) * (body.end_col - body.start_col + 1);
      if (size < area) {
        area = size;
        found = body;
      }
    });
    return found;
  }

  function filterBodyForCell(row, col) {
    const ws = worksheet();
    if (!ws) return null;
    const filter = parseA1Range(ws.autofilter);
    if (!containsCell(filter, row, col)) return null;
    const body = trimTotalsRow({
      start_row: filter.start_row + 1,
      start_col: filter.start_col,
      end_row: filter.end_row,
      end_col: filter.end_col,
    });
    if (!body || body.start_row > body.end_row) return null;
    return body;
  }

  function rowHasData(g, row, startCol, endCol) {
    if (!g || !g.cells) return false;
    for (let col = startCol; col <= endCol; col++) {
      if (hasData(g.cells.get(row + "," + col))) return true;
    }
    return false;
  }

  function blockedRanges() {
    const ranges = [];
    const ws = worksheet();
    if (!ws) return ranges;
    const filter = parseA1Range(ws.autofilter);
    if (filter) ranges.push(filter);
    const tables = Array.isArray(ws.tables) ? ws.tables : [];
    tables.forEach(function (table) {
      const startRow = Number(table.start_row);
      const endRow = Number(table.end_row);
      const startCol = Number(table.start_col);
      const endCol = Number(table.end_col);
      if (!isFinite(startRow) || !isFinite(endRow) || !isFinite(startCol) || !isFinite(endCol)) return;
      ranges.push({
        start_row: Math.min(startRow, endRow),
        start_col: Math.min(startCol, endCol),
        end_row: Math.max(startRow, endRow),
        end_col: Math.max(startCol, endCol),
      });
    });
    return ranges;
  }

  function inBlockedRange(ranges, row, col) {
    for (let i = 0; i < ranges.length; i++) {
      if (containsCell(ranges[i], row, col)) return true;
    }
    return false;
  }

  function cellIsNumericOrFormula(g, row, col) {
    const cell = g && g.cells ? g.cells.get(row + "," + col) : null;
    if (!cell) return false;
    if (cell.formula != null && String(cell.formula) !== "") return true;
    if (cell.typed && typeof cell.typed === "object" && cell.typed.t === "number") return true;
    return isNumeric(cellText(g, row, col));
  }

  function rowHasNumericOrFormula(g, row, startCol, endCol) {
    for (let col = startCol; col <= endCol; col++) {
      if (cellIsNumericOrFormula(g, row, col)) return true;
    }
    return false;
  }

  function looksLikeHeaderRow(g, row, startCol, endCol) {
    if (row === null || row === undefined || row < 0) return false;
    let labels = 0;
    for (let col = startCol; col <= endCol; col++) {
      const cell = g && g.cells ? g.cells.get(row + "," + col) : null;
      if (!hasData(cell)) continue;
      if (cellIsNumericOrFormula(g, row, col)) return false;
      labels += 1;
    }
    if (!labels) return false;
    return rowHasNumericOrFormula(g, row + 1, startCol, endCol);
  }

  function looksLikeHeader(g, row, col, startCol, endCol) {
    const top = cellText(g, row, col);
    const next = cellText(g, row + 1, col);
    if (top === "" || next === "") return false;
    if (!isNumeric(top) && isNumeric(next)) return true;
    return looksLikeHeaderRow(g,
      row,
      startCol === undefined ? col : startCol,
      endCol === undefined ? col : endCol);
  }

  function contiguousBlock(row, col) {
    const g = grid();
    if (!g || !g.cells || !g.cells.get) return null;
    if (!hasData(g.cells.get(row + "," + col))) return null;
    const blocked = blockedRanges();
    let startCol = col;
    let endCol = col;
    while (startCol > 0 && hasData(g.cells.get(row + "," + (startCol - 1))) &&
      !inBlockedRange(blocked, row, startCol - 1)) startCol--;
    while (endCol + 1 < g.totalCols && hasData(g.cells.get(row + "," + (endCol + 1))) &&
      !inBlockedRange(blocked, row, endCol + 1)) endCol++;
    let startRow = row;
    let endRow = row;
    while (startRow > 0 && rowHasData(g, startRow - 1, startCol, endCol) &&
      !inBlockedRange(blocked, startRow - 1, col)) startRow--;
    while (endRow + 1 < g.totalRows && rowHasData(g, endRow + 1, startCol, endCol) &&
      !inBlockedRange(blocked, endRow + 1, col)) endRow++;
    if (endRow > startRow && looksLikeHeader(g, startRow, col, startCol, endCol)) startRow++;
    const lastFirst = cellText(g, endRow, startCol);
    if (endRow > row && /^(total|totals|subtotal)\b/i.test(lastFirst)) endRow--;
    if (startRow > endRow) return null;
    return {
      start_row: startRow,
      start_col: startCol,
      end_row: endRow,
      end_col: endCol,
    };
  }

  function firstDataRow(col) {
    const g = grid();
    if (!g || !g.cells || !g.cells.forEach) return null;
    let found = null;
    g.cells.forEach(function (cell, key) {
      if (!hasData(cell)) return;
      const parts = key.split(",");
      if (parseInt(parts[1], 10) !== col) return;
      const row = parseInt(parts[0], 10);
      if (!isNaN(row) && (found === null || row < found)) found = row;
    });
    return found;
  }

  function normalizedSelection(sel) {
    if (!sel) return null;
    return {
      start_row: Math.min(sel.startRow, sel.endRow),
      start_col: Math.min(sel.startCol, sel.endCol),
      end_row: Math.max(sel.startRow, sel.endRow),
      end_col: Math.max(sel.startCol, sel.endCol),
    };
  }

  function sameRange(a, b) {
    return !!a && !!b && a.start_row === b.start_row && a.start_col === b.start_col &&
      a.end_row === b.end_row && a.end_col === b.end_col;
  }

  // Returns the row a selection may legitimately anchor the sort on, or null
  // when it is not a real record anchor for the sorted column.
  function selectionAnchorRow(selectionRange, sortCol) {
    if (!selectionRange) return null;
    if (sortCol < selectionRange.start_col || sortCol > selectionRange.end_col) return null;
    const confined = selectionRange.start_col === sortCol && selectionRange.end_col === sortCol;
    const row = selectionRange.start_row;
    if (confined) return row;
    const table = tableForCell(row, sortCol);
    const filter = filterBodyForCell(row, sortCol);
    return (table || filter) ? row : null;
  }

  function resolveSortRange(sortCol) {
    const sel = selection();
    const selectionRange = normalizedSelection(sel);
    // #3743 — a selection only anchors the sort when it names a record region:
    // either a declared table/AutoFilter that contains the sort column, or a
    // selection confined to that column (the deliberate "start here" case). A
    // whole-row or multi-column selection elsewhere (another block, a stray
    // note row) used to drag the anchor there and sort unrelated cells; in that
    // case the record region starts at the column's first data row instead.
    const fromSelection = selectionAnchorRow(selectionRange, sortCol);
    const anchorRow = fromSelection !== null ? fromSelection : firstDataRow(sortCol);
    if (anchorRow === null || anchorRow === undefined || !isFinite(anchorRow)) return null;

    let range = tableForCell(anchorRow, sortCol);
    let source = range ? "table" : null;
    if (!range) {
      range = filterBodyForCell(anchorRow, sortCol);
      source = range ? "filter" : null;
    }
    if (range) {
      return {
        range: range,
        source: source,
        selection: selectionRange,
        expanded: !!selectionRange && !sameRange(selectionRange, range),
      };
    }

    const block = contiguousBlock(anchorRow, sortCol);
    if (!block) return null;

    const selectionSpansRows = !!selectionRange &&
      selectionRange.end_row > selectionRange.start_row;
    if (selectionSpansRows && selectionRange.start_row <= block.end_row &&
      selectionRange.end_row >= block.start_row) {
      const startRow = Math.max(block.start_row, selectionRange.start_row);
      const endRow = Math.min(block.end_row, selectionRange.end_row);
      if (startRow <= endRow) {
        range = {
          start_row: startRow,
          start_col: block.start_col,
          end_row: endRow,
          end_col: block.end_col,
        };
      } else {
        range = block;
      }
    } else if (selectionRange && !selectionSpansRows &&
      (selectionRange.end_col > selectionRange.start_col)) {
      range = block;
    } else if (selectionRange && (selectionRange.end_row > selectionRange.start_row ||
      selectionRange.end_col > selectionRange.start_col)) {
      range = selectionRange;
    } else {
      range = block;
    }

    return {
      range: range,
      source: "records",
      selection: selectionRange,
      expanded: !!selectionRange && !sameRange(selectionRange, range),
    };
  }

  let followReferences = false;
  function followMode() {
    return followReferences;
  }
  function setFollowMode(enabled) {
    followReferences = !!enabled;
    return followReferences;
  }

  window.SheetSortRange = {
    resolve: resolveSortRange,
    rangeLabel: rangeLabel,
    parseA1Range: parseA1Range,
    tableBody: tableBody,
    contiguousBlock: contiguousBlock,
    followReferences: followMode,
    setFollowReferences: setFollowMode,
  };
})();
