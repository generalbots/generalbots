"use strict";
/*
 * #4828 — bounded GBGP1/GBGR1 codecs for shared Project Gantt drag preview
 * and render geometry. Mirrors botooxml::gantt (bridge_gantt.rs,
 * gantt_render_codec.rs): strict bounds, stable refusal/error codes,
 * fixed-point milli-CSS-px render units and read-only applied=false previews.
 * Render codec methods delegate to project-gantt-wasm-render-codec.js so the
 * preview file stays bounded; in Node the two modules attach automatically.
 */
(function (root, factory) {
  "use strict";
  var api = factory();
  if (typeof module === "object" && module.exports) {
    module.exports = api;
    var renderApi = require("./project-gantt-wasm-render-codec.js");
    api.MAX_RENDER_RESPONSE_BYTES = renderApi.MAX_RENDER_RESPONSE_BYTES;
    api.MAX_RENDER_TASKS = renderApi.MAX_RENDER_TASKS;
    api.MAX_RENDER_DEPENDENCIES = renderApi.MAX_RENDER_DEPENDENCIES;
    api.encodeRenderRequest = renderApi.encodeRenderRequest;
    api.decodeRenderResponse = renderApi.decodeRenderResponse;
  } else {
    function missingRenderCodec() {
      var error = new api.CodecError("worker_unavailable");
      error.detail = "project-gantt-wasm-render-codec.js is not loaded";
      return error;
    }
    api.encodeRenderRequest = function (schedule, view) {
      var render = root.ProjectGanttWasmRenderCodec;
      if (!render) throw missingRenderCodec();
      return render.encodeRenderRequest(schedule, view);
    };
    api.decodeRenderResponse = function (input) {
      var render = root.ProjectGanttWasmRenderCodec;
      if (!render) throw missingRenderCodec();
      return render.decodeRenderResponse(input);
    };
    ["MAX_RENDER_RESPONSE_BYTES", "MAX_RENDER_TASKS", "MAX_RENDER_DEPENDENCIES"]
      .forEach(function (name) {
        Object.defineProperty(api, name, {
          configurable: true,
          enumerable: true,
          get: function () {
            var render = root.ProjectGanttWasmRenderCodec;
            return render ? render[name] : undefined;
          }
        });
      });
    root.ProjectGanttWasmCodec = api;
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var PROTOCOL_VERSION = 1;
  var MAX_MESSAGE_BYTES = 16 * 1024;
  var MAX_WORKER_OUTPUT_BYTES = 2048;
  var MAX_HOLIDAYS = 64;
  var MAX_REASON_BYTES = 256;
  var MAX_REASON_HEX_CHARS = 4096;
  var MAX_DAY = 100000000;
  var MAX_SAFE = 9007199254740991;
  var MAX_U32 = 4294967295;
  var HEX = "0123456789abcdef";

  function CodecError(code) {
    this.name = "CodecError";
    this.code = code || "malformed_encoding";
    this.message = this.code;
    if (Error.captureStackTrace) Error.captureStackTrace(this, CodecError);
  }
  CodecError.prototype = Object.create(Error.prototype);
  CodecError.prototype.constructor = CodecError;

  function codeOf(error) {
    return error && /^[a-z0-9_-]+$/.test(String(error.code || ""))
      ? String(error.code) : "malformed_encoding";
  }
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
  function utf8Encode(text) {
    var str = String(text);
    var out = [];
    for (var i = 0; i < str.length; i += 1) {
      var code = str.charCodeAt(i);
      if (code >= 0xd800 && code <= 0xdbff) {
        if (i + 1 >= str.length) throw new CodecError("malformed_encoding");
        var low = str.charCodeAt(i + 1);
        if (low < 0xdc00 || low > 0xdfff) throw new CodecError("malformed_encoding");
        code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
        i += 1;
      } else if (code >= 0xdc00 && code <= 0xdfff) {
        throw new CodecError("malformed_encoding");
      }
      if (code < 0x80) out.push(code);
      else if (code < 0x800) out.push(0xc0 | (code >> 6), 0x80 | (code & 0x3f));
      else if (code < 0x10000) {
        out.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 0x3f), 0x80 | (code & 0x3f));
      } else {
        out.push(0xf0 | (code >> 18), 0x80 | ((code >> 12) & 0x3f),
          0x80 | ((code >> 6) & 0x3f), 0x80 | (code & 0x3f));
      }
    }
    return new Uint8Array(out);
  }
  function utf8Decode(bytes) {
    var out = "";
    var i = 0;
    function cont() {
      if (i >= bytes.length || (bytes[i] & 0xc0) !== 0x80) {
        throw new CodecError("malformed_encoding");
      }
      return bytes[i++] & 0x3f;
    }
    while (i < bytes.length) {
      var first = bytes[i++];
      var cp;
      if (first < 0x80) cp = first;
      else if (first >= 0xc2 && first <= 0xdf) cp = ((first & 0x1f) << 6) | cont();
      else if (first >= 0xe0 && first <= 0xef) {
        cp = ((first & 0x0f) << 12) | (cont() << 6) | cont();
        if (cp < 0x800 || (cp >= 0xd800 && cp <= 0xdfff)) {
          throw new CodecError("malformed_encoding");
        }
      } else if (first >= 0xf0 && first <= 0xf4) {
        cp = ((first & 0x07) << 18) | (cont() << 12) | (cont() << 6) | cont();
        if (cp < 0x10000 || cp > 0x10ffff) throw new CodecError("malformed_encoding");
      } else {
        throw new CodecError("malformed_encoding");
      }
      if (cp > 0xffff) {
        cp -= 0x10000;
        out += String.fromCharCode(0xd800 + (cp >> 10), 0xdc00 + (cp & 0x3ff));
      } else {
        out += String.fromCharCode(cp);
      }
    }
    return out;
  }
  function hexEncode(bytes) {
    var out = "";
    for (var i = 0; i < bytes.length; i += 1) {
      out += HEX.charAt(bytes[i] >> 4) + HEX.charAt(bytes[i] & 0x0f);
    }
    return out;
  }
  function hexDecode(text) {
    if (typeof text !== "string" || text.length % 2 !== 0) {
      throw new CodecError("malformed_encoding");
    }
    var out = new Uint8Array(text.length / 2);
    for (var i = 0; i < out.length; i += 1) {
      var hi = text.charAt(i * 2).toLowerCase();
      var lo = text.charAt(i * 2 + 1).toLowerCase();
      var a = HEX.indexOf(hi);
      var b = HEX.indexOf(lo);
      if (a < 0 || b < 0) throw new CodecError("malformed_encoding");
      out[i] = (a << 4) | b;
    }
    return out;
  }
  function isArrayBuffer(value) {
    return typeof ArrayBuffer !== "undefined" && value !== null &&
      Object.prototype.toString.call(value) === "[object ArrayBuffer]";
  }
  function asBytes(input) {
    if (typeof input === "string") return utf8Encode(input);
    if (input && typeof input === "object") {
      if (isArrayBuffer(input)) {
        return new Uint8Array(input);
      }
      if (typeof ArrayBuffer !== "undefined" && ArrayBuffer.isView &&
          ArrayBuffer.isView(input)) {
        return new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
      }
    }
    throw new CodecError("malformed_encoding");
  }
  function dateToGanttDay(value) {
    if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}/.test(value)) return null;
    var ms = Date.parse(value.slice(0, 10) + "T00:00:00Z");
    if (!isFinite(ms)) return null;
    return Math.round((ms - Date.UTC(1970, 0, 5)) / 86400000);
  }
  function taskValue(task, names) {
    for (var i = 0; i < names.length; i += 1) {
      if (task && task[names[i]] != null) return task[names[i]];
      if (task && task.meta && task.meta[names[i]] != null) return task.meta[names[i]];
    }
    return null;
  }
  function constraintField(task) {
    var raw = taskValue(task, ["constraint_type", "constraintType"]);
    if (raw === undefined || raw === null || raw === "") return "as_soon_as_possible";
    var kind = String(raw);
    if (kind === "as_soon_as_possible") return kind;
    if (kind === "must_start_on") {
      var day = dateToGanttDay(taskValue(task, ["constraint_date", "constraintDate"]));
      if (day !== null && Math.abs(day) <= MAX_DAY) return "must_start_on:" + day;
      return "unsupported:" + hexEncode(utf8Encode("MustStartOn without constraint_date"));
    }
    return "unsupported:" + hexEncode(utf8Encode(kind));
  }
  function encodePreviewRequest(task, startDay, endDay, calendar, uidOverride) {
    if (!isObject(task)) throw new CodecError("malformed_encoding");
    var rawUid = uidOverride !== undefined && uidOverride !== null
      ? uidOverride : (task.uid !== undefined ? task.uid : task.source_uid);
    var uid = integer(rawUid, 1, MAX_U32, "malformed_encoding");
    var start = integer(startDay, -MAX_SAFE, MAX_SAFE, "malformed_encoding");
    var end = integer(endDay, -MAX_SAFE, MAX_SAFE, "malformed_encoding");
    var weekdays = calendar && (calendar.working_weekdays || calendar.workingWeekdays);
    if (weekdays === undefined || weekdays === null) {
      weekdays = [true, true, true, true, true, false, false];
    }
    if (!Array.isArray(weekdays) || weekdays.length !== 7) {
      throw new CodecError("malformed_encoding");
    }
    var bits = weekdays.map(function (working, index) {
      if (typeof working !== "boolean") throw new CodecError("malformed_encoding");
      return working ? "1" : "0";
    }).join("");
    var rawHolidays = calendar && calendar.holidays ? calendar.holidays : [];
    if (!Array.isArray(rawHolidays)) {
      if (rawHolidays && typeof rawHolidays.forEach === "function") {
        var collected = [];
        rawHolidays.forEach(function (day) { collected.push(day); });
        rawHolidays = collected;
      } else {
        throw new CodecError("malformed_encoding");
      }
    }
    if (rawHolidays.length > MAX_HOLIDAYS) throw new CodecError("too_large");
    var unique = Object.create(null);
    rawHolidays.forEach(function (day) {
      if (typeof day !== "number" || !isFinite(day) || Math.floor(day) !== day ||
          Math.abs(day) > MAX_DAY) throw new CodecError("malformed_encoding");
      unique[day] = true;
    });
    var holidays = Object.keys(unique).map(Number).sort(function (a, b) { return a - b; });
    var text = "GBGP1|uid=" + uid + "|start=" + start + "|end=" + end +
      "|constraint=" + constraintField(task) + "|weekdays=" + bits +
      "|holidays=" + holidays.join(",") + "\n";
    var bytes = utf8Encode(text);
    if (bytes.length > MAX_MESSAGE_BYTES) throw new CodecError("too_large");
    return bytes;
  }
  function field(parts, index, prefix) {
    if (index >= parts.length || parts[index].indexOf(prefix) !== 0) {
      throw new CodecError("malformed_encoding");
    }
    return parts[index].slice(prefix.length);
  }
  function boolField(value) {
    if (value === "true") return true;
    if (value === "false") return false;
    throw new CodecError("malformed_encoding");
  }
  function decodeResponse(input) {
    var bytes = asBytes(input);
    if (bytes.length > MAX_MESSAGE_BYTES) throw new CodecError("too_large");
    var text = utf8Decode(bytes);
    if (text.slice(-1) === "\n") text = text.slice(0, -1);
    var parts = text.split("|");
    if (parts[0] !== "GBGP1") throw new CodecError("malformed_encoding");
    if (parts[1] === "status=error") {
      if (parts.length !== 3) throw new CodecError("malformed_encoding");
      var errorCode = field(parts, 2, "code=");
      if (!/^[a-z0-9_-]+$/.test(errorCode)) throw new CodecError("malformed_encoding");
      throw new CodecError(errorCode);
    }
    if (parts[1] !== "status=ok" && parts[1] !== "status=refused") {
      throw new CodecError("malformed_encoding");
    }
    var ok = parts[1] === "status=ok";
    if (parts.length !== (ok ? 8 : 10)) throw new CodecError("malformed_encoding");
    if (ok) {
      var taskUid = parseInteger(field(parts, 2, "task_uid="), 1, MAX_U32);
      var start = parseInteger(field(parts, 3, "start_day="), -MAX_SAFE, MAX_SAFE);
      var end = parseInteger(field(parts, 4, "end_day="), -MAX_SAFE, MAX_SAFE);
      var previewOnly = boolField(field(parts, 5, "preview_only="));
      var requiresCommit = boolField(field(parts, 6, "requires_explicit_commit="));
      var applied = boolField(field(parts, 7, "applied="));
      if (!previewOnly || !requiresCommit || applied) {
        throw new CodecError("malformed_encoding");
      }
      return {
        ok: true, refused: false, code: null, uid: taskUid, task_uid: taskUid,
        start_day: start, end_day: end, preview_only: true,
        requires_explicit_commit: true, applied: false, reason: "",
        preview: {
          task_uid: taskUid, start_day: start, end_day: end,
          preview_only: true, requires_explicit_commit: true, applied: false
        }
      };
    }
    var code = field(parts, 2, "code=");
    if (["unsupported_constraint", "invalid_range", "non_working_start"].indexOf(code) < 0) {
      throw new CodecError("malformed_encoding");
    }
    var uid = parseInteger(field(parts, 3, "task_uid="), 1, MAX_U32);
    var refusalStart = parseInteger(field(parts, 4, "start_day="), -MAX_SAFE, MAX_SAFE);
    var refusalEnd = parseInteger(field(parts, 5, "end_day="), -MAX_SAFE, MAX_SAFE);
    var refusalPreview = boolField(field(parts, 6, "preview_only="));
    var refusalCommit = boolField(field(parts, 7, "requires_explicit_commit="));
    var refusalApplied = boolField(field(parts, 8, "applied="));
    if (!refusalPreview || !refusalCommit || refusalApplied) {
      throw new CodecError("malformed_encoding");
    }
    var reasonHex = field(parts, 9, "reason=");
    if (reasonHex.length > MAX_REASON_HEX_CHARS) throw new CodecError("too_large");
    var reasonBytes = hexDecode(reasonHex);
    if (reasonBytes.length > MAX_REASON_BYTES * 2) throw new CodecError("too_large");
    var reason = utf8Decode(reasonBytes);
    return {
      ok: false, refused: true, code: code, uid: uid, task_uid: uid,
      start_day: refusalStart, end_day: refusalEnd, preview_only: true,
      requires_explicit_commit: true, applied: false, reason: reason,
      refusal: { kind: code, uid: uid, reason: reason }
    };
  }
  return {
    PROTOCOL_VERSION: PROTOCOL_VERSION,
    MAX_MESSAGE_BYTES: MAX_MESSAGE_BYTES,
    MAX_WORKER_OUTPUT_BYTES: MAX_WORKER_OUTPUT_BYTES,
    MAX_HOLIDAYS: MAX_HOLIDAYS,
    MAX_REASON_BYTES: MAX_REASON_BYTES,
    MAX_DAY: MAX_DAY,
    MAX_U32: MAX_U32,
    CodecError: CodecError,
    codeOf: codeOf,
    utf8Encode: utf8Encode,
    utf8Decode: utf8Decode,
    hexEncode: hexEncode,
    hexDecode: hexDecode,
    encodePreviewRequest: encodePreviewRequest,
    decodeResponse: decodeResponse
  };
});
