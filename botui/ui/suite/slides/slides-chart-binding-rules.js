"use strict";
/*
 * #4842 — browser-side mirror of the shared Rust chart binding planner.
 *
 * The Rust function `plan_chart_binding_updates` is the authority and compiles
 * to WASM (chart-binding-wasm). This dependency-free script is the fallback
 * used when the worker/WASM is unavailable and the worker's own fallback; it
 * implements the exact same deterministic rules and `gb-chart-binding-v1` text
 * protocol. A preview never reports a saved edit.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSlidesChartBindingRules = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var MAX_CELLS = 10000;
  var MAX_COL = 16383;
  var MAX_ROW = 1048575;
  var HEADER = "gb-chart-binding-v1";

  function nearlyEqual(a, b) {
    return Number.isFinite(a) && Number.isFinite(b) && Math.abs(a - b) <= 1e-9;
  }
  function columnLetters(col) {
    var n = col + 1;
    var out = "";
    while (n > 0) {
      var rem = (n - 1) % 26;
      out = String.fromCharCode(65 + rem) + out;
      n = Math.floor((n - 1) / 26);
    }
    return out;
  }
  function cellReference(row, col) {
    return columnLetters(col) + (row + 1);
  }
  function parseCell(raw) {
    var text = String(raw || "").trim();
    if (!text) return null;
    var letters = "";
    var digits = "";
    var sawDigit = false;
    for (var i = 0; i < text.length; i += 1) {
      var ch = text.charAt(i);
      if (ch === "$") continue;
      if (/[A-Za-z]/.test(ch) && !sawDigit) letters += ch.toUpperCase();
      else if (/[0-9]/.test(ch)) { sawDigit = true; digits += ch; }
      else return null;
    }
    if (!letters || !digits || letters.length > 3) return null;
    var col = 0;
    for (var j = 0; j < letters.length; j += 1) {
      col = col * 26 + (letters.charCodeAt(j) - 64);
      if (!Number.isSafeInteger(col)) return null;
    }
    col -= 1;
    var row = parseInt(digits, 10) - 1;
    if (col < 0 || col > MAX_COL || !Number.isFinite(row) || row < 0 || row > MAX_ROW) return null;
    return { row: row, col: col };
  }
  function canonicalCellReference(raw) {
    var parsed = parseCell(raw);
    return parsed ? cellReference(parsed.row, parsed.col) : null;
  }
  function parseFormula(formula) {
    var expression = String(formula || "").trim().replace(/^=/, "").trim();
    if (!expression) return { error: "empty formula" };
    var sheet = null;
    var range;
    if (expression.charAt(0) === "'") {
      var name = "";
      var index = 1;
      var closed = false;
      var after = expression.slice(1);
      var i = 0;
      while (i < after.length) {
        var ch = after.charAt(i);
        if (ch === "'") {
          if (after.charAt(i + 1) === "'") { name += "'"; i += 2; continue; }
          index = i;
          closed = true;
          break;
        }
        name += ch;
        i += 1;
      }
      if (!closed) return { error: "unterminated quoted sheet name" };
      var tail = after.slice(index + 1).replace(/^\s+/, "");
      if (tail.charAt(0) !== "!") return { error: "quoted sheet name is not followed by !" };
      sheet = name;
      range = tail.slice(1).trim();
    } else if (expression.indexOf("!") >= 0) {
      var at = expression.lastIndexOf("!");
      var rawSheet = expression.slice(0, at).trim();
      if (!rawSheet || rawSheet.indexOf("!") >= 0) return { error: "invalid sheet prefix" };
      sheet = rawSheet;
      range = expression.slice(at + 1).trim();
    } else {
      range = expression;
    }
    if (!range || range.indexOf("!") >= 0) return { error: "binding range is not a contiguous A1 reference" };
    var parts = range.split(":");
    if (parts.length > 2) return { error: "binding range has more than two endpoints" };
    var start = parseCell(parts[0]);
    var end = parseCell(parts.length > 1 ? parts[1] : parts[0]);
    if (!start || !end) return { error: "invalid range endpoint" };
    var cells = [];
    if (start.row === end.row && start.col === end.col) {
      cells.push(cellReference(start.row, start.col));
    } else if (start.col === end.col) {
      var lo = Math.min(start.row, end.row);
      var hi = Math.max(start.row, end.row);
      for (var row = lo; row <= hi; row += 1) {
        cells.push(cellReference(row, start.col));
        if (cells.length > MAX_CELLS) return { error: "binding range exceeds the cell limit" };
      }
    } else if (start.row === end.row) {
      var c0 = Math.min(start.col, end.col);
      var c1 = Math.max(start.col, end.col);
      for (var col = c0; col <= c1; col += 1) {
        cells.push(cellReference(start.row, col));
        if (cells.length > MAX_CELLS) return { error: "binding range exceeds the cell limit" };
      }
    } else {
      return { error: "binding range must be one row or one column" };
    }
    return { sheet: sheet, cells: cells };
  }
  function resolveSheet(workbook, sheetName) {
    var sheets = workbook && workbook.sheets ? workbook.sheets : {};
    if (sheetName !== null && sheetName !== undefined) {
      if (Object.prototype.hasOwnProperty.call(sheets, sheetName)) return { sheet: sheetName, cells: sheets[sheetName] };
      var matches = Object.keys(sheets).filter(function (key) { return key.toLowerCase() === sheetName.toLowerCase(); });
      if (matches.length === 1) return { sheet: matches[0], cells: sheets[matches[0]] };
      return { error: matches.length > 1 ? "worksheet '" + sheetName + "' is ambiguous" : "worksheet '" + sheetName + "' is missing" };
    }
    var keys = Object.keys(sheets);
    if (keys.length !== 1) return { error: "series formula has no sheet and workbook does not have exactly one worksheet" };
    return { sheet: keys[0], cells: sheets[keys[0]] };
  }
  function refuse(chartId, seriesIndex, pointId, kind, detail) {
    return {
      status: "unsupported",
      refusal: {
        chart_id: chartId || "", series_index: seriesIndex === undefined ? null : seriesIndex,
        point_id: pointId === undefined ? null : pointId, kind: kind, detail: detail
      }
    };
  }
  function plan(charts, workbooks) {
    charts = Array.isArray(charts) ? charts : [];
    workbooks = workbooks || {};
    var cacheEdits = [];
    var cellEdits = {};
    var noops = [];
    var assignments = {};
    for (var ci = 0; ci < charts.length; ci += 1) {
      var chart = charts[ci] || {};
      var seriesPlans = [];
      var seriesList = Array.isArray(chart.series) ? chart.series : [];
      for (var si = 0; si < seriesList.length; si += 1) {
        var series = seriesList[si] || {};
        var ids = Array.isArray(series.point_ids) ? series.point_ids : [];
        var cached = Array.isArray(series.cached_values) ? series.cached_values : [];
        var desired = Array.isArray(series.desired_values) ? series.desired_values : [];
        if (ids.length !== cached.length || cached.length !== desired.length) {
          return refuse(chart.chart_id, series.series_index, null, "invalid_series", "series point ids, cached values and desired values have different lengths");
        }
        var changed = [];
        var seenIds = {};
        for (var i = 0; i < cached.length; i += 1) {
          var pointId = ids[i];
          if (Object.prototype.hasOwnProperty.call(seenIds, pointId) && !nearlyEqual(cached[i], desired[i])) {
            return refuse(chart.chart_id, series.series_index, pointId, "invalid_series", "duplicate point id makes the chart cache destination ambiguous");
          }
          seenIds[pointId] = true;
          if (!nearlyEqual(cached[i], desired[i])) {
            if (!Number.isFinite(cached[i]) || !Number.isFinite(desired[i])) {
              return refuse(chart.chart_id, series.series_index, pointId, "invalid_series", "changed point value is not finite");
            }
            changed.push(i);
          }
        }
        if (changed.length) seriesPlans.push({ series: series, changed: changed });
      }
      if (!seriesPlans.length) continue;
      var mappedBook = null;
      if (chart.workbook_part) {
        var workbook = workbooks[chart.workbook_part];
        if (!workbook) {
          return refuse(chart.chart_id, null, null, "missing_workbook", "embedded workbook part " + chart.workbook_part + " is missing");
        }
        mappedBook = workbook;
      }
      for (var sp = 0; sp < seriesPlans.length; sp += 1) {
        var currentPlan = seriesPlans[sp];
        var seriesObj = currentPlan.series;
        var mapped = null;
        if (mappedBook) {
          var formula = typeof seriesObj.formula === "string" ? seriesObj.formula.trim() : "";
          if (!formula) return refuse(chart.chart_id, seriesObj.series_index, null, "unsupported_binding", "linked series has no value formula");
          var parsed = parseFormula(formula);
          if (parsed.error) return refuse(chart.chart_id, seriesObj.series_index, null, "unsupported_binding", "unsupported binding formula '" + formula + "': " + parsed.error);
          if (parsed.cells.length !== seriesObj.cached_values.length) {
            return refuse(chart.chart_id, seriesObj.series_index, null, "missing_destination", "formula '" + formula + "' addresses " + parsed.cells.length + " cells for " + seriesObj.cached_values.length + " points");
          }
          var resolved = resolveSheet(mappedBook, parsed.sheet);
          if (resolved.error) return refuse(chart.chart_id, seriesObj.series_index, null, "missing_destination", resolved.error);
          mapped = { part: chart.workbook_part, sheet: resolved.sheet, cells: resolved.cells, refs: parsed.cells };
        }
        for (var k = 0; k < currentPlan.changed.length; k += 1) {
          var index = currentPlan.changed[k];
          var pid = seriesObj.point_ids[index];
          var oldValue = seriesObj.cached_values[index];
          var newValue = seriesObj.desired_values[index];
          cacheEdits.push({
            chart_id: chart.chart_id, series_index: seriesObj.series_index,
            point_id: pid, cached_value: oldValue, desired_value: newValue
          });
          if (!mapped) continue;
          var cell = mapped.refs[index];
          if (!cell) return refuse(chart.chart_id, seriesObj.series_index, pid, "missing_destination", "series point " + pid + " has no destination cell");
          if (!Object.prototype.hasOwnProperty.call(mapped.cells, cell)) {
            return refuse(chart.chart_id, seriesObj.series_index, pid, "missing_destination", "cell " + mapped.sheet + "!" + cell + " is missing from the embedded workbook");
          }
          var current = mapped.cells[cell];
          if (current === null || current === undefined) {
            return refuse(chart.chart_id, seriesObj.series_index, pid, "unverifiable_cell", "cell " + mapped.sheet + "!" + cell + " has no numeric value");
          }
          if (!Number.isFinite(current)) {
            return refuse(chart.chart_id, seriesObj.series_index, pid, "unverifiable_cell", "cell " + mapped.sheet + "!" + cell + " has a non-finite value");
          }
          var key = mapped.part + "\u0000" + mapped.sheet + "\u0000" + cell;
          if (assignments[key]) {
            if (!nearlyEqual(assignments[key].desired, newValue)) {
              return refuse(chart.chart_id, seriesObj.series_index, pid, "conflict", "shared cell " + mapped.sheet + "!" + cell + " is assigned " + newValue + " by " + chart.chart_id + " but " + assignments[key].desired + " by " + assignments[key].chart_id);
            }
          } else {
            assignments[key] = { desired: newValue, chart_id: chart.chart_id };
          }
          if (nearlyEqual(current, newValue)) {
            noops.push({
              chart_id: chart.chart_id, series_index: seriesObj.series_index, point_id: pid,
              workbook_part: mapped.part, sheet: mapped.sheet, cell: cell, value: newValue
            });
          } else if (nearlyEqual(current, oldValue)) {
            if (!cellEdits[key]) {
              cellEdits[key] = {
                workbook_part: mapped.part, sheet: mapped.sheet, cell: cell,
                expected_value: current, desired_value: newValue
              };
            }
          } else {
            return refuse(chart.chart_id, seriesObj.series_index, pid, "value_mismatch", "cell " + mapped.sheet + "!" + cell + " currently holds " + current + "; expected cached " + oldValue + " or requested " + newValue);
          }
        }
      }
    }
    var edits = Object.keys(cellEdits).sort().map(function (key) { return cellEdits[key]; });
    if (!cacheEdits.length && !edits.length) return { status: "unchanged" };
    cacheEdits.sort(function (a, b) {
      return String(a.chart_id) < String(b.chart_id) ? -1 : String(a.chart_id) > String(b.chart_id) ? 1 :
        a.series_index !== b.series_index ? a.series_index - b.series_index : a.point_id - b.point_id;
    });
    noops.sort(function (a, b) {
      if (a.chart_id !== b.chart_id) return a.chart_id < b.chart_id ? -1 : 1;
      if (a.series_index !== b.series_index) return a.series_index - b.series_index;
      if (a.point_id !== b.point_id) return a.point_id - b.point_id;
      var fields = ["workbook_part", "sheet", "cell"];
      for (var fi = 0; fi < fields.length; fi += 1) {
        var av = a[fields[fi]];
        var bv = b[fields[fi]];
        if (av !== bv) return av < bv ? -1 : 1;
      }
      return 0;
    });
    return { status: "staged", cache_edits: cacheEdits, cell_edits: edits, verified_noops: noops };
  }
  function sortedKeys(obj) {
    return Object.keys(obj || {}).sort();
  }
  function escapeField(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/%/g, "%25").replace(/\t/g, "%09").replace(/\n/g, "%0A").replace(/\r/g, "%0D");
  }
  function unescapeField(value) {
    return String(value || "").replace(/%0A/g, "\n").replace(/%0D/g, "\r")
      .replace(/%09/g, "\t").replace(/%25/g, "%");
  }
  function hexF64(value) {
    var view = new DataView(new ArrayBuffer(8));
    view.setFloat64(0, value, false);
    var out = "";
    for (var i = 0; i < 8; i += 1) out += view.getUint8(i).toString(16).padStart(2, "0");
    return out;
  }
  function parseHexF64(hex) {
    if (!/^[0-9a-f]{16}$/i.test(String(hex || ""))) return NaN;
    var view = new DataView(new ArrayBuffer(8));
    for (var i = 0; i < 8; i += 1) view.setUint8(i, parseInt(hex.slice(i * 2, i * 2 + 2), 16));
    return view.getFloat64(0, false);
  }
  function encodeRequest(charts, workbooks) {
    var out = HEADER + "\n";
    (charts || []).forEach(function (chart) {
      var series = Array.isArray(chart.series) ? chart.series : [];
      out += "C\t" + escapeField(chart.chart_id) + "\t" + series.length + "\t" + escapeField(chart.workbook_part || "") + "\n";
      series.forEach(function (item) {
        out += "S\t" + item.series_index + "\t" + (item.point_ids || []).join(",") + "\t" +
          (item.cached_values || []).map(hexF64).join(",") + "\t" +
          (item.desired_values || []).map(hexF64).join(",") + "\t" +
          escapeField(item.formula || "") + "\n";
      });
    });
    sortedKeys(workbooks).forEach(function (part) {
      var workbook = workbooks[part] || {};
      var sheets = workbook.sheets || {};
      out += "W\t" + escapeField(part) + "\t" + Object.keys(sheets).length + "\n";
      sortedKeys(sheets).forEach(function (sheet) {
        var cells = sheets[sheet] || {};
        out += "H\t" + escapeField(sheet) + "\t" + Object.keys(cells).length + "\n";
        sortedKeys(cells).forEach(function (cell) {
          var value = cells[cell];
          out += "B\t" + escapeField(cell) + "\t" + (value === null || value === undefined ? "" : hexF64(value)) + "\n";
        });
      });
    });
    return out;
  }
  function decodeRequest(text) {
    var lines = String(text || "").split("\n");
    if (lines[0] !== HEADER) return { error: "unsupported chart binding protocol" };
    var charts = [];
    var workbooks = {};
    var currentPart = null;
    var currentSheet = null;
    for (var i = 1; i < lines.length; i += 1) {
      var line = lines[i];
      if (!line) continue;
      var fields = line.split("\t");
      if (fields[0] === "C" && fields.length === 4) {
        charts.push({ chart_id: unescapeField(fields[1]), workbook_part: fields[3] ? unescapeField(fields[3]) : null, series: [] });
      } else if (fields[0] === "S" && fields.length === 6) {
        if (!charts.length) return { error: "series row before chart row" };
        var ids = fields[2] ? fields[2].split(",").map(Number) : [];
        var cached = fields[3] ? fields[3].split(",").map(parseHexF64) : [];
        var desired = fields[4] ? fields[4].split(",").map(parseHexF64) : [];
        if (cached.some(Number.isNaN) || desired.some(Number.isNaN)) return { error: "invalid number encoding" };
        charts[charts.length - 1].series.push({
          series_index: Number(fields[1]), point_ids: ids, cached_values: cached,
          desired_values: desired, formula: fields[5] ? unescapeField(fields[5]) : null
        });
      } else if (fields[0] === "W" && fields.length === 3) {
        currentPart = unescapeField(fields[1]);
        workbooks[currentPart] = { sheets: {} };
        currentSheet = null;
      } else if (fields[0] === "H" && fields.length === 3) {
        if (currentPart === null) return { error: "sheet row before workbook row" };
        currentSheet = unescapeField(fields[1]);
        workbooks[currentPart].sheets[currentSheet] = {};
      } else if (fields[0] === "B" && fields.length === 3) {
        if (currentPart === null) return { error: "cell row before workbook row" };
        if (currentSheet === null) return { error: "cell row before sheet row" };
        workbooks[currentPart].sheets[currentSheet][unescapeField(fields[1])] =
          fields[2] ? parseHexF64(fields[2]) : null;
      } else {
        return { error: "unknown chart binding row" };
      }
    }
    return { charts: charts, workbooks: workbooks };
  }
  function encodeOutcome(outcome) {
    if (!outcome) return "unchanged\n";
    if (outcome.status === "unchanged") return "unchanged\n";
    if (outcome.status === "unsupported") {
      var r = outcome.refusal || {};
      return "unsupported\t" + r.kind + "\t" + escapeField(r.chart_id || "") + "\t" +
        (r.series_index === null || r.series_index === undefined ? "" : r.series_index) + "\t" +
        (r.point_id === null || r.point_id === undefined ? "" : r.point_id) + "\t" +
        escapeField(r.detail || "") + "\n";
    }
    var out = "staged\n";
    (outcome.cache_edits || []).forEach(function (edit) {
      out += "C\t" + escapeField(edit.chart_id) + "\t" + edit.series_index + "\t" + edit.point_id + "\t" +
        hexF64(edit.cached_value) + "\t" + hexF64(edit.desired_value) + "\n";
    });
    (outcome.cell_edits || []).forEach(function (edit) {
      out += "E\t" + escapeField(edit.workbook_part) + "\t" + escapeField(edit.sheet) + "\t" +
        escapeField(edit.cell) + "\t" + hexF64(edit.expected_value) + "\t" + hexF64(edit.desired_value) + "\n";
    });
    (outcome.verified_noops || []).forEach(function (noop) {
      out += "N\t" + escapeField(noop.chart_id) + "\t" + noop.series_index + "\t" + noop.point_id + "\t" +
        escapeField(noop.workbook_part) + "\t" + escapeField(noop.sheet) + "\t" + escapeField(noop.cell) + "\t" +
        hexF64(noop.value) + "\n";
    });
    return out;
  }
  function planText(text) {
    var decoded = decodeRequest(text);
    if (decoded.error) {
      return encodeOutcome(refuse("", null, null, "unsupported_binding", decoded.error));
    }
    return encodeOutcome(plan(decoded.charts, decoded.workbooks));
  }
  function preview(charts, workbooks) {
    var books = workbooks || {};
    for (var i = 0; i < (charts || []).length; i += 1) {
      var chart = charts[i] || {};
      var series = Array.isArray(chart.series) ? chart.series : [];
      var changed = series.some(function (item) {
        return (item.cached_values || []).some(function (value, index) {
          return !nearlyEqual(value, (item.desired_values || [])[index]);
        });
      });
      if (changed && chart.workbook_part && !books[chart.workbook_part]) {
        return { status: "pending", verified: false, reason: "embedded-values-unavailable" };
      }
    }
    var result = plan(charts, books);
    result.verified = result.status !== "pending";
    return result;
  }
  return {
    MAX_BINDING_CELLS: MAX_CELLS,
    canonicalCellReference: canonicalCellReference,
    parseFormula: parseFormula,
    encodeRequest: encodeRequest,
    decodeRequest: decodeRequest,
    encodeOutcome: encodeOutcome,
    plan: plan,
    planText: planText,
    preview: preview
  };
});
