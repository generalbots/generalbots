"use strict";
/*
 * #4836 — browser mirror of the shared Rust rectangular-paste planner.
 * Values-only writes display values and clears destination formulas while
 * keeping destination formatting. Formats-only keeps destination content and
 * replaces formatting. All replaces value, formula and formatting and
 * translates relative references by the source-to-destination offset. This
 * mirror is the worker fallback and offline parity oracle; it never writes.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("../../js/tabular-text.js"));
  } else {
    root.GBSheetPastePlan = factory(root.GBTabularText);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (tabular) {
  "use strict";
  var MAX_CELLS = 10000;
  var MAX_DIMENSION = 10000;
  var MAX_GRID_ROWS = 1048576;
  var MAX_GRID_COLS = 16384;

  function refusal(code, message) {
    var error = new Error(message);
    error.code = code;
    return error;
  }

  function parseMode(raw) {
    var normalized = String(raw == null ? "" : raw).trim().toLowerCase();
    if (normalized === "" || normalized === "all") return "all";
    var values = false, formulas = false, formats = false;
    var tokens = normalized.split(/[+,&| \t]+/).filter(function (token) { return !!token; });
    for (var i = 0; i < tokens.length; i += 1) {
      var token = tokens[i];
      if (token === "all") return "all";
      else if (token === "value" || token === "values" || token === "values_only" || token === "values-only") values = true;
      else if (token === "formula" || token === "formulas" || token === "formulas_only" || token === "formulas-only") formulas = true;
      else if (token === "format" || token === "formats" || token === "formats_only" || token === "formats-only" || token === "formatting") formats = true;
      else throw refusal("unknown-mode", "Unknown paste mode; use all, values, formulas, formats or values+formats");
    }
    if (formulas && formats) return "formulas+formats";
    if (formulas) return "formulas";
    if (values && formats) return "values+formats";
    if (values) return "values";
    if (formats) return "formats";
    return "all";
  }

  function fields(mode) {
    switch (parseMode(mode)) {
      case "values": return { value: true, formula: false, style: false };
      case "values+formats": return { value: true, formula: false, style: true };
      case "formulas": return { value: true, formula: true, style: false };
      case "formulas+formats": return { value: true, formula: true, style: true };
      case "formats": return { value: false, formula: false, style: true };
      default: return { value: true, formula: true, style: true };
    }
  }

  function keepPlan() { return { action: "keep", value: "" }; }
  function clearPlan() { return { action: "clear", value: "" }; }
  function replacePlan(value) { return { action: "replace", value: String(value == null ? "" : value) }; }

  function colName(index) {
    var out = "";
    var value = index + 1;
    while (value > 0) {
      var rem = (value - 1) % 26;
      out = String.fromCharCode(65 + rem) + out;
      value = Math.floor((value - 1) / 26);
    }
    return out;
  }
  function cellAddress(row, col) { return colName(col) + (row + 1); }

  function isLetter(code) {
    return (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
  }
  function isDigit(code) { return code >= 48 && code <= 57; }
  function isAlnum(code) { return isLetter(code) || isDigit(code); }
  function skipQuoted(text, start, quote) {
    var index = start + 1;
    while (index < text.length) {
      if (text.charAt(index) === quote) {
        if (text.charAt(index + 1) === quote) { index += 2; continue; }
        return index + 1;
      }
      index += 1;
    }
    return text.length;
  }
  function skipBrackets(text, start) {
    var depth = 0;
    var index = start;
    while (index < text.length) {
      var ch = text.charAt(index);
      if (ch === "[") depth += 1;
      else if (ch === "]") {
        depth -= 1;
        if (depth === 0) return index + 1;
      }
      index += 1;
    }
    return text.length;
  }
  function colFromLetters(letters) {
    if (!letters.length || letters.length > 3) return null;
    var col = 0;
    for (var i = 0; i < letters.length; i += 1) {
      var code = letters.toUpperCase().charCodeAt(i);
      if (code < 65 || code > 90) return null;
      col = col * 26 + (code - 64);
    }
    var index = col - 1;
    return index >= 0 && index < MAX_GRID_COLS ? index : null;
  }
  function parseReference(text, start) {
    if (start >= text.length) return null;
    if (start > 0) {
      var prev = text.charCodeAt(start - 1);
      if (isAlnum(prev) || prev === 95 || prev === 46 || prev === 36) return null;
    }
    var index = start;
    var colAbsolute = text.charAt(index) === "$";
    if (colAbsolute) index += 1;
    var colStart = index;
    while (index < text.length && isLetter(text.charCodeAt(index))) index += 1;
    var col = colFromLetters(text.slice(colStart, index));
    if (col == null) return null;
    var rowAbsolute = text.charAt(index) === "$";
    if (rowAbsolute) index += 1;
    var rowStart = index;
    while (index < text.length && isDigit(text.charCodeAt(index))) index += 1;
    if (index === rowStart || index - rowStart > 7) return null;
    var row = parseInt(text.slice(rowStart, index), 10) - 1;
    if (!isFinite(row) || row < 0 || row >= MAX_GRID_ROWS) return null;
    if (index < text.length) {
      var next = text.charCodeAt(index);
      if (isAlnum(next) || next === 95 || next === 46 || next === 40 || next === 33 || next === 36) {
        return null;
      }
    }
    return { end: index, col: col, row: row, colAbsolute: colAbsolute, rowAbsolute: rowAbsolute };
  }
  function renderReference(reference, dr, dc) {
    var col = reference.colAbsolute ? reference.col :
      Math.max(0, Math.min(MAX_GRID_COLS - 1, reference.col + dc));
    var row = reference.rowAbsolute ? reference.row :
      Math.max(0, Math.min(MAX_GRID_ROWS - 1, reference.row + dr));
    return (reference.colAbsolute ? "$" : "") + colName(col) +
      (reference.rowAbsolute ? "$" : "") + (row + 1);
  }
  function translateFormula(formula, dr, dc) {
    if (!dr && !dc) return formula;
    if (String(formula).charAt(0) !== "=") return formula;
    var body = formula.slice(1);
    var out = "=";
    var cursor = 0;
    var index = 0;
    while (index < body.length) {
      var ch = body.charAt(index);
      if (ch === "\"" || ch === "'") {
        index = skipQuoted(body, index, ch);
        continue;
      }
      if (ch === "[") {
        index = skipBrackets(body, index);
        continue;
      }
      var ref = parseReference(body, index);
      if (ref) {
        out += body.slice(cursor, index) + renderReference(ref, dr, dc);
        cursor = ref.end;
        index = ref.end;
        continue;
      }
      index += 1;
    }
    return out + body.slice(cursor);
  }

  function normalizeCell(cell, index) {
    var entry = cell || {};
    var style = entry.style;
    if (style && typeof style === "object") style = JSON.stringify(style);
    if (typeof style !== "string" || style === "") style = null;
    var formula = entry.formula;
    if (typeof formula !== "string" || formula === "") formula = null;
    return {
      row_offset: entry.row_offset == null ? entry.rowOffset : entry.row_offset,
      col_offset: entry.col_offset == null ? entry.colOffset : entry.col_offset,
      value: entry.value == null ? "" : String(entry.value),
      formula: formula,
      style: style,
      _index: index
    };
  }
  function buildPlanRequest(input) {
    var raw = input || {};
    var cells = Array.isArray(raw.cells) ? raw.cells.map(normalizeCell) : [];
    cells = cells.map(function (cell) {
      return {
        row_offset: cell.row_offset, col_offset: cell.col_offset,
        value: cell.value, formula: cell.formula, style: cell.style
      };
    });
    return {
      mode: raw.mode == null ? "all" : String(raw.mode),
      source_start_row: raw.source_start_row == null ? 0 : raw.source_start_row,
      source_start_col: raw.source_start_col == null ? 0 : raw.source_start_col,
      dest_start_row: raw.dest_start_row == null ? 0 : raw.dest_start_row,
      dest_start_col: raw.dest_start_col == null ? 0 : raw.dest_start_col,
      rows: raw.rows == null ? 0 : raw.rows,
      cols: raw.cols == null ? 0 : raw.cols,
      cells: cells
    };
  }

  function planRectangularPaste(rawRequest) {
    var request = buildPlanRequest(rawRequest);
    var mode = parseMode(request.mode);
    var rows = request.rows;
    var cols = request.cols;
    if (!Number.isInteger(rows) || !Number.isInteger(cols) || rows < 0 || cols < 0) {
      throw refusal("malformed-encoding", "Paste dimensions must be non-negative integers");
    }
    if (rows === 0 || cols === 0) throw refusal("empty-selection", "The copied rectangle is empty");
    var count = rows * cols;
    if (rows > MAX_DIMENSION || cols > MAX_DIMENSION || count > MAX_CELLS) {
      throw refusal("over-budget", "Paste rectangle of " + count + " cells exceeds the " + MAX_CELLS + "-cell limit");
    }
    if (!Number.isInteger(request.dest_start_row) || !Number.isInteger(request.dest_start_col) ||
        !Number.isInteger(request.source_start_row) || !Number.isInteger(request.source_start_col) ||
        request.dest_start_row < 0 || request.dest_start_col < 0 ||
        request.source_start_row < 0 || request.source_start_col < 0) {
      throw refusal("out-of-bounds", "Paste origin must be a non-negative grid coordinate");
    }
    if (request.dest_start_row + rows - 1 >= MAX_GRID_ROWS ||
        request.dest_start_col + cols - 1 >= MAX_GRID_COLS ||
        request.source_start_row >= MAX_GRID_ROWS || request.source_start_col >= MAX_GRID_COLS) {
      throw refusal("out-of-bounds", "Paste rectangle ends beyond the grid boundary");
    }
    var slots = new Array(count);
    for (var i = 0; i < count; i += 1) slots[i] = null;
    for (var c = 0; c < request.cells.length; c += 1) {
      var cell = request.cells[c];
      if (!Number.isInteger(cell.row_offset) || !Number.isInteger(cell.col_offset) ||
          cell.row_offset < 0 || cell.col_offset < 0 ||
          cell.row_offset >= rows || cell.col_offset >= cols) {
        throw refusal("cell-outside-selection",
          "Cell offset (" + cell.row_offset + ", " + cell.col_offset + ") is outside the copied rectangle");
      }
      var slotIndex = cell.row_offset * cols + cell.col_offset;
      if (slots[slotIndex]) {
        throw refusal("duplicate-cell",
          "Cell offset (" + cell.row_offset + ", " + cell.col_offset + ") was supplied more than once");
      }
      slots[slotIndex] = cell;
    }
    var fieldFlags = fields(mode);
    var dr = request.dest_start_row - request.source_start_row;
    var dc = request.dest_start_col - request.source_start_col;
    var planned = [];
    for (var r = 0; r < rows; r += 1) {
      for (var col = 0; col < cols; col += 1) {
        var source = slots[r * cols + col];
        var value = source ? source.value : "";
        var formula = source ? source.formula : null;
        var style = source ? source.style : null;
        var destRow = request.dest_start_row + r;
        var destCol = request.dest_start_col + col;
        var valuePlan = fieldFlags.value ? replacePlan(value) : keepPlan();
        var stylePlan = fieldFlags.style ? (style != null ? replacePlan(style) : clearPlan()) : keepPlan();
        var formulaPlan;
        if (fieldFlags.formula) {
          formulaPlan = formula != null ? replacePlan(translateFormula(formula, dr, dc)) : clearPlan();
        } else if (fieldFlags.value) {
          formulaPlan = clearPlan();
        } else {
          formulaPlan = keepPlan();
        }
        planned.push({
          dest_row: destRow,
          dest_col: destCol,
          address: cellAddress(destRow, destCol),
          value: valuePlan,
          formula: formulaPlan,
          style: stylePlan
        });
      }
    }
    return {
      mode: mode, rows: rows, cols: cols,
      dest_start_row: request.dest_start_row,
      dest_start_col: request.dest_start_col,
      dest_end_row: request.dest_start_row + rows - 1,
      dest_end_col: request.dest_start_col + cols - 1,
      cells: planned
    };
  }

  function planPaste(request) {
    try {
      return { status: "ok", plan: planRectangularPaste(request) };
    } catch (error) {
      return {
        status: "refused",
        code: error && error.code ? error.code : "malformed-encoding",
        detail: error && error.message ? error.message : "Paste could not be planned"
      };
    }
  }

  function decodeText(text) {
    if (!tabular || typeof tabular.decode !== "function") {
      throw refusal("malformed-encoding", "Tabular-text decoder is unavailable");
    }
    try {
      return tabular.decode(text);
    } catch (error) {
      throw refusal(error && error.code ? error.code : "too-large",
        error && error.message ? error.message : "Clipboard text cannot be decoded");
    }
  }
  function decodeTextOutcome(text) {
    try {
      return { status: "ok", rows: decodeText(text) };
    } catch (error) {
      return {
        status: "refused",
        code: error && error.code ? error.code : "too-large",
        detail: error && error.message ? error.message : "Clipboard text cannot be decoded"
      };
    }
  }

  return {
    MAX_CELLS: MAX_CELLS,
    MAX_DIMENSION: MAX_DIMENSION,
    MAX_GRID_ROWS: MAX_GRID_ROWS,
    MAX_GRID_COLS: MAX_GRID_COLS,
    parseMode: parseMode,
    fields: fields,
    colName: colName,
    cellAddress: cellAddress,
    translateFormula: translateFormula,
    buildPlanRequest: buildPlanRequest,
    planRectangularPaste: planRectangularPaste,
    planPaste: planPaste,
    decodeText: decodeText,
    decodeTextOutcome: decodeTextOutcome
  };
});
