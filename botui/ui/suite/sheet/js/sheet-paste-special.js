"use strict";
/*
 * #4836 — Paste Special plan, clipboard serialization and formula translation.
 *
 * Dependency-free helper shared by the browser dialog, the offline regression
 * and the clipboard module. It copies values, formulas and formats as three
 * independent streams: values mode drops formulas and never touches
 * destination formatting, formulas mode keeps formulas and destination
 * formatting, formats mode changes only presentation, and all copies all three.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSheetPasteSpecial = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var MODES = ["all", "values", "formulas", "formats"];

  function parseMode(raw) {
    var lower = String(raw == null ? "" : raw).trim().toLowerCase();
    if (!lower || lower === "all") {
      return { mode: "all", contents: "formulas", formats: true };
    }
    var values = false;
    var formulas = false;
    var formats = false;
    var tokens = lower.split(/[+,&| \t]+/).filter(function (token) { return !!token; });
    for (var i = 0; i < tokens.length; i += 1) {
      var token = tokens[i];
      if (token === "all") return { mode: "all", contents: "formulas", formats: true };
      if (token === "values" || token === "value" || token === "values_only" || token === "values-only") values = true;
      else if (token === "formulas" || token === "formula" || token === "formulas_only" || token === "formulas-only") formulas = true;
      else if (token === "formats" || token === "format" || token === "formats_only" || token === "formats-only" || token === "formatting") formats = true;
      else return null;
    }
    if (!values && !formulas && !formats) return null;
    var parts = [];
    if (formulas) parts.push("formulas");
    else if (values) parts.push("values");
    if (formats) parts.push("formats");
    return {
      mode: parts.join("+"),
      contents: formulas ? "formulas" : (values ? "values" : null),
      formats: formats
    };
  }

  function colName(index) {
    var n = Number(index) + 1;
    var out = "";
    while (n > 0) {
      out = String.fromCharCode(65 + ((n - 1) % 26)) + out;
      n = Math.floor((n - 1) / 26);
    }
    return out || "A";
  }

  function colIndex(name) {
    var n = 0;
    var text = String(name || "").toUpperCase();
    for (var i = 0; i < text.length; i += 1) n = n * 26 + (text.charCodeAt(i) - 64);
    return n - 1;
  }

  // Spreadsheet copy translates relative references by the paste offset while
  // leaving quoted strings, quoted sheet names and $ anchors untouched.
  function translateFormula(formula, dr, dc) {
    var text = String(formula == null ? "" : formula);
    if (!text) return text;
    var out = "";
    var i = 0;
    while (i < text.length) {
      var ch = text.charAt(i);
      if (ch === '"') {
        out += ch;
        i += 1;
        while (i < text.length) {
          var quote = text.charAt(i);
          out += quote;
          i += 1;
          if (quote === '"') {
            if (text.charAt(i) === '"') { out += '"'; i += 1; }
            else break;
          }
        }
        continue;
      }
      if (ch === "'") {
        out += ch;
        i += 1;
        while (i < text.length) {
          var sheetChar = text.charAt(i);
          out += sheetChar;
          i += 1;
          if (sheetChar === "'") {
            if (text.charAt(i) === "'") { out += "'"; i += 1; }
            else break;
          }
        }
        continue;
      }
      var prev = i > 0 ? text.charAt(i - 1) : "";
      if (/[A-Za-z_$]/.test(ch) && !/[A-Za-z0-9_.]/.test(prev)) {
        var match = /^(\$?)([A-Za-z]{1,3})(\$?)(\d+)/.exec(text.slice(i));
        var after = match ? text.charAt(i + match[0].length) : "";
        var wordBoundary = match && !/[A-Za-z0-9_]/.test(after);
        // A cell reference followed by "(" is a function name such as LOG10().
        var nextNonSpace = text.slice(i + (match ? match[0].length : 0)).match(/\S/);
        var isCall = nextNonSpace && nextNonSpace[0] === "(";
        if (match && wordBoundary && !isCall) {
          var col = colIndex(match[2]);
          var row = parseInt(match[4], 10);
          if (!match[1]) col = Math.max(0, col + Number(dc || 0));
          if (!match[3]) row = Math.max(1, row + Number(dr || 0));
          out += (match[1] || "") + colName(col) + (match[3] || "") + String(row);
          i += match[0].length;
          continue;
        }
      }
      out += ch;
      i += 1;
    }
    return out;
  }

  function cloneStyle(style) {
    if (!style || typeof style !== "object") return null;
    var out = {};
    var any = false;
    Object.keys(style).forEach(function (key) {
      var value = style[key];
      if (value !== undefined && value !== null && value !== "") {
        out[key] = String(value);
        any = true;
      }
    });
    return any ? out : null;
  }

  function styleToCss(style) {
    var source = style || {};
    var get = function (snake, camel) {
      return source[snake] != null ? source[snake] : source[camel];
    };
    var parts = [];
    var family = get("font_family", "fontFamily");
    if (family) parts.push("font-family:" + family);
    var size = get("font_size", "fontSize");
    if (size) parts.push("font-size:" + String(size).replace(/px$/i, "") + "px");
    var weight = get("font_weight", "fontWeight");
    if (weight) parts.push("font-weight:" + weight);
    var italic = get("font_style", "fontStyle");
    if (italic) parts.push("font-style:" + italic);
    var decoration = get("text_decoration", "textDecoration");
    if (decoration) parts.push("text-decoration:" + decoration);
    var color = get("color", "color");
    if (color) parts.push("color:" + color);
    var background = get("background", "background");
    if (background) parts.push("background-color:" + background);
    var align = get("text_align", "textAlign");
    if (align) parts.push("text-align:" + align);
    var valign = get("vertical_align", "verticalAlign");
    if (valign) parts.push("vertical-align:" + valign);
    var border = get("border", "border");
    if (border) parts.push("border:" + border);
    return parts.join("; ");
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function normalizeCell(cell, fallbackRow, fallbackCol) {
    var row = cell && Number.isFinite(Number(cell.row)) ? Number(cell.row) : fallbackRow;
    var col = cell && Number.isFinite(Number(cell.col)) ? Number(cell.col) : fallbackCol;
    var value = cell && cell.value != null ? String(cell.value) : "";
    var formula = cell && cell.formula != null && String(cell.formula) !== ""
      ? String(cell.formula) : null;
    return {
      row: row,
      col: col,
      value: value,
      formula: formula,
      style: cloneStyle(cell && cell.style),
      format: cell && cell.format != null && String(cell.format) !== "" ? String(cell.format) : null
    };
  }

  function inferRange(cells) {
    if (!cells.length) return { startRow: 0, startCol: 0, endRow: 0, endCol: 0 };
    var startRow = cells[0].row, endRow = cells[0].row;
    var startCol = cells[0].col, endCol = cells[0].col;
    cells.forEach(function (cell) {
      startRow = Math.min(startRow, cell.row);
      endRow = Math.max(endRow, cell.row);
      startCol = Math.min(startCol, cell.col);
      endCol = Math.max(endCol, cell.col);
    });
    return { startRow: startRow, startCol: startCol, endRow: endRow, endCol: endCol };
  }

  function normalizeRange(range, cells) {
    var inferred = inferRange(cells || []);
    var source = range && typeof range === "object" ? range : {};
    var startRow = source.startRow != null ? Number(source.startRow) : (source.start_row != null ? Number(source.start_row) : inferred.startRow);
    var startCol = source.startCol != null ? Number(source.startCol) : (source.start_col != null ? Number(source.start_col) : inferred.startCol);
    var endRow = source.endRow != null ? Number(source.endRow) : (source.end_row != null ? Number(source.end_row) : inferred.endRow);
    var endCol = source.endCol != null ? Number(source.endCol) : (source.end_col != null ? Number(source.end_col) : inferred.endCol);
    if (!Number.isFinite(startRow) || !Number.isFinite(startCol)) { startRow = 0; startCol = 0; }
    if (!Number.isFinite(endRow) || endRow < startRow) endRow = startRow;
    if (!Number.isFinite(endCol) || endCol < startCol) endCol = startCol;
    return { startRow: startRow, startCol: startCol, endRow: endRow, endCol: endCol };
  }

  function tsvField(value) {
    var text = String(value == null ? "" : value);
    if (/[\t\r\n"]/.test(text)) return '"' + text.replace(/"/g, '""') + '"';
    return text;
  }

  function displayValue(cell) {
    if (!cell) return "";
    if (cell.value != null) return String(cell.value);
    return cell.formula ? String(cell.formula) : "";
  }

  function buildTsv(cells, range) {
    var box = normalizeRange(range, cells);
    var lookup = {};
    (cells || []).forEach(function (cell) {
      lookup[cell.row + "," + cell.col] = cell;
    });
    var lines = [];
    for (var r = box.startRow; r <= box.endRow; r += 1) {
      var row = [];
      for (var c = box.startCol; c <= box.endCol; c += 1) {
        row.push(tsvField(displayValue(lookup[r + "," + c])));
      }
      lines.push(row.join("\t"));
    }
    return lines.join("\n");
  }

  function buildHtml(cells, range) {
    var box = normalizeRange(range, cells);
    var lookup = {};
    (cells || []).forEach(function (cell) {
      lookup[cell.row + "," + cell.col] = cell;
    });
    var html = ['<table data-gb-paste-special="1" data-gb-source-start-row="' + box.startRow +
      '" data-gb-source-start-col="' + box.startCol + '"><tbody>'];
    for (var r = box.startRow; r <= box.endRow; r += 1) {
      html.push("<tr>");
      for (var c = box.startCol; c <= box.endCol; c += 1) {
        var cell = lookup[r + "," + c];
        var attrs = "";
        var css = styleToCss(cell && cell.style);
        if (css) attrs += ' style="' + escapeHtml(css) + '"';
        if (cell && cell.formula) attrs += ' data-formula="' + escapeHtml(cell.formula) + '"';
        if (cell && cell.format) attrs += ' data-format="' + escapeHtml(cell.format) + '"';
        var content = escapeHtml(displayValue(cell)).replace(/\r?\n/g, "<br>");
        html.push("<td" + attrs + ">" + content + "</td>");
      }
      html.push("</tr>");
    }
    html.push("</tbody></table>");
    return html.join("");
  }

  function serializeRange(cells, range) {
    var list = (Array.isArray(cells) ? cells : []).map(function (cell, index) {
      return normalizeCell(cell, 0, index);
    });
    var box = normalizeRange(range, list);
    list.sort(function (a, b) { return a.row - b.row || a.col - b.col; });
    return {
      version: 1,
      type: "gb-sheet-clipboard",
      range: {
        start_row: box.startRow,
        start_col: box.startCol,
        end_row: box.endRow,
        end_col: box.endCol
      },
      cells: list,
      tsv: buildTsv(list, box),
      html: buildHtml(list, box)
    };
  }

  function parseTsv(text) {
    var raw = String(text == null ? "" : text);
    if (!raw) return [];
    var rows = [];
    var row = [];
    var field = "";
    var inQuotes = false;
    var endedWithNewline = false;
    for (var i = 0; i < raw.length; i += 1) {
      var ch = raw.charAt(i);
      endedWithNewline = false;
      if (inQuotes) {
        if (ch === '"') {
          if (raw.charAt(i + 1) === '"') { field += '"'; i += 1; }
          else inQuotes = false;
        } else {
          field += ch;
        }
      } else if (ch === '"' && field === "") {
        inQuotes = true;
      } else if (ch === "\t") {
        row.push(field);
        field = "";
      } else if (ch === "\r" || ch === "\n") {
        if (ch === "\r" && raw.charAt(i + 1) === "\n") i += 1;
        row.push(field);
        rows.push(row);
        row = [];
        field = "";
        endedWithNewline = true;
      } else {
        field += ch;
      }
    }
    if (!endedWithNewline && (field !== "" || row.length)) {
      row.push(field);
      rows.push(row);
    }
    while (rows.length && rows[rows.length - 1].every(function (value) { return value === ""; })) {
      rows.pop();
    }
    return rows;
  }

  function fromTsv(text, startRow, startCol) {
    var originR = Number.isFinite(Number(startRow)) ? Number(startRow) : 0;
    var originC = Number.isFinite(Number(startCol)) ? Number(startCol) : 0;
    var rows = parseTsv(text);
    var cells = [];
    rows.forEach(function (cols, i) {
      cols.forEach(function (value, j) {
        var textValue = String(value == null ? "" : value);
        var isFormula = textValue.charAt(0) === "=";
        cells.push({
          row: originR + i,
          col: originC + j,
          value: isFormula ? "" : textValue,
          formula: isFormula ? textValue : null,
          style: null,
          format: null
        });
      });
    });
    return cells;
  }

  function buildPlan(input) {
    var request = input || {};
    var flags = typeof request.mode === "object" && request.mode
      ? request.mode : parseMode(request.mode || "all");
    if (!flags) return null;
    var rawCells = (Array.isArray(request.sourceCells) ? request.sourceCells : []).map(function (cell, index) {
      return normalizeCell(cell, 0, index);
    });
    if (!rawCells.length) return null;
    var sourceRange = normalizeRange(request.sourceRange, rawCells);
    var targetRow = request.startRow != null ? Number(request.startRow) : (request.start_row != null ? Number(request.start_row) : 0);
    var targetCol = request.startCol != null ? Number(request.startCol) : (request.start_col != null ? Number(request.start_col) : 0);
    if (!Number.isFinite(targetRow) || !Number.isFinite(targetCol)) return null;
    var maxRows = request.totalRows != null ? Number(request.totalRows) : Infinity;
    var maxCols = request.totalCols != null ? Number(request.totalCols) : Infinity;
    var protectedRef = typeof request.protectedRef === "function" ? request.protectedRef : null;
    var cells = [];
    var skipped = [];
    rawCells.forEach(function (source) {
      var row = targetRow + (source.row - sourceRange.startRow);
      var col = targetCol + (source.col - sourceRange.startCol);
      if (row < 0 || col < 0 || row >= maxRows || col >= maxCols) return;
      var ref = colName(col) + (row + 1);
      if (protectedRef && protectedRef(ref)) {
        skipped.push(ref);
        return;
      }
      var entry = {
        row: row,
        col: col,
        ref: ref,
        hasValue: flags.contents !== null,
        value: "",
        isFormula: false,
        formula: null,
        hasFormat: flags.formats,
        style: flags.formats ? cloneStyle(source.style) : null,
        format: flags.formats ? source.format : null
      };
      if (flags.contents === "formulas") {
        if (source.formula) {
          var dr = row - source.row;
          var dc = col - source.col;
          entry.formula = translateFormula(source.formula, dr, dc);
          entry.isFormula = true;
          entry.value = displayValue(source);
        } else {
          entry.value = displayValue(source);
        }
      } else if (flags.contents === "values") {
        entry.value = displayValue(source);
      }
      cells.push(entry);
    });
    if (!cells.length) return null;
    var endRow = targetRow + (sourceRange.endRow - sourceRange.startRow);
    var endCol = targetCol + (sourceRange.endCol - sourceRange.startCol);
    return {
      mode: flags.mode,
      flags: { contents: flags.contents, formats: flags.formats },
      range: colName(targetCol) + (targetRow + 1) + ":" + colName(endCol) + (endRow + 1),
      cells: cells,
      skipped: skipped
    };
  }

  return {
    MODES: MODES,
    parseMode: parseMode,
    colName: colName,
    colIndex: colIndex,
    translateFormula: translateFormula,
    cloneStyle: cloneStyle,
    styleToCss: styleToCss,
    buildTsv: buildTsv,
    buildHtml: buildHtml,
    serializeRange: serializeRange,
    parseTsv: parseTsv,
    fromTsv: fromTsv,
    buildPlan: buildPlan
  };
});
