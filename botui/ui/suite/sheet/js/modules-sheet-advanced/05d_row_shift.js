"use strict";
/*
 * #3705 — pure structural row-shift helpers for the Sheet client.
 *
 * Mirrors botsheet/src/collaboration/row_formula.rs and row_shift.rs: cells,
 * formula references, merged ranges, validations, charts, tables, notes and
 * comments follow an inserted/deleted row; deleted references become #REF!.
 * Also provides the safe cursor/selection rebase rule used for remote peers.
 */
(function (window) {
  var MAX_ROWS = 1048576;

  function parseKey(key) {
    var parts = String(key == null ? "" : key).split(",");
    var row = parseInt(parts[0], 10);
    var col = parseInt(parts[1], 10);
    if (isNaN(row) || isNaN(col)) return null;
    return { row: row, col: col };
  }

  function mapRow(row, op, at, count) {
    var n = Number(count) || 1;
    var next;
    if (op === "insert") {
      next = row >= at ? row + n : row;
    } else {
      var end = at + n;
      if (row >= at && row < end) return null;
      next = row >= end ? row - n : row;
    }
    if (!isFinite(next) || next < 0 || next >= MAX_ROWS) return null;
    return next;
  }

  function mapRange(a, b, op, at, count) {
    var lo = Math.min(a, b);
    var hi = Math.max(a, b);
    var n = Number(count) || 1;
    var mapped;
    if (op === "insert") {
      mapped = [
        lo >= at ? lo + n : lo,
        hi >= at ? hi + n : hi
      ];
    } else {
      var end = at + n;
      if (hi < at) mapped = [lo, hi];
      else if (lo >= end) mapped = [lo - n, hi - n];
      else if (lo >= at && hi < end) return null;
      else if (lo < at && hi >= end) mapped = [lo, hi - n];
      else if (lo < at) mapped = [lo, at - 1];
      else mapped = [at, hi - n];
    }
    if (mapped[0] < 0 || mapped[1] < 0 || mapped[0] >= MAX_ROWS || mapped[1] >= MAX_ROWS) return null;
    return a <= b ? mapped : [mapped[1], mapped[0]];
  }

  function rebasePoint(point, op, at, count) {
    if (!point) return null;
    var row = mapRow(point.row, op, at, count);
    if (row === null) return null;
    return Object.assign({}, point, { row: row });
  }

  /**
   * Rebases a remote selection rectangle on a structural shift. A selection
   * wholly inside a deleted range cannot be mapped safely and returns null so
   * the caller invalidates it instead of drawing it on unrelated cells.
   */
  function rebaseSelection(sel, op, at, count) {
    if (!sel || typeof sel !== "object") return null;
    if (typeof sel.start_row !== "number" || typeof sel.end_row !== "number") return null;
    var rows = mapRange(sel.start_row, sel.end_row, op, at, count);
    if (!rows) return null;
    return Object.assign({}, sel, { start_row: rows[0], end_row: rows[1] });
  }

  function colIndex(name) {
    var col = 0;
    for (var i = 0; i < name.length; i += 1) {
      var code = name.charCodeAt(i);
      var upper = code >= 97 && code <= 122 ? code - 32 : code;
      if (upper < 65 || upper > 90) return null;
      col = col * 26 + (upper - 64);
    }
    return col > 0 ? col - 1 : null;
  }
  function isLetter(code) { return (code >= 65 && code <= 90) || (code >= 97 && code <= 122); }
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
    if (index < text.length && text.charAt(index) === "$") index += 1;
    var rowStart = index;
    while (index < text.length && isDigit(text.charCodeAt(index))) index += 1;
    var rowEnd = index;
    if (rowEnd === rowStart) return null;
    if (index < text.length) {
      var next = text.charCodeAt(index);
      if (isAlphaNum(next) || next === 95 || next === 36 || next === 40) return null;
    }
    var col = colIndex(text.slice(colStart, colEnd));
    if (col === null) return null;
    var row = Number(text.slice(rowStart, rowEnd));
    if (!Number.isSafeInteger(row) || row < 1 || row > MAX_ROWS) return null;
    return { row: row - 1, col: col, row_digits_start: rowStart, row_digits_end: rowEnd, end: rowEnd };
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
    return { end: end, sheet_name: sheetName, explicit: sheetName !== null, first: part, second: second };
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
    return code >= 0xd800 && code <= 0xdbff && index + 1 < text.length ? 2 : 1;
  }

  /**
   * Rewrites row references in a formula or A1 range. `opts` carries
   * { currentSheet, targetSheet, formula }. Explicit references to another
   * sheet are left untouched unless they name targetSheet.
   */
  function shiftRefs(text, op, at, count, opts) {
    opts = opts || {};
    var source = String(text == null ? "" : text);
    var formula = opts.formula !== false;
    if (formula && source.charAt(0) !== "=") return source;
    var target = String(opts.targetSheet == null ? "" : opts.targetSheet);
    var current = String(opts.currentSheet == null ? target : opts.currentSheet);
    var out = "";
    var cursor = 0;
    var index = 0;
    while (index < source.length) {
      if (source.charAt(index) === '"') { index = skipString(source, index); continue; }
      if (source.charAt(index) === "[") {
        var depth = 0;
        while (index < source.length) {
          if (source.charAt(index) === "[") depth += 1;
          else if (source.charAt(index) === "]") {
            depth -= 1;
            index += 1;
            if (depth === 0) break;
            continue;
          }
          index += 1;
        }
        continue;
      }
      var token = readReferenceToken(source, index);
      if (token) {
        var applies = token.explicit
          ? token.sheet_name.toLowerCase() === target.toLowerCase()
          : current.toLowerCase() === target.toLowerCase();
        if (applies) {
          var mapped = null;
          if (token.second) {
            mapped = mapRange(token.first.row, token.second.row, op, at, count);
          } else {
            var row = mapRow(token.first.row, op, at, count);
            mapped = row === null ? null : [row];
          }
          if (mapped) {
            out += source.slice(cursor, token.first.row_digits_start) + String(mapped[0] + 1);
            cursor = token.first.row_digits_end;
            if (token.second && mapped.length > 1) {
              out += source.slice(cursor, token.second.row_digits_start) + String(mapped[1] + 1);
              cursor = token.second.row_digits_end;
            }
          } else {
            out += source.slice(cursor, index) + "#REF!";
            cursor = token.end;
          }
        }
        index = token.end;
        continue;
      }
      index += nextCharLen(source, index);
    }
    return out + source.slice(cursor);
  }

  function shiftFormula(formula, op, at, count, opts) {
    return shiftRefs(formula, op, at, count, Object.assign({ formula: true }, opts || {}));
  }

  function shiftCell(cell, op, at, count, opts) {
    if (!cell) return cell;
    var next = Object.assign({}, cell);
    if (next.formula != null) next.formula = shiftFormula(next.formula, op, at, count, opts);
    else if (typeof next.value === "string" && next.value.charAt(0) === "=") {
      next.value = shiftFormula(next.value, op, at, count, opts);
    }
    return next;
  }

  function shiftObjectKeys(map, op, at, count, keyFn) {
    if (!map || typeof map !== "object") return map;
    var entries = map instanceof Map ? Array.from(map.entries()) : Object.keys(map).map(function (k) { return [k, map[k]]; });
    var next = map instanceof Map ? new Map() : {};
    entries.forEach(function (entry) {
      var pos = parseKey(entry[0]);
      if (!pos) return;
      var row = mapRow(pos.row, op, at, count);
      if (row === null) return;
      var key = keyFn ? keyFn(row, pos.col) : row + "," + pos.col;
      if (next instanceof Map) next.set(key, entry[1]);
      else next[key] = entry[1];
    });
    return next;
  }

  function shiftRowMap(map, op, at, count) {
    if (!map || typeof map !== "object") return map;
    var next = {};
    Object.keys(map).forEach(function (key) {
      var row = Number(key);
      if (!isFinite(row)) return;
      var mapped = mapRow(row, op, at, count);
      if (mapped !== null) next[String(mapped)] = map[key];
    });
    return next;
  }

  function shiftRangeList(list, op, at, count, rowField, endRowField) {
    if (!Array.isArray(list)) return list;
    var next = [];
    list.forEach(function (item) {
      if (!item || typeof item !== "object") return;
      var rows = mapRange(item[rowField], item[endRowField], op, at, count);
      if (!rows) return;
      var copy = Object.assign({}, item);
      copy[rowField] = rows[0];
      copy[endRowField] = rows[1];
      next.push(copy);
    });
    return next;
  }

  function shiftChart(chart, op, at, count, target) {
    var opts = { currentSheet: target, targetSheet: target, formula: false };
    chart.data_range = shiftRefs(chart.data_range || "", op, at, count, opts);
    chart.label_range = shiftRefs(chart.label_range || "", op, at, count, opts);
    if (chart.position) {
      var row = mapRow(chart.position.row, op, at, count);
      chart.position.row = row === null ? Math.min(at, MAX_ROWS - 1) : row;
    }
    var def = chart.definition;
    if (def) {
      if (def.position) {
        var posRow = mapRow(def.position.row, op, at, count);
        if (posRow !== null) def.position.row = posRow;
      }
      if (def.anchor) {
        var from = mapRow(def.anchor.from_row, op, at, count);
        if (from !== null) def.anchor.from_row = from;
        if (typeof def.anchor.to_row === "number") {
          var to = mapRow(def.anchor.to_row, op, at, count);
          if (to !== null) def.anchor.to_row = to;
        }
      }
      (def.series || []).forEach(function (series) {
        ["name_ref", "categories_ref", "values_ref"].forEach(function (field) {
          if (series && typeof series[field] === "string") {
            series[field] = shiftRefs(series[field], op, at, count, opts);
          }
        });
      });
    }
    return chart;
  }

  /** Mutates a Workbook worksheet model in place (cells + metadata). */
  function shiftWorksheet(ws, targetName, op, at, count) {
    if (!ws) return ws;
    var opts = { currentSheet: targetName, targetSheet: targetName, formula: true };
    if (ws.data) {
      var entries = ws.data instanceof Map ? Array.from(ws.data.entries()) : Object.keys(ws.data).map(function (k) { return [k, ws.data[k]]; });
      var next = ws.data instanceof Map ? new Map() : {};
      entries.forEach(function (entry) {
        var pos = parseKey(entry[0]);
        if (!pos) return;
        var row = mapRow(pos.row, op, at, count);
        if (row === null) return;
        var cell = shiftCell(entry[1], op, at, count, opts);
        var key = row + "," + pos.col;
        if (next instanceof Map) next.set(key, cell);
        else next[key] = cell;
      });
      ws.data = next;
    }
    ws.row_heights = shiftRowMap(ws.row_heights, op, at, count);
    ws.filters = shiftRowMap(ws.filters, op, at, count);
    if (Array.isArray(ws.hidden_rows)) {
      ws.hidden_rows = ws.hidden_rows
        .map(function (r) { return mapRow(r, op, at, count); })
        .filter(function (r) { return r !== null; });
    }
    ws.merged_cells = shiftRangeList(ws.merged_cells, op, at, count, "start_row", "end_row");
    ws.conditional_formats = shiftRangeList(ws.conditional_formats, op, at, count, "start_row", "end_row");
    ws.array_formulas = shiftRangeList(ws.array_formulas, op, at, count, "start_row", "end_row");
    ws.tables = shiftRangeList(ws.tables, op, at, count, "start_row", "end_row");
    (ws.array_formulas || []).forEach(function (af) {
      if (af && typeof af.formula === "string") af.formula = shiftFormula(af.formula, op, at, count, opts);
    });
    if (ws.validations && typeof ws.validations === "object") {
      var validations = {};
      Object.keys(ws.validations).forEach(function (key) {
        var pos = parseKey(key);
        if (!pos) return;
        var row = mapRow(pos.row, op, at, count);
        if (row === null) return;
        var rule = Object.assign({}, ws.validations[key]);
        ["list_source", "list_expression"].forEach(function (field) {
          if (typeof rule[field] === "string") {
            rule[field] = shiftRefs(rule[field], op, at, count,
              { currentSheet: targetName, targetSheet: targetName, formula: false });
          }
        });
        validations[row + "," + pos.col] = rule;
      });
      ws.validations = validations;
    }
    if (Array.isArray(ws.charts)) {
      ws.charts.forEach(function (chart) { shiftChart(chart, op, at, count, targetName); });
    }
    ws.comments = shiftObjectKeys(ws.comments, op, at, count);
    ws.hyperlinks = shiftObjectKeys(ws.hyperlinks, op, at, count);
    ws.rich_text = shiftObjectKeys(ws.rich_text, op, at, count);
    if (typeof ws.autofilter === "string") {
      ws.autofilter = shiftRefs(ws.autofilter, op, at, count,
        { currentSheet: targetName, targetSheet: targetName, formula: false });
    }
    if (Array.isArray(ws.print_areas)) {
      ws.print_areas = ws.print_areas.map(function (area) {
        return shiftRefs(area, op, at, count,
          { currentSheet: targetName, targetSheet: targetName, formula: false });
      }).filter(function (area) { return area.indexOf("#REF!") < 0; });
    }
    if (typeof ws.frozen_rows === "number") {
      if (op === "insert" && at < ws.frozen_rows) ws.frozen_rows += Number(count) || 1;
      else if (op === "delete" && at < ws.frozen_rows) {
        ws.frozen_rows = Math.max(0, ws.frozen_rows - Math.min((Number(count) || 1), ws.frozen_rows - at));
      }
    }
    return ws;
  }

  /** Rewrites formulas on other worksheets that explicitly name targetName. */
  function shiftCrossSheetFormulas(ws, targetName, op, at, count) {
    if (!ws || !ws.data) return ws;
    var opts = { currentSheet: ws.name || "", targetSheet: targetName, formula: true };
    var applyCell = function (cell) {
      if (!cell) return;
      if (cell.formula != null) cell.formula = shiftFormula(cell.formula, op, at, count, opts);
      else if (typeof cell.value === "string" && cell.value.charAt(0) === "=") {
        cell.value = shiftFormula(cell.value, op, at, count, opts);
      }
    };
    if (ws.data instanceof Map) ws.data.forEach(applyCell);
    else Object.keys(ws.data).forEach(function (key) { applyCell(ws.data[key]); });
    return ws;
  }

  window.GBSheetRowShift = {
    MAX_ROWS: MAX_ROWS,
    parseKey: parseKey,
    mapRow: mapRow,
    mapRange: mapRange,
    rebasePoint: rebasePoint,
    rebaseSelection: rebaseSelection,
    shiftRefs: shiftRefs,
    shiftFormula: shiftFormula,
    shiftCell: shiftCell,
    shiftWorksheet: shiftWorksheet,
    shiftCrossSheetFormulas: shiftCrossSheetFormulas,
  };
})(typeof window !== "undefined" ? window : globalThis);
