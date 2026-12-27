"use strict";
/*
 * #4835 — browser-side mirror of the shared Rust row-sort planner.
 *
 * The Rust `plan_row_sort` function is the authority and compiles to WASM
 * (botsheet-core/sort-wasm). This dependency-free planner (with
 * sheet-sort-refs.js) is the worker's fallback when WASM is unavailable and
 * the offline parity fixture; it implements the same stable keys, row
 * permutation, reference rewrites and `gb-sheet-sort-v1` text protocol. A plan
 * is a preview only and never writes cells or reports a save.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("./sheet-sort-refs.js"));
  } else {
    root.GBSheetSortPlan = factory(root.GBSheetSortRefs);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (refs) {
  "use strict";
  var REQUEST_HEADER = "gb-sheet-sort-v1";
  var RESPONSE_HEADER = "gb-sheet-sort-response-v1";
  var PROTOCOL_VERSION = 1;

  function escapeField(value) {
    return String(value == null ? "" : value).replace(/\\/g, "\\\\")
      .replace(/\t/g, "\\t").replace(/\n/g, "\\n").replace(/\r/g, "\\r");
  }
  function unescapeField(value) {
    var text = String(value == null ? "" : value);
    var out = "";
    for (var i = 0; i < text.length; i += 1) {
      var ch = text.charAt(i);
      if (ch !== "\\") { out += ch; continue; }
      i += 1;
      var next = text.charAt(i);
      if (next === "\\") out += "\\";
      else if (next === "t") out += "\t";
      else if (next === "n") out += "\n";
      else if (next === "r") out += "\r";
      else throw new Error("malformed-encoding");
    }
    return out;
  }
  function parseU32(raw) {
    if (!/^\d+$/.test(String(raw))) throw new Error("malformed-encoding");
    var value = Number(raw);
    if (!Number.isSafeInteger(value) || value < 0 || value > 4294967295) {
      throw new Error("malformed-encoding");
    }
    return value;
  }
  function normalizeMode(mode) {
    var text = String(mode == null ? "" : mode).trim().toLowerCase();
    if (text === "address" || text === "address-based") return "address";
    if (text === "follow" || text === "follow-records" || text === "follow_records") return "follow";
    return null;
  }
  function normalizeRequest(request) {
    var source = request || {};
    return {
      sheet_id: source.sheet_id == null ? "" : String(source.sheet_id),
      sheet_name: source.sheet_name == null ? "" : String(source.sheet_name),
      start_row: Number(source.start_row),
      start_col: Number(source.start_col),
      end_row: Number(source.end_row),
      end_col: Number(source.end_col),
      sort_col: Number(source.sort_col),
      ascending: source.ascending === true,
      mode: normalizeMode(source.mode || "address"),
      rows: (Array.isArray(source.rows) ? source.rows : []).map(function (row) {
        var typed = row && row.typed_number != null ? Number(row.typed_number) : null;
        return {
          row: Number(row && row.row),
          typed_number: typed != null && isFinite(typed) ? typed : null,
          text: row && row.text != null ? String(row.text) : ""
        };
      }),
      formulas: (Array.isArray(source.formulas) ? source.formulas : []).map(function (cell) {
        return {
          sheet: cell && cell.sheet != null ? String(cell.sheet) : "",
          row: Number(cell && cell.row),
          col: Number(cell && cell.col),
          formula: cell && cell.formula != null ? String(cell.formula) : ""
        };
      })
    };
  }

  function encodeRequest(request) {
    var req = normalizeRequest(request);
    var lines = [REQUEST_HEADER, "META\t" + escapeField(req.sheet_id) + "\t" +
      escapeField(req.sheet_name) + "\t" + req.start_row + "\t" + req.start_col + "\t" +
      req.end_row + "\t" + req.end_col + "\t" + req.sort_col + "\t" +
      (req.ascending ? "asc" : "desc") + "\t" + req.mode];
    req.rows.forEach(function (row) {
      lines.push("ROW\t" + row.row + "\t" +
        (row.typed_number == null ? "-" : String(row.typed_number)) + "\t" +
        escapeField(row.text));
    });
    req.formulas.forEach(function (cell) {
      lines.push("FORMULA\t" + escapeField(cell.sheet) + "\t" + cell.row + "\t" +
        cell.col + "\t" + escapeField(cell.formula));
    });
    return lines.join("\n") + "\n";
  }

  function decodeRequest(input) {
    var lines = String(input == null ? "" : input).split(/\r?\n/);
    if (lines.shift() !== REQUEST_HEADER) throw new Error("malformed-encoding");
    var request = null;
    var rows = [];
    var formulas = [];
    lines.forEach(function (line) {
      if (!line) return;
      var fields = line.split("\t");
      if (fields[0] === "META") {
        if (fields.length !== 10 || request) throw new Error("malformed-encoding");
        var ascending = fields[8] === "asc" ? true : (fields[8] === "desc" ? false : null);
        var mode = normalizeMode(fields[9]);
        if (ascending === null || !mode) throw new Error("malformed-encoding");
        request = {
          sheet_id: unescapeField(fields[1]),
          sheet_name: unescapeField(fields[2]),
          start_row: parseU32(fields[3]),
          start_col: parseU32(fields[4]),
          end_row: parseU32(fields[5]),
          end_col: parseU32(fields[6]),
          sort_col: parseU32(fields[7]),
          ascending: ascending,
          mode: mode,
          rows: [],
          formulas: []
        };
      } else if (fields[0] === "ROW") {
        if (fields.length !== 4) throw new Error("malformed-encoding");
        var typed = null;
        if (fields[2] !== "-") {
          typed = Number(fields[2]);
          if (!isFinite(typed)) throw new Error("malformed-encoding");
        }
        rows.push({ row: parseU32(fields[1]), typed_number: typed, text: unescapeField(fields[3]) });
      } else if (fields[0] === "FORMULA") {
        if (fields.length !== 5) throw new Error("malformed-encoding");
        formulas.push({
          sheet: unescapeField(fields[1]),
          row: parseU32(fields[2]),
          col: parseU32(fields[3]),
          formula: unescapeField(fields[4])
        });
      } else {
        throw new Error("malformed-encoding");
      }
    });
    if (!request) throw new Error("malformed-encoding");
    request.rows = rows;
    request.formulas = formulas;
    return request;
  }

  function refuse(code, detail) {
    return { ok: false, code: code, detail: detail };
  }
  function planRowSort(rawRequest) {
    var request = normalizeRequest(rawRequest);
    if (!request.mode) return refuse("invalid-range", "Unknown sort reference mode");
    var bounds = [request.start_row, request.start_col, request.end_row, request.end_col, request.sort_col];
    for (var b = 0; b < bounds.length; b += 1) {
      if (!Number.isInteger(bounds[b]) || bounds[b] < 0) {
        return refuse("invalid-range", "Sort range bounds must be non-negative integers");
      }
    }
    if (request.start_row > request.end_row || request.start_col > request.end_col) {
      return refuse("invalid-range", "Sort range has reversed bounds");
    }
    if (request.sort_col < request.start_col || request.sort_col > request.end_col) {
      return refuse("sort-column-outside-range", "Sort column is outside the selected range");
    }
    var width = request.end_row - request.start_row + 1;
    if (width > 1048576) return refuse("invalid-range", "Sort range is too large");
    var rowsBySource = Object.create(null);
    for (var i = 0; i < request.rows.length; i += 1) {
      var row = request.rows[i];
      if (!Number.isInteger(row.row) || row.row < request.start_row || row.row > request.end_row) {
        return refuse("invalid-range", "Row " + row.row + " is outside the sorted range");
      }
      if (Object.prototype.hasOwnProperty.call(rowsBySource, row.row)) {
        return refuse("invalid-range", "Row " + row.row + " was supplied more than once");
      }
      rowsBySource[row.row] = row;
    }
    if (Object.keys(rowsBySource).length !== width) {
      return refuse("incomplete-selection",
        "The selection does not carry every row needed to plan the sort");
    }
    var ordered = [];
    for (var r = request.start_row; r <= request.end_row; r += 1) {
      if (!rowsBySource[r]) {
        return refuse("incomplete-selection",
          "The selection does not carry every row needed to plan the sort");
      }
      ordered.push(rowsBySource[r]);
    }
    var keys = Object.create(null);
    ordered.forEach(function (row) { keys[row.row] = refs.sortKey(row.typed_number, row.text); });
    ordered.sort(function (a, b) {
      var comparison = refs.compareKeys(keys[a.row], keys[b.row]);
      if (!request.ascending) comparison = -comparison;
      return comparison !== 0 ? comparison : (a.row < b.row ? -1 : (a.row > b.row ? 1 : 0));
    });
    var permutation = ordered.map(function (row, offset) {
      return { source_row: row.row, dest_row: request.start_row + offset };
    });
    var destinationBySource = Object.create(null);
    permutation.forEach(function (row) { destinationBySource[row.source_row] = row.dest_row; });

    var edits = [];
    for (var f = 0; f < request.formulas.length; f += 1) {
      var cell = request.formulas[f];
      var insideSheet = refs.asciiLower(cell.sheet) === refs.asciiLower(request.sheet_name);
      var insideRectangle = insideSheet && cell.row >= request.start_row &&
        cell.row <= request.end_row && cell.col >= request.start_col &&
        cell.col <= request.end_col;
      if (insideRectangle) {
        var destRow = Object.prototype.hasOwnProperty.call(destinationBySource, cell.row)
          ? destinationBySource[cell.row] : cell.row;
        var dr = destRow - cell.row;
        if (dr !== 0) {
          var translated = refs.translateMovingFormula(cell.formula, dr);
          if (translated !== cell.formula) {
            edits.push({ sheet: cell.sheet, row: cell.row, col: cell.col, formula: translated });
          }
        }
        continue;
      }
      if (request.mode === "follow") {
        var rewritten = refs.rewriteExternalFormula(
          cell.formula, cell.sheet, request, destinationBySource
        );
        if (!rewritten.ok) return refuse(rewritten.code, rewritten.detail);
        if (rewritten.formula !== cell.formula) {
          edits.push({ sheet: cell.sheet, row: cell.row, col: cell.col, formula: rewritten.formula });
        }
      }
    }
    edits.sort(function (a, b) {
      var sheetA = refs.asciiLower(a.sheet);
      var sheetB = refs.asciiLower(b.sheet);
      if (sheetA !== sheetB) return refs.compareText(sheetA, sheetB);
      if (a.sheet !== b.sheet) return refs.compareText(a.sheet, b.sheet);
      if (a.row !== b.row) return a.row - b.row;
      return a.col - b.col;
    });
    var deduped = [];
    edits.forEach(function (edit) {
      var previous = deduped[deduped.length - 1];
      if (previous && refs.asciiLower(previous.sheet) === refs.asciiLower(edit.sheet) &&
          previous.row === edit.row && previous.col === edit.col) return;
      deduped.push(edit);
    });
    return { ok: true, plan: { permutation: permutation, edits: deduped } };
  }

  function encodeResponse(outcome) {
    var lines = [RESPONSE_HEADER];
    if (outcome && outcome.ok && outcome.plan) {
      lines.push("STATUS\tok");
      outcome.plan.permutation.forEach(function (row) {
        lines.push("PERM\t" + row.source_row + "\t" + row.dest_row);
      });
      outcome.plan.edits.forEach(function (edit) {
        lines.push("EDIT\t" + escapeField(edit.sheet) + "\t" + edit.row + "\t" +
          edit.col + "\t" + escapeField(edit.formula));
      });
    } else {
      var refusal = (outcome && outcome.refusal) || outcome || {};
      lines.push("STATUS\trefused\t" + String(refusal.code || "invalid-range") + "\t" +
        escapeField(refusal.detail || ""));
    }
    return lines.join("\n") + "\n";
  }
  function decodeResponse(input) {
    var lines = String(input == null ? "" : input).split(/\r?\n/);
    if (lines.shift() !== RESPONSE_HEADER) throw new Error("malformed-encoding");
    var outcome = null;
    var permutation = [];
    var edits = [];
    lines.forEach(function (line) {
      if (!line) return;
      var fields = line.split("\t");
      if (fields[0] === "STATUS") {
        if (outcome) throw new Error("malformed-encoding");
        if (fields[1] === "ok" && fields.length === 2) {
          outcome = { ok: true, plan: null };
        } else if (fields[1] === "refused" && fields.length === 4) {
          outcome = {
            ok: false, code: fields[2], detail: unescapeField(fields[3])
          };
        } else {
          throw new Error("malformed-encoding");
        }
      } else if (fields[0] === "PERM") {
        if (fields.length !== 3) throw new Error("malformed-encoding");
        permutation.push({ source_row: parseU32(fields[1]), dest_row: parseU32(fields[2]) });
      } else if (fields[0] === "EDIT") {
        if (fields.length !== 5) throw new Error("malformed-encoding");
        edits.push({
          sheet: unescapeField(fields[1]), row: parseU32(fields[2]),
          col: parseU32(fields[3]), formula: unescapeField(fields[4])
        });
      } else {
        throw new Error("malformed-encoding");
      }
    });
    if (!outcome) throw new Error("malformed-encoding");
    if (outcome.ok) outcome.plan = { permutation: permutation, edits: edits };
    return outcome;
  }
  function planRowSortText(input) {
    var request = decodeRequest(input);
    var outcome = planRowSort(request);
    if (!outcome.ok) return encodeResponse({ ok: false, refusal: outcome });
    return encodeResponse(outcome);
  }

  return {
    PROTOCOL_VERSION: PROTOCOL_VERSION,
    REQUEST_HEADER: REQUEST_HEADER,
    RESPONSE_HEADER: RESPONSE_HEADER,
    MAX_INPUT_CHARS: 512 * 1024,
    MAX_OUTPUT_BYTES: 1024 * 1024,
    escapeField: escapeField,
    unescapeField: unescapeField,
    encodeRequest: encodeRequest,
    decodeRequest: decodeRequest,
    encodeResponse: encodeResponse,
    decodeResponse: decodeResponse,
    planRowSort: planRowSort,
    planRowSortText: planRowSortText,
    asciiLower: refs.asciiLower,
    translateMovingFormula: refs.translateMovingFormula,
    rewriteExternalFormula: refs.rewriteExternalFormula,
    compareText: refs.compareText
  };
});
