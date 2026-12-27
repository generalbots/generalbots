"use strict";
(function () {
  // Bounded reads keep chart previews responsive on sparse/large ranges.
  const MAX_RANGE_ROWS = 50000;
  const MAX_RANGE_CELLS = 100000;
  function activeSheetIndex() {
    if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") {
      const index = Number(window.SheetCore.wsIndex());
      if (isFinite(index) && index >= 0) return Math.floor(index);
    }
    try { const parsed = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10); if (!isNaN(parsed) && parsed >= 0) return parsed; } catch (_) {}
    return 0;
  }
  function normalizeSheetName(name) {
    if (name == null) return null;
    let text = String(name).trim();
    if (!text) return null;
    if (text.charAt(0) === "'" && text.charAt(text.length - 1) === "'") text = text.slice(1, -1).replace(/''/g, "'");
    return text;
  }
  function readCell(ws, row, col) {
    if (!ws) return "";
    const key = row + "," + col, sources = [ws.data, ws.cells];
    for (let i = 0; i < sources.length; i++) {
      const data = sources[i];
      if (!data) continue;
      const stored = data instanceof Map ? data.get(key) : data[key];
      if (stored == null) continue;
      if (typeof stored !== "object") return stored;
      if (stored.value != null) return stored.value;
      if (stored.v != null) return stored.v;
      if (stored.formula) return stored.formula;
    }
    return "";
  }
  function cellValue(row, col, sheetName) {
    const wanted = normalizeSheetName(sheetName), sheet = window.__LOADED_SHEET;
    const wsIndex = activeSheetIndex();
    const activeSheet = sheet && sheet.worksheets && sheet.worksheets[wsIndex];
    const activeName = activeSheet && activeSheet.name ? String(activeSheet.name) : "";
    const sameSheet = !wanted || (activeName !== "" && wanted.toLowerCase() === activeName.toLowerCase());
    if (sameSheet) {
      const grid = window.SheetCore && window.SheetCore.getGrid ? window.SheetCore.getGrid() : null;
      if (grid && grid.cells) {
        const fromMap = grid.cells instanceof Map ? grid.cells.get(row + "," + col) : grid.cells[row + "," + col];
        if (fromMap && fromMap.value != null) return fromMap.value;
        if (fromMap && fromMap.formula) return fromMap.formula;
      }
    }
    if (sheet && sheet.worksheets) {
      let target = wsIndex;
      if (wanted) {
        target = -1;
        for (let i = 0; i < sheet.worksheets.length; i++) {
          const ws = sheet.worksheets[i];
          if (ws && ws.name && String(ws.name).toLowerCase() === wanted.toLowerCase()) {
            target = i;
            break;
          }
        }
        if (target < 0) return "";
      }
      const value = readCell(sheet.worksheets[target], row, col);
      if (value !== "") return value;
    }
    return "";
  }
  function parseRef(ref) {
    if (typeof ref !== "string") return null;
    const cleaned = ref.replace(/\$/g, "").trim();
    const match = /^([A-Za-z]{1,3})([0-9]+)$/.exec(cleaned);
    if (!match) return null;
    let col = 0;
    const letters = match[1].toUpperCase();
    for (let i = 0; i < letters.length; i++) col = col * 26 + (letters.charCodeAt(i) - 64);
    const row = parseInt(match[2], 10);
    return (row < 1 || row > 1048576 || col > 16384) ? null : { col: col - 1, row: row - 1 };
  }
  function splitSheetPrefix(text) {
    const raw = text.trim();
    if (raw.charAt(0) === "'") {
      let name = "";
      let i = 1;
      let closed = false;
      while (i < raw.length) {
        if (raw.charAt(i) === "'" && raw.charAt(i + 1) === "'") {
          name += "'";
          i += 2;
          continue;
        }
        if (raw.charAt(i) === "'") {
          closed = true;
          break;
        }
        name += raw.charAt(i);
        i += 1;
      }
      if (!closed) return null;
      const rest = raw.slice(i + 1).trim();
      if (rest.charAt(0) !== "!") return null;
      return { sheet: name, ref: rest.slice(1) };
    }
    const bang = raw.indexOf("!");
    if (bang >= 0) return { sheet: raw.slice(0, bang).trim(), ref: raw.slice(bang + 1) };
    return { sheet: null, ref: raw };
  }
  function parseRange(text) {
    if (typeof text !== "string") return null;
    const split = splitSheetPrefix(text.trim());
    if (!split) return null;
    const refs = split.ref.split(":");
    if (refs.length !== 2) return null;
    const start = parseRef(refs[0]), end = parseRef(refs[1]);
    if (!start || !end) return null;
    return { sheet: split.sheet, start: { row: Math.min(start.row, end.row), col: Math.min(start.col, end.col) }, end: { row: Math.max(start.row, end.row), col: Math.max(start.col, end.col) } };
  }
  function rangeCells(range) {
    if (!range) return 0;
    return (range.end.row - range.start.row + 1) * (range.end.col - range.start.col + 1);
  }
  function rangeTooLarge(range) {
    if (!range) return false;
    return (range.end.row - range.start.row + 1) > MAX_RANGE_ROWS || rangeCells(range) > MAX_RANGE_CELLS;
  }
  function splitAreas(text) {
    if (typeof text !== "string") return [];
    const areas = [];
    let start = 0;
    let inQuotes = false;
    for (let i = 0; i < text.length; i++) {
      const ch = text.charAt(i);
      if (ch === "'") {
        if (inQuotes && text.charAt(i + 1) === "'") {
          i += 1;
          continue;
        }
        inQuotes = !inQuotes;
      } else if (ch === "," && !inQuotes) {
        areas.push(text.slice(start, i));
        start = i + 1;
      }
    }
    areas.push(text.slice(start));
    return areas.map(function (area) { return area.trim(); }).filter(function (area) { return area !== ""; });
  }
  function isNumeric(value) {
    if (value === "" || value === null || typeof value === "boolean") return false;
    return Number.isFinite(Number(value));
  }
  function clamp(value, low, high) {
    let out = value;
    if (Number.isFinite(low) && out < low) out = low;
    if (Number.isFinite(high) && out > high) out = high;
    return out;
  }
  function boundsOf(options) {
    const src = options || {};
    function bound(raw) {
      if (raw == null) return NaN;
      if (typeof raw === "string" && raw.trim() === "") return NaN;
      const numeric = Number(raw);
      return Number.isFinite(numeric) ? numeric : NaN;
    }
    return { low: bound(src.min), high: bound(src.max) };
  }
  function colName(index) {
    let n = Number(index) + 1;
    let out = "";
    while (n > 0) {
      const r = (n - 1) % 26;
      out = String.fromCharCode(65 + r) + out;
      n = Math.floor((n - 1) / 26);
    }
    return out;
  }
  function quotedSheetName(name) {
    const text = String(name || "");
    if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(text)) return text;
    return "'" + text.replace(/'/g, "''") + "'";
  }
  function rangeRef(sheet, r0, c0, r1, c1) {
    const start = "$" + colName(c0) + "$" + (r0 + 1);
    const end = "$" + colName(c1) + "$" + (r1 + 1);
    const body = r0 === r1 && c0 === c1 ? start : start + ":" + end;
    return (sheet ? quotedSheetName(sheet) + "!" : "") + body;
  }
  function refKey(value) {
    return String(value == null ? "" : value).replace(/\$/g, "").replace(/'/g, "").trim().toUpperCase();
  }
  function refArea(value) {
    const split = splitSheetPrefix(String(value == null ? "" : value).trim());
    if (!split) return { sheet: "", cells: refKey(value).replace(/\s+/g, "") };
    const sheet = normalizeSheetName(split.sheet);
    return { sheet: sheet ? String(sheet).toLowerCase() : "", cells: split.ref.replace(/\$/g, "").replace(/\s+/g, "").toUpperCase() };
  }
  // Match a persisted picker seriesConfig range against the canonical
  // definition reference. Unqualified picker refs (B2:B4) must match the
  // sheet-qualified definition (Sheet1!$B$2:$B$4), and older picker payloads
  // posted header-inclusive refs (B1:B4) while the definition excludes the
  // header row.
  function sameSeriesRef(configured, valuesRef, nameRef) {
    if (!configured || !valuesRef) return true;
    const cfgAreas = splitAreas(String(configured)).map(refArea);
    const liveAreas = splitAreas(String(valuesRef)).map(refArea);
    if (cfgAreas.length === liveAreas.length && cfgAreas.every(function (area, index) {
      const live = liveAreas[index];
      return area.cells === live.cells &&
        (!area.sheet || !live.sheet || area.sheet === live.sheet);
    })) return true;
    if (cfgAreas.length !== 1 || liveAreas.length !== 1) return false;
    const cfg = parseSeriesRange(String(configured));
    const live = parseSeriesRange(String(valuesRef));
    if (!cfg || !live) return false;
    if (cfg.sheet && live.sheet && String(normalizeSheetName(cfg.sheet)).toLowerCase() !==
      String(normalizeSheetName(live.sheet)).toLowerCase()) return false;
    if (cfg.start.col !== live.start.col || cfg.end.col !== live.end.col || cfg.end.row !== live.end.row) return false;
    if (cfg.start.row + 1 !== live.start.row) return false;
    const named = nameRef ? parseSeriesRange(String(nameRef)) : null;
    return !named || (named.start.row === cfg.start.row && named.start.col === cfg.start.col);
  }
  function transposeModel(labels, series) {
    if (!series.length) return { labels: labels, series: series };
    const nextSeries = labels.map(function (labelText, rowIndex) {
      return {
        label: labelText || String(rowIndex + 1),
        data: series.map(function (item) { return item.data ? item.data[rowIndex] : null; }),
      };
    });
    return {
      labels: series.map(function (item, index) { return item.label || ("Series " + (index + 1)); }),
      series: nextSeries,
    };
  }
  function bindRange(text, options) {
    if (typeof text !== "string") return { range: text || "", labels: [], series: [] };
    const areas = splitAreas(text);
    if (areas.length > 1) {
      let total = 0;
      for (let i = 0; i < areas.length; i++) {
        const range = parseSeriesRange(areas[i]);
        if (!range) continue;
        total += rangeCells(range);
        if (rangeTooLarge(range) || total > MAX_RANGE_CELLS) {
          return { range: text, labels: [], series: [], tooLarge: true, truncated: true, limit: MAX_RANGE_CELLS };
        }
      }
      const combined = { range: text, labels: [], series: [] };
      areas.forEach(function (area) {
        const part = bindSingleRange(area, options);
        const numeric = (part.series || []).filter(function (series) {
          return (series.data || []).some(function (value) { return value != null; });
        });
        if (!numeric.length) return;
        numeric.forEach(function (series) { combined.series.push(series); });
        if (!combined.labels.length && part.labels && part.labels.length) combined.labels = part.labels;
      });
      return combined;
    }
    return bindSingleRange(text, options);
  }
  function bindSingleRange(text, options) {
    const opts = options || {};
    const range = parseSeriesRange(text);
    if (!range) return { range: text || "", labels: [], series: [] };
    if (rangeTooLarge(range)) {
      return { range: text || "", labels: [], series: [], tooLarge: true, truncated: true, limit: MAX_RANGE_CELLS };
    }
    const read = opts.readCell || cellValue;
    const rowCount = range.end.row - range.start.row + 1;
    const labelColumnIsData = (function () {
      // A single column is always the data candidate. With more than one
      // column, a text value below the header row marks the first column as
      // categories; a text only in the top row is a series header instead.
      if (range.start.col === range.end.col) return true;
      if (opts.labelColumn === false) return true;
      if (opts.labelColumn === true) return false;
      for (let r = range.start.row + 1; r <= range.end.row; r++) {
        const value = read(r, range.start.col, range.sheet);
        if (value !== "" && !isNumeric(value)) return false;
      }
      return true;
    })();
    const firstDataCol = labelColumnIsData ? range.start.col : range.start.col + 1;
    if (firstDataCol > range.end.col) return { range: text, labels: [], series: [] };
    let firstRowHasHeader = (function () {
      for (let c = firstDataCol; c <= range.end.col; c++) {
        const value = read(range.start.row, c, range.sheet);
        if (value !== "" && !isNumeric(value)) return true;
      }
      return false;
    })();
    if (opts.header === true) firstRowHasHeader = true;
    else if (opts.header === false) firstRowHasHeader = false;
    const firstDataRow = range.start.row + (firstRowHasHeader ? 1 : 0);
    const labels = [];
    const rows = [];
    for (let r = firstDataRow; r <= range.end.row; r++) {
      if (labelColumnIsData) labels.push(String(r + 1));
      else {
        const raw = read(r, range.start.col, range.sheet);
        labels.push(raw === "" ? String(r + 1) : String(raw));
      }
      const row = [];
      for (let c = firstDataCol; c <= range.end.col; c++) {
        const raw = read(r, c, range.sheet);
        const numeric = Number(raw);
        // Source values stay immutable (#4212). Axis bounds are a viewport
        // concern applied by the renderer, never a rewrite of the data.
        row.push(raw === "" || !Number.isFinite(numeric) ? null : numeric);
      }
      rows.push(row);
    }
    const series = [];
    for (let c = firstDataCol; c <= range.end.col; c++) {
      const header = firstRowHasHeader ? String(read(range.start.row, c, range.sheet) || "") : "";
      series.push({
        label: header,
        data: rows.map(function (row) { return row[c - firstDataCol]; }),
        values_ref: rangeRef(range.sheet, firstDataRow, c, range.end.row, c),
        name_ref: firstRowHasHeader ? rangeRef(range.sheet, range.start.row, c, range.start.row, c) : "",
        categories_ref: labelColumnIsData ? "" : rangeRef(range.sheet, firstDataRow, range.start.col, range.end.row, range.start.col),
      });
    }
    return { range: text, labels: labels.slice(0, rowCount), series: series };
  }
  function numbers(values) {
    return (values || []).map(function (value) {
      const numeric = value == null || value === "" ? NaN : Number(value);
      return Number.isFinite(numeric) ? numeric : null;
    });
  }
  function parseSeriesRange(text) {
    if (typeof text !== "string") return null;
    const parsed = parseRange(text);
    if (parsed) return parsed;
    const split = splitSheetPrefix(text.trim());
    if (!split || split.ref.split(":").length !== 1) return null;
    const cell = parseRef(split.ref);
    return cell ? { sheet: split.sheet, start: cell, end: cell } : null;
  }
  function walkAreas(ref, visit) {
    let visited = 0;
    splitAreas(ref).forEach(function (area) {
      if (visited >= MAX_RANGE_CELLS) return;
      const range = parseSeriesRange(area);
      if (!range) return;
      for (let r = range.start.row; r <= range.end.row; r++) {
        for (let c = range.start.col; c <= range.end.col; c++) {
          if (visited >= MAX_RANGE_CELLS) return;
          visited += 1;
          if (visit(r, c, range.sheet) === false) return;
        }
      }
    });
  }
  function seriesRangeValues(ref, read = cellValue) {
    const values = [];
    walkAreas(ref, function (r, c, sheet) {
      const raw = read(r, c, sheet);
      const numeric = raw === "" || raw == null ? NaN : Number(raw);
      values.push(Number.isFinite(numeric) ? numeric : null);
    });
    return values;
  }
  function seriesRangeLabels(ref, read = cellValue, fillBlanks) {
    const labels = [];
    walkAreas(ref, function (r, c, sheet) {
      const raw = read(r, c, sheet);
      if (raw !== "" && raw != null) labels.push(String(raw));
      else if (fillBlanks) labels.push("");
    });
    return labels;
  }
  function rangeLabels(text) {
    return typeof text === "string" && text.trim() ? seriesRangeLabels(text, cellValue, true) : [];
  }
  function modelFromDefinition(def, read) {
    const definitions = (def.definition && def.definition.series) || [];
    if (!definitions.length) return null;
    const configs = (def.options && Array.isArray(def.options.seriesConfig)) ? def.options.seriesConfig
      : (Array.isArray(def.seriesConfig) ? def.seriesConfig : []);
    let labels = [];
    const series = [];
    definitions.forEach(function (item, index) {
      const existing = def.datasets && def.datasets[index];
      let data = item.values_ref ? seriesRangeValues(item.values_ref, read) : [];
      if (!data.length && (!read || !item.values_ref) && item.values?.length) data = numbers(item.values).filter(function (v) { return v != null; });
      if (!data.length && (!read || !item.values_ref) && existing) data = numbers(existing.data).filter(function (v) { return v != null; });
      if (!data.length && !read) return;
      const categories = item.categories_ref ? seriesRangeLabels(item.categories_ref, read, true) : (item.categories || []);
      if (!labels.length && categories.length) labels = categories.slice();
      const resolvedNames = item.name_ref ? seriesRangeLabels(item.name_ref, read) : [];
      const liveName = resolvedNames.length && String(resolvedNames[0]).trim() !== "" ? String(resolvedNames[0]).trim() : "";
      const config = configs[index];
      const configuredName = config && config.label && sameSeriesRef(config.values, item.values_ref, item.name_ref) ? String(config.label).trim() : "";
      series.push({
        label: configuredName || liveName || item.name || (existing && existing.label) || "",
        color: (existing && existing.color) || "",
        type: (existing && existing.type) || "auto",
        axis: (existing && existing.axis) || "primary",
        format: (existing && existing.format) || "",
        data: data,
      });
    });
    if (!series.length) return null;
    return { labels: labels.length ? labels : (def.labels || []).slice(), series: series };
  }
  function modelLiveData(def, read) {
    if (!def.data_range) return null;
    const bound = bindRange(def.data_range, { ...def.options, readCell: read });
    const live = read ? bound.series : (bound.series || []).filter(function (item) { return (item.data || []).some(function (value) { return value != null; }); });
    if (!live.length && !read) return null;
    let labels = def.label_range && String(def.label_range).trim() ? seriesRangeLabels(String(def.label_range), read, true) : [];
    if (!labels.some(function (label) { return String(label).trim() !== ""; })) labels = bound.labels && bound.labels.length ? bound.labels : (def.labels || []).slice();
    if (!def.datasets || !def.datasets.length) return { labels: labels, series: live };
    if (!read && live.length !== def.datasets.length) return null;
    return { labels: labels, series: live.map(function (item, index) {
      const existing = def.datasets[index] || {};
      return {
        label: existing.label || item.label || "",
        color: existing.color || "",
        type: existing.type || item.type || "auto",
        axis: existing.axis || item.axis || "primary",
        format: existing.format || item.format || "",
        data: item.data,
      };
    }) };
  }
  function model(definition, read) {
    const def = definition || {};
    const options = def.options || {};
    const bounds = boundsOf(options);
    const viewport = {
      low: Number.isFinite(bounds.low) ? bounds.low : null,
      high: Number.isFinite(bounds.high) ? bounds.high : null,
    };
    let labels = [];
    let series = [];
    let live = null;
    if (def.definition && def.definition.series && def.definition.series.length) {
      live = modelFromDefinition(def, read);
    }
    if (!live && def.data_range) live = modelLiveData(def, read);
    if (live) {
      labels = live.labels;
      series = live.series;
      if (options.transposed) {
        const transposed = transposeModel(labels, series);
        labels = transposed.labels;
        series = transposed.series;
      }
    } else if (def.datasets && def.datasets.length) {
      labels = (def.labels || []).slice();
      series = def.datasets.map(function (dataset) {
        return {
          label: dataset.label || "",
          color: dataset.color || "",
          type: dataset.type || "auto",
          axis: dataset.axis || "primary",
          format: dataset.format || "",
          // Keep source values immutable (#4212); options.min/max only bound
          // the viewport in the renderer.
          data: numbers(dataset.data),
        };
      });
      if (!labels.length && series.length) {
        const count = series[0].data.length;
        for (let i = 0; i < count; i++) labels.push(String(i + 1));
      }
    } else if (def.data_range) {
      const bound = bindRange(def.data_range, options);
      labels = bound.labels;
      series = bound.series;
    }
    const values = [];
    series.forEach(function (item) {
      item.data.forEach(function (value) {
        if (value != null) values.push(value);
      });
    });
    const extent = values.length
      ? { min: Math.min.apply(null, values), max: Math.max.apply(null, values) }
      : { min: 0, max: 0 };
    return {
      labels: labels,
      series: series,
      values: values,
      min: extent.min,
      max: extent.max,
      bounds: viewport,
      range: def.data_range || "",
    };
  }
  function stats(values) {
    const clean = numbers(values).filter(function (value) { return value != null; });
    if (!clean.length) return { count: 0, mean: 0, sd: 0, min: 0, max: 0 };
    const mean = clean.reduce(function (sum, value) { return sum + value; }, 0) / clean.length;
    const variance = clean.reduce(function (sum, value) { return sum + Math.pow(value - mean, 2); }, 0) / clean.length;
    return {
      count: clean.length,
      mean: mean,
      sd: Math.sqrt(variance),
      min: Math.min.apply(null, clean),
      max: Math.max.apply(null, clean),
    };
  }
  function quantile(sorted, probability) {
    if (!sorted.length) return 0;
    const position = (sorted.length - 1) * Math.max(0, Math.min(1, probability));
    const lower = Math.floor(position);
    const upper = Math.ceil(position);
    if (lower === upper) return sorted[lower];
    return sorted[lower] + (sorted[upper] - sorted[lower]) * (position - lower);
  }
  function fiveNumber(values) {
    const sorted = numbers(values).filter(function (value) { return value != null; }).slice().sort(function (a, b) { return a - b; });
    if (!sorted.length) return { min: 0, q1: 0, median: 0, q3: 0, max: 0, outliers: [] };
    const q1 = quantile(sorted, 0.25);
    const q3 = quantile(sorted, 0.75);
    const iqr = q3 - q1;
    const lowFence = q1 - 1.5 * iqr;
    const highFence = q3 + 1.5 * iqr;
    return {
      min: sorted.filter(function (value) { return value >= lowFence; })[0] != null
        ? sorted.filter(function (value) { return value >= lowFence; })[0] : sorted[0],
      q1: q1,
      median: quantile(sorted, 0.5),
      q3: q3,
      max: sorted.filter(function (value) { return value <= highFence; }).slice(-1)[0] != null
        ? sorted.filter(function (value) { return value <= highFence; }).slice(-1)[0] : sorted[sorted.length - 1],
      outliers: sorted.filter(function (value) { return value < lowFence || value > highFence; }),
    };
  }
  function regression(values) {
    const points = numbers(values).map(function (value, index) { return { x: index, y: value }; })
      .filter(function (point) { return point.y != null; });
    if (!points.length) return { slope: 0, intercept: 0, predict: function () { return 0; } };
    const count = points.length;
    const meanX = points.reduce(function (sum, point) { return sum + point.x; }, 0) / count;
    const meanY = points.reduce(function (sum, point) { return sum + point.y; }, 0) / count;
    let numerator = 0;
    let denominator = 0;
    points.forEach(function (point) {
      numerator += (point.x - meanX) * (point.y - meanY);
      denominator += Math.pow(point.x - meanX, 2);
    });
    const slope = denominator ? numerator / denominator : 0;
    const intercept = meanY - slope * meanX;
    return {
      slope: slope,
      intercept: intercept,
      predict: function (x) { return intercept + slope * x; },
    };
  }
  function exponential(values) {
    const points = numbers(values).map(function (value, index) { return { x: index, y: value }; })
      .filter(function (point) { return point.y != null && point.y > 0; });
    if (!points.length) return { predict: function () { return 0; } };
    const logs = points.map(function (point) { return point.y ? Math.log(point.y) : 0; });
    const linearFit = regression(logs);
    return { predict: function (x) { return Math.exp(linearFit.predict(x)); } };
  }
  function movingAverage(values, period) {
    const clean = numbers(values);
    const width = Math.max(2, Math.min(clean.length || 2, Math.floor(Number(period) || 3)));
    return clean.map(function (_, index) {
      const from = Math.max(0, index - width + 1);
      const windowValues = clean.slice(from, index + 1).filter(function (value) { return value != null; });
      if (!windowValues.length) return null;
      return windowValues.reduce(function (sum, value) { return sum + value; }, 0) / windowValues.length;
    });
  }
  window.SheetChartingData = {
    MAX_RANGE_ROWS: MAX_RANGE_ROWS,
    MAX_RANGE_CELLS: MAX_RANGE_CELLS,
    bindRange: bindRange,
    parseRange: parseRange, parseSeriesRange: parseSeriesRange,
    parseAreas: splitAreas,
    parseRef: parseRef,
    cellValue: cellValue,
    rangeLabels: rangeLabels,
    seriesRangeValues: seriesRangeValues,
    seriesRangeLabels: seriesRangeLabels,
    seriesRefMatches: sameSeriesRef,
    clamp: clamp,
    model: model,
    stats: stats,
    fiveNumber: fiveNumber,
    regression: regression,
    exponential: exponential,
    movingAverage: movingAverage,
  };
})();
