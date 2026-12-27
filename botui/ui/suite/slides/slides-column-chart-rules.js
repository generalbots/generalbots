"use strict";
/*
 * #4843 — browser-side mirror of the shared Rust column chart builder.
 *
 * The Rust function `build_column_chart` is the authority and compiles to WASM
 * (column-chart-wasm). This dependency-free script is the fallback used when
 * the worker/WASM is unavailable and the worker's own fallback; it implements
 * the exact same deterministic rules and `gb-column-chart-v1` text protocol.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSlidesColumnChartRules = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var HEADER = "gb-column-chart-v1";
  var SHEET_NAME = "Sheet1";
  var MAX_CATEGORIES = 100;
  var MAX_SERIES = 8;
  var MAX_TEXT_CHARS = 200;
  var MAX_ABS_VALUE = 1000000000000;
  var MAX_ABS_BOUNDS_PX = 1000000;
  var MAX_ABS_ROTATION = 360;
  var EMU_PER_PX = 12700;

  function diagnostic(code, message) {
    return { ok: false, code: code, message: message };
  }
  function charCount(text) {
    return Array.from(String(text)).length;
  }
  function normalizeNumber(value) {
    return value === 0 ? 0 : value;
  }
  function roundHalfAway(value) {
    return value < 0 ? -Math.floor(-value + 0.5) : Math.floor(value + 0.5);
  }
  function pxToEmu(value) {
    return Math.trunc(roundHalfAway(value * EMU_PER_PX));
  }
  function columnLetters(index) {
    var col = index + 1;
    var letters = [];
    while (col > 0) {
      var remainder = (col - 1) % 26;
      letters.push(String.fromCharCode(65 + remainder));
      col = Math.floor((col - 1) / 26);
    }
    return letters.reverse().join("");
  }
  function unusedId(used) {
    var list = Array.isArray(used) ? used : [];
    var id = 2;
    while (list.indexOf(id) >= 0) {
      id += 1;
      if (id > 0xffffffff) return null;
    }
    return id;
  }
  function checkedText(role, label, text, emptyCode, longCode) {
    var trimmed = String(text === null || text === undefined ? "" : text).trim();
    if (!trimmed) return diagnostic(emptyCode, role + " " + label + " is empty");
    if (charCount(trimmed) > MAX_TEXT_CHARS) {
      return diagnostic(longCode, role + " " + label + " exceeds " + MAX_TEXT_CHARS + " characters");
    }
    return { ok: true, value: trimmed };
  }
  function build(input) {
    var raw = input && typeof input === "object" ? input : {};
    var chartTypeRaw = String(raw.chart_type === null || raw.chart_type === undefined ? "" : raw.chart_type)
      .trim().toLowerCase();
    var chartType = chartTypeRaw;
    if (chartTypeRaw !== "column" && chartTypeRaw !== "clustered-column" &&
        chartTypeRaw !== "clustered_column" && chartTypeRaw !== "column-clustered") {
      var shown = chartTypeRaw || "(empty)";
      return diagnostic("unsupported-chart-family", "unsupported chart family: " + shown);
    } else {
      chartType = "column";
    }

    var title = String(raw.title === null || raw.title === undefined ? "" : raw.title).trim();
    if (charCount(title) > MAX_TEXT_CHARS) {
      return diagnostic("title-too-long", "chart title exceeds " + MAX_TEXT_CHARS + " characters");
    }

    var geometry = raw.geometry && typeof raw.geometry === "object" ? raw.geometry : {};
    var numbers = [geometry.x, geometry.y, geometry.width, geometry.height, geometry.rotation];
    if (numbers.some(function (value) {
      return typeof value !== "number" || !Number.isFinite(value);
    })) {
      return diagnostic("invalid-bounds", "chart geometry contains a non-finite value");
    }
    if (geometry.width <= 0 || geometry.height <= 0) {
      return diagnostic("invalid-bounds", "chart width and height must be positive");
    }
    if (Math.abs(geometry.x) > MAX_ABS_BOUNDS_PX || Math.abs(geometry.y) > MAX_ABS_BOUNDS_PX ||
        geometry.width > MAX_ABS_BOUNDS_PX || geometry.height > MAX_ABS_BOUNDS_PX) {
      return diagnostic("invalid-bounds", "chart geometry exceeds the " + MAX_ABS_BOUNDS_PX + " px limit");
    }
    if (Math.abs(geometry.rotation) > MAX_ABS_ROTATION) {
      return diagnostic("invalid-bounds", "chart rotation exceeds the " + MAX_ABS_ROTATION + " degree limit");
    }
    var normalizedGeometry = {
      x: normalizeNumber(geometry.x), y: normalizeNumber(geometry.y),
      width: normalizeNumber(geometry.width), height: normalizeNumber(geometry.height),
      rotation: normalizeNumber(geometry.rotation)
    };
    var bounds = {
      x_emu: pxToEmu(normalizedGeometry.x), y_emu: pxToEmu(normalizedGeometry.y),
      width_emu: pxToEmu(normalizedGeometry.width), height_emu: pxToEmu(normalizedGeometry.height)
    };

    var rawCategories = Array.isArray(raw.categories) ? raw.categories : [];
    if (!rawCategories.length) return diagnostic("empty-categories", "chart needs at least one category");
    if (rawCategories.length > MAX_CATEGORIES) {
      return diagnostic("too-many-categories", "chart has " + rawCategories.length +
        " categories (limit " + MAX_CATEGORIES + ")");
    }
    var categories = [];
    var categoryCells = [];
    for (var ci = 0; ci < rawCategories.length; ci += 1) {
      var checked = checkedText("category", String(ci + 1), rawCategories[ci],
        "empty-category", "category-too-long");
      if (!checked.ok) return checked;
      var cell = "A" + (ci + 2);
      categoryCells.push(cell);
      categories.push({ index: ci, label: checked.value, cell: cell });
    }
    var lastRow = rawCategories.length + 1;
    var categoryFormula = SHEET_NAME + "!$A$2:$A$" + lastRow;

    var rawSeries = Array.isArray(raw.series) ? raw.series : [];
    if (!rawSeries.length) return diagnostic("empty-series", "chart needs at least one series");
    if (rawSeries.length > MAX_SERIES) {
      return diagnostic("too-many-series", "chart has " + rawSeries.length +
        " series (limit " + MAX_SERIES + ")");
    }
    var series = [];
    for (var si = 0; si < rawSeries.length; si += 1) {
      var rawSeriesItem = rawSeries[si] && typeof rawSeries[si] === "object" ? rawSeries[si] : {};
      var rawName = String(rawSeriesItem.name === null || rawSeriesItem.name === undefined
        ? "" : rawSeriesItem.name).trim();
      var name = rawName || ("Series " + (si + 1));
      if (charCount(name) > MAX_TEXT_CHARS) {
        return diagnostic("series-name-too-long",
          "series " + (si + 1) + " name exceeds " + MAX_TEXT_CHARS + " characters");
      }
      var rawValues = Array.isArray(rawSeriesItem.values) ? rawSeriesItem.values : [];
      if (rawValues.length !== rawCategories.length) {
        return diagnostic("mismatched-series-length", "series '" + name + "' has " +
          rawValues.length + " values for " + rawCategories.length + " categories");
      }
      var values = [];
      for (var vi = 0; vi < rawValues.length; vi += 1) {
        var value = rawValues[vi];
        if (typeof value !== "number" || !Number.isFinite(value)) {
          return diagnostic("non-finite-value",
            "series '" + name + "' value " + (vi + 1) + " is not finite");
        }
        if (Math.abs(value) > MAX_ABS_VALUE) {
          return diagnostic("value-out-of-range", "series '" + name + "' value " + (vi + 1) +
            " exceeds " + MAX_ABS_VALUE + " in magnitude");
        }
        values.push(normalizeNumber(value));
      }
      var column = columnLetters(si + 1);
      var nameCell = column + "1";
      var valueCells = [];
      for (var row = 2; row <= lastRow; row += 1) valueCells.push(column + row);
      series.push({
        index: si, name: name, name_cell: nameCell,
        value_formula: SHEET_NAME + "!$" + column + "$2:$" + column + "$" + lastRow,
        value_cells: valueCells, values: values
      });
    }
    var lastColumn = columnLetters(rawSeries.length);
    return {
      ok: true,
      plan: {
        chart_type: chartType, title: title, sheet_name: SHEET_NAME,
        category_formula: categoryFormula, category_cells: categoryCells,
        categories: categories, series: series, used_range: "A1:" + lastColumn + lastRow,
        geometry: normalizedGeometry, bounds: bounds
      }
    };
  }

  function escapeField(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/%/g, "%25").replace(/\t/g, "%09").replace(/\n/g, "%0A").replace(/\r/g, "%0D");
  }
  function unescapeResult(value) {
    var text = String(value === null || value === undefined ? "" : value);
    if (text.indexOf("%") < 0) return { ok: true, value: text };
    for (var i = 0; i < text.length; i += 1) {
      if (text.charAt(i) !== "%") continue;
      if (!/^[0-9a-f]{2}$/i.test(text.slice(i + 1, i + 3))) {
        return { ok: false, error: "invalid escape" };
      }
      i += 2;
    }
    try {
      return { ok: true, value: decodeURIComponent(text) };
    } catch (error) {
      return { ok: false, error: "invalid escaped text" };
    }
  }
  function unescapeField(value) {
    var result = unescapeResult(value);
    return result.ok ? result.value : String(value === null || value === undefined ? "" : value);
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
  function parseHexList(value) {
    if (!value) return { ok: true, values: [] };
    var parts = String(value).split(",");
    var values = [];
    for (var i = 0; i < parts.length; i += 1) {
      if (!/^[0-9a-f]{16}$/i.test(parts[i])) return { ok: false, error: "invalid number encoding" };
      values.push(parseHexF64(parts[i]));
    }
    return { ok: true, values: values };
  }
  function encodeRequest(input) {
    var raw = input && typeof input === "object" ? input : {};
    var geometry = raw.geometry && typeof raw.geometry === "object" ? raw.geometry : {};
    var categories = Array.isArray(raw.categories) ? raw.categories : [];
    var series = Array.isArray(raw.series) ? raw.series : [];
    var out = HEADER + "\n";
    out += "T\t" + escapeField(raw.chart_type || "") + "\n";
    out += "N\t" + escapeField(raw.title || "") + "\n";
    out += "G\t" + hexF64(geometry.x) + "\t" + hexF64(geometry.y) + "\t" +
      hexF64(geometry.width) + "\t" + hexF64(geometry.height) + "\t" +
      hexF64(geometry.rotation) + "\n";
    categories.forEach(function (category) {
      out += "C\t" + escapeField(category) + "\n";
    });
    series.forEach(function (item) {
      var entry = item && typeof item === "object" ? item : {};
      var values = Array.isArray(entry.values) ? entry.values : [];
      out += "S\t" + escapeField(entry.name || "") + "\t" +
        values.map(hexF64).join(",") + "\n";
    });
    return out;
  }
  function decodeRequest(text) {
    var lines = String(text || "").split(/\r?\n/);
    if (lines[0] !== HEADER) return { error: "unsupported column chart protocol" };
    var chartType = null;
    var title = null;
    var geometry = null;
    var categories = [];
    var series = [];
    for (var i = 1; i < lines.length; i += 1) {
      var line = lines[i];
      if (!line) continue;
      var fields = line.split("\t");
      var tag = fields[0];
      if (tag === "T") {
        if (fields.length !== 2 || chartType !== null) return { error: "malformed chart type row" };
        var typeField = unescapeResult(fields[1]);
        if (!typeField.ok) return { error: typeField.error };
        chartType = typeField.value;
      } else if (tag === "N") {
        if (fields.length !== 2 || title !== null) return { error: "malformed chart title row" };
        var titleField = unescapeResult(fields[1]);
        if (!titleField.ok) return { error: titleField.error };
        title = titleField.value;
      } else if (tag === "G") {
        if (fields.length !== 6 || geometry !== null) return { error: "malformed chart bounds row" };
        for (var slot = 1; slot <= 5; slot += 1) {
          if (!/^[0-9a-f]{16}$/i.test(fields[slot])) {
            return { error: "invalid number encoding" };
          }
        }
        var parsed = [1, 2, 3, 4, 5].map(function (index) { return parseHexF64(fields[index]); });
        geometry = { x: parsed[0], y: parsed[1], width: parsed[2], height: parsed[3], rotation: parsed[4] };
      } else if (tag === "C") {
        if (fields.length !== 2) return { error: "malformed category row" };
        var category = unescapeResult(fields[1]);
        if (!category.ok) return { error: category.error };
        categories.push(category.value);
      } else if (tag === "S") {
        if (fields.length !== 3) return { error: "malformed series row" };
        var seriesName = unescapeResult(fields[1]);
        if (!seriesName.ok) return { error: seriesName.error };
        var values = parseHexList(fields[2]);
        if (!values.ok) return { error: values.error };
        series.push({ name: seriesName.value, values: values.values });
      } else {
        return { error: "unknown column chart row" };
      }
    }
    return {
      chart_type: chartType === null ? "" : chartType,
      title: title === null ? "" : title,
      categories: categories,
      series: series,
      geometry: geometry === null ? { x: 0, y: 0, width: 0, height: 0, rotation: 0 } : geometry
    };
  }
  function encodeOutcome(result) {
    if (!result || result.ok !== true) {
      var failure = result || {};
      return "refused\t" + (failure.code || "malformed-encoding") + "\t" +
        escapeField(failure.message || "") + "\n";
    }
    var plan = result.plan || {};
    var out = "ok\n";
    out += "T\t" + escapeField(plan.chart_type) + "\n";
    out += "N\t" + escapeField(plan.title) + "\n";
    out += "G\t" + hexF64(plan.geometry.x) + "\t" + hexF64(plan.geometry.y) + "\t" +
      hexF64(plan.geometry.width) + "\t" + hexF64(plan.geometry.height) + "\t" +
      hexF64(plan.geometry.rotation) + "\t" + plan.bounds.x_emu + "\t" + plan.bounds.y_emu + "\t" +
      plan.bounds.width_emu + "\t" + plan.bounds.height_emu + "\n";
    out += "A\t" + escapeField(plan.category_formula) + "\n";
    out += "R\t" + escapeField(plan.sheet_name) + "\t" + escapeField(plan.used_range) + "\n";
    (plan.categories || []).forEach(function (category) {
      out += "C\t" + category.index + "\t" + escapeField(category.label) + "\t" +
        escapeField(category.cell) + "\n";
    });
    (plan.series || []).forEach(function (item) {
      out += "S\t" + item.index + "\t" + escapeField(item.name) + "\t" +
        escapeField(item.name_cell) + "\t" + escapeField(item.value_formula) + "\t" +
        escapeField((item.value_cells || []).join(",")) + "\t" +
        (item.values || []).map(hexF64).join(",") + "\n";
    });
    return out;
  }
  function planText(text) {
    var decoded = decodeRequest(text);
    if (decoded.error) {
      return encodeOutcome(diagnostic("malformed-encoding", decoded.error));
    }
    return encodeOutcome(build(decoded));
  }
  function decodeOutcome(text) {
    var lines = String(text || "").split(/\r?\n/);
    if (String(lines[0] || "").indexOf("refused\t") === 0) {
      var fields = String(lines[0]).split("\t");
      return { ok: false, code: fields[1] || "malformed-encoding", message: unescapeField(fields[2] || "") };
    }
    if (lines[0] !== "ok") return { ok: false, code: "malformed-encoding", message: "malformed outcome" };
    var plan = { categories: [], series: [] };
    for (var i = 1; i < lines.length; i += 1) {
      var line = lines[i];
      if (!line) continue;
      var cells = line.split("\t");
      if (cells[0] === "T") plan.chart_type = unescapeField(cells[1]);
      else if (cells[0] === "N") plan.title = unescapeField(cells[1]);
      else if (cells[0] === "A") plan.category_formula = unescapeField(cells[1]);
      else if (cells[0] === "G") {
        var values = [1, 2, 3, 4, 5].map(function (slot) { return parseHexF64(cells[slot]); });
        plan.geometry = { x: values[0], y: values[1], width: values[2], height: values[3], rotation: values[4] };
        plan.bounds = {
          x_emu: Number(cells[6]), y_emu: Number(cells[7]),
          width_emu: Number(cells[8]), height_emu: Number(cells[9])
        };
      } else if (cells[0] === "R") {
        plan.sheet_name = unescapeField(cells[1]);
        plan.used_range = unescapeField(cells[2]);
      } else if (cells[0] === "C") {
        plan.categories.push({
          index: Number(cells[1]), label: unescapeField(cells[2]), cell: unescapeField(cells[3])
        });
      } else if (cells[0] === "S") {
        var parsedValues = parseHexList(cells[6]);
        plan.series.push({
          index: Number(cells[1]), name: unescapeField(cells[2]),
          name_cell: unescapeField(cells[3]), value_formula: unescapeField(cells[4]),
          value_cells: unescapeField(cells[5]) ? unescapeField(cells[5]).split(",") : [],
          values: parsedValues.values || []
        });
      }
    }
    plan.category_cells = plan.categories.map(function (category) { return category.cell; });
    return { ok: true, plan: plan };
  }
  return {
    HEADER: HEADER,
    SHEET_NAME: SHEET_NAME,
    MAX_CATEGORIES: MAX_CATEGORIES,
    MAX_SERIES: MAX_SERIES,
    MAX_TEXT_CHARS: MAX_TEXT_CHARS,
    MAX_ABS_VALUE: MAX_ABS_VALUE,
    MAX_ABS_BOUNDS_PX: MAX_ABS_BOUNDS_PX,
    MAX_ABS_ROTATION: MAX_ABS_ROTATION,
    EMU_PER_PX: EMU_PER_PX,
    unusedId: unusedId,
    build: build,
    encodeRequest: encodeRequest,
    decodeRequest: decodeRequest,
    encodeOutcome: encodeOutcome,
    planText: planText,
    decodeOutcome: decodeOutcome,
    outcomeFromText: decodeOutcome
  };
});
