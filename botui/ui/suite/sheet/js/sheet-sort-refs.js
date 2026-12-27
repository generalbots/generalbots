"use strict";
/*
 * #4835 — browser mirror of the shared Rust formula token rewrites and sort
 * keys for row sorting. Pure/dependency-free; loaded by sheet-sort-plan.js and
 * the sort Web Worker before planning.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSheetSortRefs = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  function asciiLower(value) {
    var text = String(value == null ? "" : value);
    var out = "";
    for (var i = 0; i < text.length; i += 1) {
      var code = text.charCodeAt(i);
      out += code >= 65 && code <= 90 ? String.fromCharCode(code + 32) : text.charAt(i);
    }
    return out;
  }
  function compareText(a, b) {
    var i = 0;
    var j = 0;
    while (i < a.length && j < b.length) {
      var ca = a.codePointAt(i);
      var cb = b.codePointAt(j);
      if (ca !== cb) return ca < cb ? -1 : 1;
      i += ca > 0xffff ? 2 : 1;
      j += cb > 0xffff ? 2 : 1;
    }
    if (i < a.length) return 1;
    if (j < b.length) return -1;
    return 0;
  }
  function numericText(text) {
    var trimmed = String(text == null ? "" : text).trim();
    if (!trimmed) return null;
    if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(trimmed)) return null;
    var value = Number(trimmed);
    return isFinite(value) ? value : null;
  }
  function sortKey(typedNumber, text) {
    var value = typedNumber != null && isFinite(Number(typedNumber)) ? Number(typedNumber) : null;
    if (value !== null) return { rank: 0, number: value, text: String(text == null ? "" : text) };
    var numeric = numericText(text);
    var stringText = String(text == null ? "" : text);
    if (numeric !== null) return { rank: 1, number: numeric, text: stringText };
    if (stringText.trim() === "") return { rank: 3, number: null, text: stringText };
    return { rank: 2, number: null, text: stringText };
  }
  function compareKeys(a, b) {
    if (a.rank !== b.rank) return a.rank < b.rank ? -1 : 1;
    if (a.number !== null && b.number !== null && a.number !== b.number) {
      return a.number < b.number ? -1 : 1;
    }
    return compareText(a.text, b.text);
  }

  function colIndex(name) {
    var col = 0;
    for (var i = 0; i < name.length; i += 1) {
      var code = name.charCodeAt(i);
      var upper = code >= 97 && code <= 122 ? code - 32 : code;
      if (upper < 65 || upper > 90) return null;
      col = col * 26 + (upper - 65 + 1);
    }
    return col > 0 ? col - 1 : null;
  }
  function isLetter(code) {
    return (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
  }
  function isDigit(code) { return code >= 48 && code <= 57; }
  function isAlphaNum(code) { return isLetter(code) || isDigit(code); }

  function readCellPart(text, start) {
    var index = start;
    if (index >= text.length) return null;
    if (text.charAt(index) === "$") index += 1;
    var colStart = index;
    while (index < text.length && isLetter(text.charCodeAt(index))) index += 1;
    var colEnd = index;
    if (colEnd === colStart || colEnd - colStart > 3) return null;
    var rowAbsolute = false;
    if (index < text.length && text.charAt(index) === "$") { index += 1; rowAbsolute = true; }
    var rowStart = index;
    while (index < text.length && isDigit(text.charCodeAt(index))) index += 1;
    var rowEnd = index;
    if (rowEnd === rowStart) return null;
    if (index < text.length) {
      var next = text.charCodeAt(index);
      if (isAlphaNum(next) || next === 95 || next === 36) return null;
      if (next === 40) return null;
    }
    var col = colIndex(text.slice(colStart, colEnd));
    if (col === null) return null;
    var row = Number(text.slice(rowStart, rowEnd));
    if (!Number.isSafeInteger(row) || row <= 0) return null;
    return {
      col: col, row: row - 1, row_absolute: rowAbsolute,
      row_digits_start: rowStart, row_digits_end: rowEnd, end: rowEnd
    };
  }
  function readReferenceToken(text, start) {
    if (start >= text.length) return null;
    var sheetName = null;
    var cellStart = start;
    var first = text.charAt(start);
    if (first === "'") {
      var q = start + 1;
      var closed = false;
      while (q < text.length) {
        if (text.charAt(q) === "'") {
          if (text.charAt(q + 1) === "'") { q += 2; continue; }
          q += 1; closed = true; break;
        }
        q += 1;
      }
      if (!closed || text.charAt(q) !== "!") return null;
      sheetName = text.slice(start + 1, q - 1).replace(/''/g, "'");
      cellStart = q + 1;
    } else if (isLetter(first.charCodeAt(0)) || first === "_") {
      var u = start;
      while (u < text.length) {
        var code = text.charCodeAt(u);
        if (!(isAlphaNum(code) || code === 95 || code === 46)) break;
        u += 1;
      }
      if (text.charAt(u) === "!") {
        sheetName = text.slice(start, u);
        cellStart = u + 1;
      }
    }
    var part = readCellPart(text, cellStart);
    if (!part) return null;
    var end = part.end;
    var second = null;
    if (text.charAt(end) === ":") {
      var candidate = readCellPart(text, end + 1);
      if (candidate) { end = candidate.end; second = candidate; }
    }
    return {
      end: end, raw: text.slice(start, end), has_explicit_sheet: sheetName !== null,
      sheet_name: sheetName, first: part, second: second
    };
  }
  function tokenParts(token) {
    return token.second ? [token.first, token.second] : [token.first];
  }
  function skipString(text, start) {
    var i = start + 1;
    while (i < text.length) {
      if (text.charAt(i) === '"') {
        if (text.charAt(i + 1) === '"') { i += 2; continue; }
        return i + 1;
      }
      i += 1;
    }
    return text.length;
  }
  function nextCharLen(text, index) {
    var code = text.charCodeAt(index);
    if (code >= 0xd800 && code <= 0xdbff && index + 1 < text.length) return 2;
    return 1;
  }

  function translateMovingFormula(formula, dr) {
    if (dr === 0) return String(formula);
    var source = String(formula);
    if (source.charAt(0) !== "=") return source;
    var body = source.slice(1);
    var out = "=";
    var cursor = 0;
    var index = 0;
    while (index < body.length) {
      if (body.charAt(index) === '"') { index = skipString(body, index); continue; }
      var token = readReferenceToken(body, index);
      if (token) {
        if (!token.has_explicit_sheet) {
          tokenParts(token).forEach(function (part) {
            if (part.row_absolute) return;
            var newRow = Math.max(0, part.row + dr);
            out += body.slice(cursor, part.row_digits_start) + String(newRow + 1);
            cursor = part.row_digits_end;
          });
        }
        index = token.end;
        continue;
      }
      index += nextCharLen(body, index);
    }
    return out + body.slice(cursor);
  }

  function rewriteExternalFormula(formula, currentSheet, request, destinationBySource) {
    var source = String(formula);
    if (source.charAt(0) !== "=") return { ok: true, formula: source };
    var body = source.slice(1);
    var out = "=";
    var cursor = 0;
    var index = 0;
    while (index < body.length) {
      if (body.charAt(index) === '"') { index = skipString(body, index); continue; }
      var token = readReferenceToken(body, index);
      if (token) {
        var targetSheet = token.sheet_name !== null ? token.sheet_name : currentSheet;
        var targets = asciiLower(targetSheet) === asciiLower(request.sheet_name);
        if (targets) {
          var parts = tokenParts(token);
          if (parts.length === 1) {
            var part = parts[0];
            if (part.col >= request.start_col && part.col <= request.end_col &&
                part.row >= request.start_row && part.row <= request.end_row) {
              var dest = destinationBySource[part.row];
              if (dest != null && dest !== part.row) {
                out += body.slice(cursor, part.row_digits_start) + String(dest + 1);
                cursor = part.row_digits_end;
              }
            }
          } else {
            var first = parts[0];
            var second = parts[1];
            var rowLow = Math.min(first.row, second.row);
            var rowHigh = Math.max(first.row, second.row);
            var colLow = Math.min(first.col, second.col);
            var colHigh = Math.max(first.col, second.col);
            var overlapsColumns = colLow <= request.end_col && colHigh >= request.start_col;
            var overlapsRows = rowLow <= request.end_row && rowHigh >= request.start_row;
            if (overlapsColumns && overlapsRows) {
              var covers = rowLow <= request.start_row && rowHigh >= request.end_row;
              if (!covers) {
                return {
                  ok: false,
                  code: "partial-range",
                  detail: "Range " + token.raw + " partially overlaps the sorted rows; " +
                    "split it or sort the complete records"
                };
              }
            }
          }
        }
        index = token.end;
        continue;
      }
      index += nextCharLen(body, index);
    }
    return { ok: true, formula: out + body.slice(cursor) };
  }

  return {
    asciiLower: asciiLower,
    compareText: compareText,
    numericText: numericText,
    sortKey: sortKey,
    compareKeys: compareKeys,
    translateMovingFormula: translateMovingFormula,
    rewriteExternalFormula: rewriteExternalFormula
  };
});
