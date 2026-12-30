"use strict";
/*
 * #4828 — bounded GBGR1 render geometry codec for Project Gantt.
 * Mirrors botooxml::gantt_render_codec.rs: strict request/output bounds,
 * fixed-point milli-CSS-pixel geometry, stable row UIDs/order and typed
 * error codes. No DOM, network or mutation is available.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("./project-gantt-wasm-codec.js"));
  } else {
    root.ProjectGanttWasmRenderCodec = factory(root.ProjectGanttWasmCodec);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (base) {
  "use strict";
  if (!base) throw new Error("project-gantt-wasm-render-codec requires codec module");
  var PROTOCOL_VERSION = base.PROTOCOL_VERSION;
  var MAX_MESSAGE_BYTES = base.MAX_MESSAGE_BYTES;
  var MAX_RENDER_RESPONSE_BYTES = 32 * 1024;
  var MAX_HOLIDAYS = base.MAX_HOLIDAYS;
  var MAX_RENDER_TASKS = 400;
  var MAX_RENDER_DEPENDENCIES = 1000;
  var MAX_NAME_BYTES = 256;
  var MAX_LABEL_BYTES = 1024;
  var MAX_REASON_BYTES = base.MAX_REASON_BYTES;
  var MAX_DAY = base.MAX_DAY;
  var MAX_SAFE = 9007199254740991;
  var MAX_U32 = base.MAX_U32;
  var CodecError = base.CodecError;
  var utf8Encode = base.utf8Encode;
  var utf8Decode = base.utf8Decode;
  var hexEncode = base.hexEncode;
  var hexDecode = base.hexDecode;

  function integer(value, min, max, code) {
    if (typeof value !== "number" || !isFinite(value) ||
        Math.floor(value) !== value || value < min || value > max) {
      throw new CodecError(code || "malformed_encoding");
    }
    return value;
  }
  function parseInteger(value, min, max) {
    if (typeof value !== "string" || !/^-?[0-9]+$/.test(value)) {
      throw new CodecError("malformed_encoding");
    }
    var number = Number(value);
    if (!isFinite(number) || Math.floor(number) !== number ||
        number < min || number > max) throw new CodecError("malformed_encoding");
    return number;
  }
  function isObject(value) {
    return !!value && typeof value === "object" && !Array.isArray(value);
  }
  function asBytes(input) {
    if (typeof input === "string") return utf8Encode(input);
    if (input && typeof input === "object") {
      if (Object.prototype.toString.call(input) === "[object ArrayBuffer]") {
        return new Uint8Array(input);
      }
      if (typeof ArrayBuffer !== "undefined" && ArrayBuffer.isView &&
          ArrayBuffer.isView(input)) {
        return new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
      }
    }
    throw new CodecError("malformed_encoding");
  }
  function field(parts, index, prefix) {
    if (index >= parts.length || parts[index].indexOf(prefix) !== 0) {
      throw new CodecError("malformed_encoding");
    }
    return parts[index].slice(prefix.length);
  }
  function flagField(value) {
    if (value === "0") return false;
    if (value === "1") return true;
    throw new CodecError("malformed_encoding");
  }
  function renderDay(value) {
    return integer(value, -MAX_DAY, MAX_DAY, "malformed_encoding");
  }
  function renderFlag(value) { return value === true ? "1" : "0"; }
  function renderConstraint(task) {
    var raw = task.constraint;
    if (raw === undefined || raw === null || raw === "" || raw === "none") return "none";
    if (typeof raw !== "string") throw new CodecError("malformed_encoding");
    if (raw === "as_soon_as_possible") return raw;
    if (raw.indexOf("must_start_on:") === 0) {
      return "must_start_on:" + parseInteger(raw.slice(14), -MAX_DAY, MAX_DAY);
    }
    if (raw.indexOf("unsupported:") === 0) {
      if (hexDecode(raw.slice(12)).length > MAX_REASON_BYTES) {
        throw new CodecError("too_large");
      }
      return raw;
    }
    throw new CodecError("malformed_encoding");
  }
  function encodeRenderTask(task) {
    if (!isObject(task)) throw new CodecError("malformed_encoding");
    var uid = integer(task.uid, 1, MAX_U32);
    var nameBytes = utf8Encode(typeof task.name === "string" ? task.name : "");
    if (nameBytes.length > MAX_NAME_BYTES) throw new CodecError("too_large");
    var baseline = task.baseline || null;
    if (baseline !== null && !isObject(baseline)) {
      throw new CodecError("malformed_encoding");
    }
    return [
      uid, hexEncode(nameBytes), renderDay(task.start_day), renderDay(task.end_day),
      renderFlag(task.is_milestone === true), renderFlag(task.is_critical === true),
      baseline ? renderDay(baseline.start_day) : "",
      baseline ? renderDay(baseline.end_day) : "",
      task.actual_start_day == null ? "" : renderDay(task.actual_start_day),
      task.actual_end_day == null ? "" : renderDay(task.actual_end_day),
      task.parent_uid == null ? "" : integer(task.parent_uid, 1, MAX_U32),
      integer(task.depth === undefined ? 0 : task.depth, 0, MAX_U32),
      renderConstraint(task)
    ].join(";");
  }
  function encodeRenderDependency(dep) {
    if (!isObject(dep)) throw new CodecError("malformed_encoding");
    var kind = dep.kind || dep.code;
    if (kind === "finish_to_start") kind = "FS";
    else if (kind === "start_to_start") kind = "SS";
    else if (kind === "finish_to_finish") kind = "FF";
    else if (kind === "start_to_finish") kind = "SF";
    if (["FS", "SS", "FF", "SF"].indexOf(kind) < 0) {
      throw new CodecError("malformed_encoding");
    }
    var lag = dep.lag_days === undefined ? 0 : dep.lag_days;
    integer(lag, -2147483648, 2147483647, "malformed_encoding");
    return integer(dep.predecessor_uid, 1, MAX_U32) + ":" +
      integer(dep.successor_uid, 1, MAX_U32) + ":" + kind + ":" + lag;
  }
  function encodeRenderRequest(schedule, viewRequest) {
    if (!isObject(schedule) || !isObject(viewRequest)) {
      throw new CodecError("malformed_encoding");
    }
    var tasks = Array.isArray(schedule.tasks) ? schedule.tasks : [];
    var deps = Array.isArray(schedule.dependencies) ? schedule.dependencies : [];
    var rawCollapsed = viewRequest.collapsed_uids || [];
    if (!Array.isArray(rawCollapsed)) throw new CodecError("malformed_encoding");
    if (tasks.length > MAX_RENDER_TASKS || deps.length > MAX_RENDER_DEPENDENCIES ||
        rawCollapsed.length > MAX_RENDER_TASKS) throw new CodecError("too_large");
    var collapsedMap = Object.create(null);
    rawCollapsed.forEach(function (uid) {
      collapsedMap[integer(uid, 1, MAX_U32)] = true;
    });
    var collapsed = Object.keys(collapsedMap).map(Number)
      .sort(function (a, b) { return a - b; });
    var calendar = schedule.calendar || {};
    var weekdays = calendar.working_weekdays || calendar.workingWeekdays ||
      [true, true, true, true, true, false, false];
    if (!Array.isArray(weekdays) || weekdays.length !== 7) {
      throw new CodecError("malformed_encoding");
    }
    var bits = weekdays.map(function (working) {
      if (typeof working !== "boolean") throw new CodecError("malformed_encoding");
      return working ? "1" : "0";
    }).join("");
    var rawHolidays = calendar.holidays || [];
    if (!Array.isArray(rawHolidays)) throw new CodecError("malformed_encoding");
    if (rawHolidays.length > MAX_HOLIDAYS) throw new CodecError("too_large");
    var holidayMap = Object.create(null);
    rawHolidays.forEach(function (day) { holidayMap[renderDay(day)] = true; });
    var holidays = Object.keys(holidayMap).map(Number)
      .sort(function (a, b) { return a - b; }).join(",");
    var zoom = viewRequest.zoom === undefined ? "day" : String(viewRequest.zoom);
    if (["day", "week", "month", "quarter"].indexOf(zoom) < 0) {
      throw new CodecError("malformed_encoding");
    }
    var rowHeight = viewRequest.row_height_css_px === undefined
      ? 36 : viewRequest.row_height_css_px;
    if (typeof rowHeight !== "number" || !isFinite(rowHeight)) {
      throw new CodecError("malformed_encoding");
    }
    var rowMilli = integer(Math.round(rowHeight * 1000),
      -1000000000, 1000000000, "malformed_encoding");
    var defaulted = function (name, fallback) {
      return viewRequest[name] === undefined ? fallback : viewRequest[name];
    };
    var view = [
      renderDay(defaulted("visible_start_day", 0)),
      renderDay(defaulted("visible_end_day", 0)), zoom, rowMilli,
      integer(defaulted("first_visible_row", 0), 0, 1000000),
      integer(defaulted("visible_rows", 40), 0, 1000000),
      integer(defaulted("date_margin_days", 1), -1000000, 1000000),
      integer(defaulted("row_margin", 1), 0, 1000000),
      integer(defaulted("max_days", 120), 0, 1000000),
      integer(defaulted("max_rows", 80), 0, 1000000)
    ].join(":");
    var parts = ["GBGR1", "view=" + view];
    if (collapsed.length > 0) parts.push("collapsed=" + collapsed.join(","));
    parts.push("calendar=" + bits + ":" + holidays);
    tasks.forEach(function (task) { parts.push("task=" + encodeRenderTask(task)); });
    deps.forEach(function (dep) { parts.push("dep=" + encodeRenderDependency(dep)); });
    var bytes = utf8Encode(parts.join("|") + "\n");
    if (bytes.length > MAX_MESSAGE_BYTES) throw new CodecError("too_large");
    return bytes;
  }
  function decodeFill(fields, offset) {
    return { r: parseInteger(fields[offset], 0, 255),
      g: parseInteger(fields[offset + 1], 0, 255),
      b: parseInteger(fields[offset + 2], 0, 255),
      a: parseInteger(fields[offset + 3], 0, 255) };
  }
  function decodeRenderBar(value) {
    if (value === "none") return null;
    var f = value.split(":");
    if (f.length !== 9) throw new CodecError("malformed_encoding");
    return { start_day: parseInteger(f[0], -MAX_DAY, MAX_DAY),
      end_day: parseInteger(f[1], -MAX_DAY, MAX_DAY),
      x_milli_css_px: parseInteger(f[2], -MAX_SAFE, MAX_SAFE),
      width_milli_css_px: parseInteger(f[3], 1, MAX_SAFE),
      critical: flagField(f[4]), fill: decodeFill(f, 5) };
  }
  function decodeRenderMilestone(value) {
    if (value === "none") return null;
    var f = value.split(":");
    if (f.length !== 9) throw new CodecError("malformed_encoding");
    return { day: parseInteger(f[0], -MAX_DAY, MAX_DAY),
      x_milli_css_px: parseInteger(f[1], -MAX_SAFE, MAX_SAFE),
      size_milli_css_px: parseInteger(f[2], 1, MAX_SAFE),
      visible: flagField(f[3]), critical: flagField(f[4]), fill: decodeFill(f, 5) };
  }
  function decodeHexText(value, maxBytes) {
    if (value.length > maxBytes * 2) throw new CodecError("too_large");
    var bytes = hexDecode(value);
    if (bytes.length > maxBytes) throw new CodecError("too_large");
    return utf8Decode(bytes);
  }
  function decodeRenderResponse(input) {
    var bytes = asBytes(input);
    if (bytes.length > MAX_RENDER_RESPONSE_BYTES) throw new CodecError("too_large");
    var text = utf8Decode(bytes);
    if (text.slice(-1) === "\n") text = text.slice(0, -1);
    var parts = text.split("|");
    if (parts[0] !== "GBGR1") throw new CodecError("malformed_encoding");
    if (parts[1] === "status=error") {
      if (parts.length !== 3) throw new CodecError("malformed_encoding");
      var code = field(parts, 2, "code=");
      if (!/^[a-z0-9_]+$/.test(code)) throw new CodecError("malformed_encoding");
      throw new CodecError(code);
    }
    if (parts[1] !== "status=ok" || parts.length < 8) {
      throw new CodecError("malformed_encoding");
    }
    var zoom = field(parts, 2, "zoom=");
    if (["day", "week", "month", "quarter"].indexOf(zoom) < 0) {
      throw new CodecError("malformed_encoding");
    }
    var pxPerDayMilli = parseInteger(field(parts, 3, "px_per_day_milli="), 1, MAX_SAFE);
    var effectiveStart = parseInteger(
      field(parts, 4, "effective_start_day="), -MAX_DAY, MAX_DAY);
    var effectiveEnd = parseInteger(
      field(parts, 5, "effective_end_day="), -MAX_DAY, MAX_DAY);
    if (effectiveEnd < effectiveStart) throw new CodecError("malformed_encoding");
    var renderedDays = parseInteger(field(parts, 6, "rendered_days="), 0, 1000000);
    var renderedRows = parseInteger(field(parts, 7, "rendered_rows="), 0, 1000000);
    var rows = [], bands = [], dependencies = [], bandDays = 0;
    for (var i = 8; i < parts.length; i += 1) {
      var part = parts[i];
      if (part.indexOf("row=") === 0) {
        var r = part.slice(4).split(";");
        if (r.length !== 9) throw new CodecError("malformed_encoding");
        rows.push({
          uid: parseInteger(r[0], 1, MAX_U32),
          name: decodeHexText(r[1], MAX_NAME_BYTES),
          depth: parseInteger(r[2], 0, MAX_U32),
          top_milli_css_px: parseInteger(r[3], -MAX_SAFE, MAX_SAFE),
          height_milli_css_px: parseInteger(r[4], 1, MAX_SAFE),
          bar: decodeRenderBar(r[5]), baseline_bar: decodeRenderBar(r[6]),
          milestone: decodeRenderMilestone(r[7]),
          accessible_label: decodeHexText(r[8], MAX_LABEL_BYTES) });
      } else if (part.indexOf("band=") === 0) {
        var b = part.slice(5).split(":");
        if (b.length !== 6) throw new CodecError("malformed_encoding");
        var bandStart = parseInteger(b[0], -MAX_DAY, MAX_DAY);
        var bandEnd = parseInteger(b[1], -MAX_DAY, MAX_DAY);
        if (bandEnd < bandStart) throw new CodecError("malformed_encoding");
        bandDays += bandEnd - bandStart + 1;
        bands.push({ start_day: bandStart, end_day: bandEnd,
          working: flagField(b[2]), holiday: flagField(b[3]),
          x_milli_css_px: parseInteger(b[4], -MAX_SAFE, MAX_SAFE),
          width_milli_css_px: parseInteger(b[5], 1, MAX_SAFE) });
      } else if (part.indexOf("dep=") === 0) {
        var d = part.slice(4).split(":");
        if (d.length !== 8) throw new CodecError("malformed_encoding");
        var depCode = d[2];
        if (["FS", "SS", "FF", "SF"].indexOf(depCode) < 0) {
          throw new CodecError("malformed_encoding");
        }
        dependencies.push({
          predecessor_uid: parseInteger(d[0], 1, MAX_U32),
          successor_uid: parseInteger(d[1], 1, MAX_U32),
          code: depCode, kind: depCode === "FS" ? "finish_to_start"
            : depCode === "SS" ? "start_to_start"
              : depCode === "FF" ? "finish_to_finish" : "start_to_finish",
          from_x_milli_css_px: parseInteger(d[3], -MAX_SAFE, MAX_SAFE),
          from_y_milli_css_px: parseInteger(d[4], -MAX_SAFE, MAX_SAFE),
          to_x_milli_css_px: parseInteger(d[5], -MAX_SAFE, MAX_SAFE),
          to_y_milli_css_px: parseInteger(d[6], -MAX_SAFE, MAX_SAFE),
          lag_days: parseInteger(d[7], -2147483648, 2147483647) });
      } else throw new CodecError("malformed_encoding");
    }
    if (rows.length !== renderedRows || bandDays !== renderedDays) {
      throw new CodecError("malformed_encoding");
    }
    return { ok: true, zoom: zoom, px_per_day_milli: pxPerDayMilli,
      effective_start_day: effectiveStart, effective_end_day: effectiveEnd,
      rendered_days: renderedDays, rendered_rows: renderedRows, rows: rows,
      working_bands: bands, dependency_endpoints: dependencies };
  }
  return {
    PROTOCOL_VERSION: PROTOCOL_VERSION,
    MAX_MESSAGE_BYTES: MAX_MESSAGE_BYTES,
    MAX_RENDER_RESPONSE_BYTES: MAX_RENDER_RESPONSE_BYTES,
    MAX_HOLIDAYS: MAX_HOLIDAYS,
    MAX_RENDER_TASKS: MAX_RENDER_TASKS,
    MAX_RENDER_DEPENDENCIES: MAX_RENDER_DEPENDENCIES,
    MAX_DAY: MAX_DAY,
    MAX_U32: MAX_U32,
    encodeRenderRequest: encodeRenderRequest,
    decodeRenderResponse: decodeRenderResponse
  };
});
