"use strict";
/*
 * #4836 — text codec and JS fallback for the shared paste decoder/planner
 * protocol (`gb-sheet-paste-v1`). Mirrors botsheet-core paste_plan_codec.rs and
 * paste_plan_response.rs byte-for-byte so the browser Web Worker can compare
 * its WASM result with the native server response. A reply never saves cells.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("./sheet-paste-plan.js"));
  } else {
    root.GBSheetPasteCodec = factory(root.GBSheetPastePlan);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (planApi) {
  "use strict";
  var REQUEST_HEADER = "gb-sheet-paste-v1";
  var RESPONSE_HEADER = "gb-sheet-paste-response-v1";

  function escapeField(value) {
    return String(value == null ? "" : value).replace(/%/g, "%25").replace(/\t/g, "%09")
      .replace(/\n/g, "%0A").replace(/\r/g, "%0D").replace(/\u001e/g, "%1E");
  }
  function utf8Bytes(text) {
    if (typeof TextEncoder === "function") return Array.from(new TextEncoder().encode(text));
    var out = [];
    for (var i = 0; i < text.length; i += 1) {
      var code = text.charCodeAt(i);
      if (code < 128) out.push(code);
      else if (code < 2048) out.push(192 | (code >> 6), 128 | (code & 63));
      else if (code >= 0xD800 && code <= 0xDBFF && i + 1 < text.length &&
        text.charCodeAt(i + 1) >= 0xDC00 && text.charCodeAt(i + 1) <= 0xDFFF) {
        code = 0x10000 + ((code - 0xD800) << 10) + (text.charCodeAt(i + 1) - 0xDC00);
        i += 1;
        out.push(240 | (code >> 18), 128 | ((code >> 12) & 63),
          128 | ((code >> 6) & 63), 128 | (code & 63));
      } else out.push(224 | (code >> 12), 128 | ((code >> 6) & 63), 128 | (code & 63));
    }
    return out;
  }
  function utf8Text(bytes) {
    if (typeof TextDecoder === "function") return new TextDecoder("utf-8").decode(new Uint8Array(bytes));
    var text = "";
    for (var i = 0; i < bytes.length; i += 1) text += String.fromCharCode(bytes[i]);
    return text;
  }
  function unescapeField(value) {
    var source = String(value == null ? "" : value);
    var bytes = [];
    var index = 0;
    while (index < source.length) {
      if (source.charAt(index) === "%") {
        var hex = source.slice(index + 1, index + 3);
        if (!/^[0-9A-Fa-f]{2}$/.test(hex)) throw new Error("malformed-encoding");
        bytes.push(parseInt(hex, 16));
        index += 3;
      } else {
        var code = source.charCodeAt(index);
        var chunk = String.fromCharCode(code);
        if (code >= 0xD800 && code <= 0xDBFF && index + 1 < source.length) {
          chunk += source.charAt(index + 1);
          index += 1;
        }
        Array.prototype.push.apply(bytes, utf8Bytes(chunk));
        index += 1;
      }
    }
    return utf8Text(bytes);
  }
  function malformed() { throw new Error("malformed-encoding"); }

  function encodeDecodeRequest(text) {
    return REQUEST_HEADER + "\nOP\tdecode\nTEXT\t" + escapeField(text) + "\n";
  }
  function encodePlanRequest(raw) {
    var request = planApi.buildPlanRequest(raw);
    var mode = String(request.mode == null || request.mode === "" ? "all" : request.mode)
      .trim().toLowerCase();
    var out = REQUEST_HEADER + "\nOP\tplan\nMETA\t" + mode + "\t" +
      request.source_start_row + "\t" + request.source_start_col + "\t" +
      request.dest_start_row + "\t" + request.dest_start_col + "\t" +
      request.rows + "\t" + request.cols + "\n";
    request.cells.forEach(function (cell) {
      out += "CELL\t" + cell.row_offset + "\t" + cell.col_offset + "\t" +
        escapeField(cell.value) + "\t" + (cell.formula == null ? "" : escapeField(cell.formula)) +
        "\t" + (cell.style == null ? "" : escapeField(cell.style)) + "\n";
    });
    return out;
  }

  function parseU32(text) {
    if (!/^\d+$/.test(text)) malformed();
    var value = Number(text);
    if (!Number.isSafeInteger(value) || value > 4294967295) malformed();
    return value;
  }
  function refusal(statusFields) {
    return { status: "refused", code: unescapeField(statusFields[2]), detail: unescapeField(statusFields[3]) };
  }
  function statusOf(input) {
    var lines = String(input).split("\n");
    if (lines[0] !== RESPONSE_HEADER) malformed();
    var status = (lines[1] || "").split("\t");
    if (status[0] !== "STATUS") malformed();
    if (status[1] === "refused" && status.length === 4) return { refused: refusal(status), lines: lines.slice(2) };
    if (status[1] === "ok" && status.length === 2) return { refused: null, lines: lines.slice(2) };
    malformed();
    return null;
  }
  function fieldPlan(action, value) {
    if (action === "keep") return { action: "keep", value: "" };
    if (action === "clear") return { action: "clear", value: "" };
    if (action === "replace") return { action: "replace", value: unescapeField(value) };
    malformed();
    return null;
  }
  function decodePlanResponseText(input) {
    var parsed = statusOf(input);
    if (parsed.refused) return parsed.refused;
    var dims = null;
    var cells = [];
    parsed.lines.forEach(function (line) {
      if (!line) return;
      var fields = line.split("\t");
      if (fields[0] === "DIMS") {
        if (fields.length !== 8 || dims) malformed();
        dims = {
          mode: planApi.parseMode(fields[1]), rows: parseU32(fields[2]), cols: parseU32(fields[3]),
          dest_start_row: parseU32(fields[4]), dest_start_col: parseU32(fields[5]),
          dest_end_row: parseU32(fields[6]), dest_end_col: parseU32(fields[7])
        };
      } else if (fields[0] === "CELL") {
        if (fields.length !== 10) malformed();
        cells.push({
          dest_row: parseU32(fields[1]), dest_col: parseU32(fields[2]), address: unescapeField(fields[3]),
          value: fieldPlan(fields[4], fields[5]),
          formula: fieldPlan(fields[6], fields[7]),
          style: fieldPlan(fields[8], fields[9])
        });
      } else malformed();
    });
    if (!dims) malformed();
    dims.cells = cells;
    return { status: "ok", plan: dims };
  }
  function decodeDecodeResponseText(input) {
    var parsed = statusOf(input);
    if (parsed.refused) return parsed.refused;
    var rows = [];
    parsed.lines.forEach(function (line) {
      if (!line) return;
      var fields = line.split("\t");
      if (fields[0] === "GRID") {
        if (fields.length !== 3) malformed();
        parseU32(fields[1]);
        parseU32(fields[2]);
      } else if (fields[0] === "ROW") {
        if (fields.length < 2) malformed();
        var width = parseU32(fields[1]);
        if (fields.length !== width + 2) malformed();
        rows.push(fields.slice(2).map(unescapeField));
      } else malformed();
    });
    return { status: "ok", rows: rows };
  }
  function encodePlanResponse(outcome) {
    if (outcome.status === "refused") {
      return RESPONSE_HEADER + "\nSTATUS\trefused\t" + escapeField(outcome.code) + "\t" +
        escapeField(outcome.detail) + "\n";
    }
    var plan = outcome.plan || outcome;
    var out = RESPONSE_HEADER + "\nSTATUS\tok\nDIMS\t" + plan.mode + "\t" + plan.rows + "\t" +
      plan.cols + "\t" + plan.dest_start_row + "\t" + plan.dest_start_col + "\t" +
      plan.dest_end_row + "\t" + plan.dest_end_col + "\n";
    plan.cells.forEach(function (cell) {
      out += "CELL\t" + cell.dest_row + "\t" + cell.dest_col + "\t" + escapeField(cell.address) + "\t" +
        cell.value.action + "\t" + (cell.value.action === "replace" ? escapeField(cell.value.value) : "") + "\t" +
        cell.formula.action + "\t" + (cell.formula.action === "replace" ? escapeField(cell.formula.value) : "") + "\t" +
        cell.style.action + "\t" + (cell.style.action === "replace" ? escapeField(cell.style.value) : "") + "\n";
    });
    return out;
  }
  function encodeDecodeResponse(outcome) {
    if (outcome.status === "refused") {
      return RESPONSE_HEADER + "\nSTATUS\trefused\t" + escapeField(outcome.code) + "\t" +
        escapeField(outcome.detail) + "\n";
    }
    var rows = outcome.rows || [];
    var maxCols = rows.reduce(function (max, row) { return Math.max(max, row.length); }, 0);
    var out = RESPONSE_HEADER + "\nSTATUS\tok\nGRID\t" + rows.length + "\t" + maxCols + "\n";
    rows.forEach(function (row) {
      out += "ROW\t" + row.length;
      row.forEach(function (value) { out += "\t" + escapeField(value); });
      out += "\n";
    });
    return out;
  }

  function decodePlanRequestText(input) {
    var lines = String(input).split("\n");
    if (lines[0] !== REQUEST_HEADER || lines[1] !== "OP\tplan") malformed();
    var meta = null;
    var cells = [];
    lines.slice(2).forEach(function (line) {
      if (!line) return;
      var fields = line.split("\t");
      if (fields[0] === "META") {
        if (fields.length !== 8 || meta) malformed();
        var mode;
        try { mode = planApi.parseMode(fields[1]); }
        catch (error) {
          meta = { refused: { status: "refused", code: error.code || "unknown-mode", detail: error.message } };
          return;
        }
        meta = {
          mode: mode, source_start_row: parseU32(fields[2]), source_start_col: parseU32(fields[3]),
          dest_start_row: parseU32(fields[4]), dest_start_col: parseU32(fields[5]),
          rows: parseU32(fields[6]), cols: parseU32(fields[7]), cells: cells
        };
      } else if (fields[0] === "CELL") {
        if (fields.length !== 6) malformed();
        cells.push({
          row_offset: parseU32(fields[1]), col_offset: parseU32(fields[2]),
          value: unescapeField(fields[3]),
          formula: fields[4] === "" ? null : unescapeField(fields[4]),
          style: fields[5] === "" ? null : unescapeField(fields[5])
        });
      } else malformed();
    });
    if (!meta) malformed();
    if (meta.refused) return meta.refused;
    return { status: "ok", request: meta };
  }
  function decodeDecodeRequestText(input) {
    var lines = String(input).split("\n");
    if (lines[0] !== REQUEST_HEADER || lines[1] !== "OP\tdecode") malformed();
    var line = lines.slice(2).filter(function (entry) { return entry !== ""; })[0];
    if (!line) malformed();
    var fields = line.split("\t");
    if (fields.length !== 2 || fields[0] !== "TEXT") malformed();
    return unescapeField(fields[1]);
  }

  function processPasteText(input) {
    var lines = String(input).split("\n");
    if (lines[0] !== REQUEST_HEADER) return null;
    if (lines[1] === "OP\tdecode") {
      var text = decodeDecodeRequestText(input);
      return encodeDecodeResponse(planApi.decodeTextOutcome(text));
    }
    if (lines[1] === "OP\tplan") {
      var parsed = decodePlanRequestText(input);
      if (parsed.status === "refused") return encodePlanResponse(parsed);
      return encodePlanResponse(planApi.planPaste(parsed.request));
    }
    return null;
  }

  return {
    REQUEST_HEADER: REQUEST_HEADER,
    RESPONSE_HEADER: RESPONSE_HEADER,
    escapeField: escapeField,
    unescapeField: unescapeField,
    encodeDecodeRequest: encodeDecodeRequest,
    encodePlanRequest: encodePlanRequest,
    decodePlanRequestText: decodePlanRequestText,
    decodePlanResponseText: decodePlanResponseText,
    decodeDecodeResponseText: decodeDecodeResponseText,
    encodePlanResponse: encodePlanResponse,
    encodeDecodeResponse: encodeDecodeResponse,
    processPasteText: processPasteText
  };
});
