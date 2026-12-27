"use strict";

/*
 * #4717 — bounded validation for the additive Project timeline
 * `gantt_geometry` payload. Rejects malformed, duplicate, non-finite or
 * unbounded records so the UI only renders geometry the server contract can
 * produce; callers fall back to the legacy Gantt renderer on null.
 */
(function (root) {
  var MAX_ROWS = 200;
  var MAX_DAYS = 400;
  var MAX_BANDS = 400;
  var MAX_DEPENDENCIES = 4000;
  var MAX_COORD = 10000000;
  var MAX_PX_PER_DAY = 1000;
  var MAX_ROW_HEIGHT = 1000;
  var MAX_TEXT = 4096;
  var MAX_LAG = 1000000;
  var MAX_DAY = 100000000;
  var MAX_U32 = 4294967295;
  var ZOOMS = { day: true, week: true, month: true, quarter: true };
  var PX_PER_DAY = { day: 40, week: 18, month: 6, quarter: 2 };
  var KIND_CODE = {
    finish_to_start: "FS",
    start_to_start: "SS",
    finish_to_finish: "FF",
    start_to_finish: "SF"
  };
  var INVALID = {};

  function isObject(value) {
    return !!value && typeof value === "object" && !Array.isArray(value);
  }
  function finite(value) {
    return typeof value === "number" && isFinite(value);
  }
  function positive(value) {
    return finite(value) && value > 0;
  }
  function nonNegative(value) {
    return finite(value) && value >= 0;
  }
  function integerIn(value, min, max) {
    return finite(value) && Math.floor(value) === value &&
      value >= min && value <= max;
  }
  function text(value, maxLength) {
    return typeof value === "string" && value.length <= (maxLength || MAX_TEXT);
  }
  function coordinate(value) {
    return finite(value) && Math.abs(value) <= MAX_COORD;
  }
  function color(raw) {
    if (!isObject(raw)) return null;
    if (!integerIn(raw.r, 0, 255) || !integerIn(raw.g, 0, 255) ||
        !integerIn(raw.b, 0, 255) || !integerIn(raw.a, 0, 255)) return null;
    return { r: raw.r, g: raw.g, b: raw.b, a: raw.a };
  }
  function normalizeBar(raw) {
    if (raw === undefined || raw === null) return null;
    if (!isObject(raw)) return INVALID;
    if (!integerIn(raw.start_day, -MAX_DAY, MAX_DAY) ||
        !integerIn(raw.end_day, -MAX_DAY, MAX_DAY) ||
        raw.end_day < raw.start_day) return INVALID;
    if (!coordinate(raw.x_css_px) || !positive(raw.width_css_px) ||
        raw.width_css_px > MAX_COORD || typeof raw.critical !== "boolean") return INVALID;
    var fill = color(raw.fill);
    if (!fill) return INVALID;
    return {
      start_day: raw.start_day,
      end_day: raw.end_day,
      x_css_px: raw.x_css_px,
      width_css_px: raw.width_css_px,
      critical: raw.critical,
      fill: fill
    };
  }
  function normalizeMilestone(raw) {
    if (raw === undefined || raw === null) return null;
    if (!isObject(raw)) return INVALID;
    if (!integerIn(raw.day, -MAX_DAY, MAX_DAY) ||
        !coordinate(raw.x_css_px) || !positive(raw.size_css_px) ||
        raw.size_css_px > MAX_ROW_HEIGHT ||
        typeof raw.visible !== "boolean" || typeof raw.critical !== "boolean") return INVALID;
    var fill = color(raw.fill);
    if (!fill) return INVALID;
    return {
      day: raw.day,
      x_css_px: raw.x_css_px,
      size_css_px: raw.size_css_px,
      visible: raw.visible,
      critical: raw.critical,
      fill: fill
    };
  }
  function normalizeRow(raw) {
    if (!isObject(raw) || !integerIn(raw.uid, 1, MAX_U32)) return null;
    if (!text(raw.name) || !integerIn(raw.depth, 0, MAX_TEXT) ||
        !coordinate(raw.top_css_px) || !positive(raw.height_css_px) ||
        raw.height_css_px > MAX_ROW_HEIGHT || !text(raw.accessible_label)) return null;
    var bar = normalizeBar(raw.bar);
    var baseline = normalizeBar(raw.baseline_bar);
    var milestone = normalizeMilestone(raw.milestone);
    if (bar === INVALID || baseline === INVALID || milestone === INVALID) return null;
    return {
      uid: raw.uid,
      name: raw.name,
      depth: raw.depth,
      top_css_px: raw.top_css_px,
      height_css_px: raw.height_css_px,
      bar: bar,
      baseline_bar: baseline,
      milestone: milestone,
      accessible_label: raw.accessible_label
    };
  }
  function normalizeBand(raw, startDay, endDay, totalWidth) {
    if (!isObject(raw) || !integerIn(raw.start_day, startDay, endDay) ||
        !integerIn(raw.end_day, startDay, endDay) || raw.end_day < raw.start_day ||
        typeof raw.working !== "boolean" || typeof raw.holiday !== "boolean") return null;
    if (!coordinate(raw.x_css_px) || !positive(raw.width_css_px) ||
        raw.width_css_px > MAX_COORD) return null;
    if (raw.x_css_px < -0.01 || raw.x_css_px + raw.width_css_px > totalWidth + 0.01) return null;
    return {
      start_day: raw.start_day,
      end_day: raw.end_day,
      working: raw.working,
      holiday: raw.holiday,
      x_css_px: raw.x_css_px,
      width_css_px: raw.width_css_px
    };
  }
  function normalizeEndpoint(raw, rowUids) {
    if (!isObject(raw) || !integerIn(raw.predecessor_uid, 1, MAX_U32) ||
        !integerIn(raw.successor_uid, 1, MAX_U32)) return null;
    if (!rowUids[raw.predecessor_uid] || !rowUids[raw.successor_uid]) return null;
    if (typeof raw.kind !== "string" || !Object.prototype.hasOwnProperty.call(KIND_CODE, raw.kind)) return null;
    if (raw.code !== KIND_CODE[raw.kind]) return null;
    if (!coordinate(raw.from_x_css_px) || !coordinate(raw.from_y_css_px) ||
        !coordinate(raw.to_x_css_px) || !coordinate(raw.to_y_css_px)) return null;
    if (!integerIn(raw.lag_days, -MAX_LAG, MAX_LAG)) return null;
    return {
      predecessor_uid: raw.predecessor_uid,
      successor_uid: raw.successor_uid,
      kind: raw.kind,
      code: raw.code,
      from_x_css_px: raw.from_x_css_px,
      from_y_css_px: raw.from_y_css_px,
      to_x_css_px: raw.to_x_css_px,
      to_y_css_px: raw.to_y_css_px,
      lag_days: raw.lag_days
    };
  }

  function normalize(raw) {
    if (!isObject(raw)) return null;
    if (typeof raw.zoom !== "string" || !ZOOMS[raw.zoom] ||
        !positive(raw.px_per_day) || raw.px_per_day > MAX_PX_PER_DAY) return null;
    if (!integerIn(raw.effective_start_day, -MAX_DAY, MAX_DAY) ||
        !integerIn(raw.effective_end_day, -MAX_DAY, MAX_DAY) ||
        raw.effective_end_day < raw.effective_start_day) return null;
    var span = raw.effective_end_day - raw.effective_start_day + 1;
    if (span < 1 || span > MAX_DAYS || !Array.isArray(raw.rows) ||
        raw.rows.length > MAX_ROWS || !Array.isArray(raw.working_bands) ||
        raw.working_bands.length === 0 || raw.working_bands.length > MAX_BANDS ||
        !Array.isArray(raw.dependency_endpoints) ||
        raw.dependency_endpoints.length > MAX_DEPENDENCIES) return null;
    if (!integerIn(raw.rendered_days, 1, MAX_DAYS) || raw.rendered_days !== span) return null;
    if (!integerIn(raw.rendered_rows, 0, MAX_ROWS) || raw.rendered_rows !== raw.rows.length) return null;

    var rows = [];
    var rowUids = Object.create(null);
    for (var i = 0; i < raw.rows.length; i += 1) {
      var row = normalizeRow(raw.rows[i]);
      if (!row || rowUids[row.uid]) return null;
      rowUids[row.uid] = row;
      rows.push(row);
    }

    var totalWidth = span * raw.px_per_day;
    var bands = [];
    for (var b = 0; b < raw.working_bands.length; b += 1) {
      var band = normalizeBand(raw.working_bands[b], raw.effective_start_day, raw.effective_end_day, totalWidth);
      if (!band) return null;
      if (bands.length) {
        var previous = bands[bands.length - 1];
        if (band.start_day <= previous.end_day) return null;
      }
      bands.push(band);
    }

    var endpoints = [];
    for (var d = 0; d < raw.dependency_endpoints.length; d += 1) {
      var endpoint = normalizeEndpoint(raw.dependency_endpoints[d], rowUids);
      if (!endpoint) return null;
      endpoints.push(endpoint);
    }

    var normalized = {
      zoom: raw.zoom,
      px_per_day: raw.px_per_day,
      effective_start_day: raw.effective_start_day,
      effective_end_day: raw.effective_end_day,
      rendered_days: raw.rendered_days,
      rendered_rows: raw.rendered_rows,
      rows: rows,
      working_bands: bands,
      dependency_endpoints: endpoints,
      span_days: span,
      total_width_css_px: totalWidth
    };
    Object.defineProperty(normalized, "_rowUids", { value: rowUids, enumerable: false });
    return normalized;
  }

  var ns = {
    MAX_ROWS: MAX_ROWS,
    MAX_DAYS: MAX_DAYS,
    MAX_BANDS: MAX_BANDS,
    MAX_DEPENDENCIES: MAX_DEPENDENCIES,
    MAX_COORD: MAX_COORD,
    MAX_PX_PER_DAY: MAX_PX_PER_DAY,
    MAX_ROW_HEIGHT: MAX_ROW_HEIGHT,
    MAX_TEXT: MAX_TEXT,
    MAX_DAY: MAX_DAY,
    MAX_U32: MAX_U32,
    normalize: normalize
  };
  root.ProjectGanttGeometryNormalize = ns;
})(typeof window !== "undefined" ? window : globalThis);
