"use strict";
/*
 * #4840 — browser mirror and text codec for the shared Rust scenario planner.
 *
 * `stage_scenario` in botsheet-core/scenario.rs is the authority and compiles
 * to WASM in the scenario Web Worker. This dependency-free planner mirrors its
 * ordered all-or-nothing change set and `gb-sheet-scenario-v1` text protocol so
 * the worker can fall back when WASM is unavailable and offline parity fixtures
 * compare both implementations byte-for-byte. A plan never writes cells.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSheetScenarioPlan = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var REQUEST_HEADER = "gb-sheet-scenario-v1";
  var RESPONSE_HEADER = "gb-sheet-scenario-response-v1";
  var PROTOCOL_VERSION = 1;
  var MAX_EDITS = 500;
  var MAX_CELLS = 20000;
  var MAX_PROTECTED = 20000;

  function escapeField(value) {
    return String(value == null ? "" : value)
      .replace(/\\/g, "\\\\").replace(/\t/g, "\\t")
      .replace(/\n/g, "\\n").replace(/\r/g, "\\r");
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
  function compareText(a, b) {
    var left = String(a == null ? "" : a);
    var right = String(b == null ? "" : b);
    return left < right ? -1 : (left > right ? 1 : 0);
  }
  function cellKey(sheetId, address) {
    return String(sheetId == null ? "" : sheetId) + "\u0000" + String(address == null ? "" : address);
  }
  function normalizeCell(raw) {
    var cell = raw || {};
    return {
      sheet_id: cell.sheet_id == null ? "" : String(cell.sheet_id),
      address: cell.address == null ? (cell.ref == null ? "" : String(cell.ref)) : String(cell.address),
      value: cell.value == null ? "" : String(cell.value),
    };
  }
  function normalizeRequest(raw) {
    var source = raw || {};
    var snapshotRevision = source.snapshot_revision != null ? source.snapshot_revision
      : (source.snapshot && source.snapshot.revision != null ? source.snapshot.revision
        : (source.base_revision == null ? "" : source.base_revision));
    return {
      base_revision: source.base_revision == null ? "" : String(source.base_revision),
      snapshot_revision: String(snapshotRevision),
      cells: (Array.isArray(source.cells) ? source.cells : []).map(normalizeCell),
      edits: (Array.isArray(source.edits) ? source.edits : []).map(normalizeCell),
      protected: (Array.isArray(source.protected) ? source.protected : []).map(function (item) {
        var cell = item || {};
        return {
          sheet_id: cell.sheet_id == null ? "" : String(cell.sheet_id),
          address: cell.address == null ? (cell.ref == null ? "" : String(cell.ref)) : String(cell.address),
        };
      }),
    };
  }
  function refusal(code, detail) {
    return { ok: false, code: code, detail: detail };
  }
  function stageScenario(raw) {
    var request = normalizeRequest(raw);
    if (request.snapshot_revision !== request.base_revision) {
      return refusal("stale-revision", "The workbook changed since this scenario was prepared.");
    }
    var cells = new Map();
    request.cells.forEach(function (cell) {
      cells.set(cellKey(cell.sheet_id, cell.address), cell.value);
    });
    var protectedCells = new Set();
    request.protected.forEach(function (cell) {
      protectedCells.add(cellKey(cell.sheet_id, cell.address));
    });
    var changes = [];
    for (var i = 0; i < request.edits.length; i += 1) {
      var edit = request.edits[i];
      var key = cellKey(edit.sheet_id, edit.address);
      if (!cells.has(key)) {
        return refusal("missing-cell",
          "Cell " + edit.address + " on sheet " + edit.sheet_id + " is not in the snapshot.");
      }
      if (protectedCells.has(key)) {
        return refusal("protected-cell",
          "Cell " + edit.address + " on sheet " + edit.sheet_id + " is protected.");
      }
      var before = cells.get(key);
      if (before !== edit.value) {
        changes.push({
          sheet_id: edit.sheet_id,
          address: edit.address,
          before: before,
          after: edit.value,
        });
      }
    }
    changes.sort(function (a, b) {
      return compareText(a.sheet_id, b.sheet_id) || compareText(a.address, b.address);
    });
    return { ok: true, plan: { base_revision: request.base_revision, changes: changes } };
  }
  function compareCell(a, b) {
    return compareText(a[0], b[0]) || compareText(a[1], b[1]);
  }
  function encodeRequest(raw) {
    var request = normalizeRequest(raw);
    var out = REQUEST_HEADER + "\n";
    out += "BASE\t" + escapeField(request.base_revision) + "\n";
    out += "SNAPSHOT\t" + escapeField(request.snapshot_revision) + "\n";
    request.cells.slice().map(function (cell) {
      return { sheet_id: cell.sheet_id, address: cell.address, value: cell.value };
    }).sort(function (a, b) {
      return compareCell([a.sheet_id, a.address], [b.sheet_id, b.address]);
    }).forEach(function (cell) {
      out += "CELL\t" + escapeField(cell.sheet_id) + "\t" + escapeField(cell.address) +
        "\t" + escapeField(cell.value) + "\n";
    });
    request.edits.forEach(function (edit) {
      out += "EDIT\t" + escapeField(edit.sheet_id) + "\t" + escapeField(edit.address) +
        "\t" + escapeField(edit.value) + "\n";
    });
    request.protected.slice().sort(function (a, b) {
      return compareCell([a.sheet_id, a.address], [b.sheet_id, b.address]);
    }).forEach(function (cell) {
      out += "PROTECTED\t" + escapeField(cell.sheet_id) + "\t" + escapeField(cell.address) + "\n";
    });
    return out;
  }
  function malformed() { throw new Error("malformed-encoding"); }
  function decodeRequest(input) {
    var lines = String(input == null ? "" : input).split("\n");
    if (lines.shift() !== REQUEST_HEADER) malformed();
    var base = null;
    var snapshot = null;
    var cells = [];
    var edits = [];
    var protectedCells = [];
    lines.forEach(function (line) {
      if (!line) return;
      var fields = line.split("\t");
      if (fields[0] === "BASE") {
        if (fields.length !== 2 || base !== null) malformed();
        base = unescapeField(fields[1]);
      } else if (fields[0] === "SNAPSHOT") {
        if (fields.length !== 2 || snapshot !== null) malformed();
        snapshot = unescapeField(fields[1]);
      } else if (fields[0] === "CELL") {
        if (fields.length !== 4 || cells.length >= MAX_CELLS) malformed();
        cells.push({
          sheet_id: unescapeField(fields[1]),
          address: unescapeField(fields[2]),
          value: unescapeField(fields[3]),
        });
      } else if (fields[0] === "EDIT") {
        if (fields.length !== 4 || edits.length >= MAX_EDITS) malformed();
        edits.push({
          sheet_id: unescapeField(fields[1]),
          address: unescapeField(fields[2]),
          value: unescapeField(fields[3]),
        });
      } else if (fields[0] === "PROTECTED") {
        if (fields.length !== 3 || protectedCells.length >= MAX_PROTECTED) malformed();
        protectedCells.push({
          sheet_id: unescapeField(fields[1]),
          address: unescapeField(fields[2]),
        });
      } else malformed();
    });
    if (base === null || snapshot === null) malformed();
    var seen = new Set();
    cells.forEach(function (cell) {
      var key = cellKey(cell.sheet_id, cell.address);
      if (seen.has(key)) malformed();
      seen.add(key);
    });
    return {
      base_revision: base,
      snapshot_revision: snapshot,
      cells: cells,
      edits: edits,
      protected: protectedCells,
    };
  }
  function encodeResponse(outcome) {
    var result = outcome || { ok: false, code: "malformed-encoding", detail: "" };
    if (!result.ok) {
      return RESPONSE_HEADER + "\nSTATUS\trefused\t" + String(result.code || "malformed-encoding") +
        "\t" + escapeField(result.detail || "") + "\n";
    }
    var plan = result.plan || { base_revision: "", changes: [] };
    var out = RESPONSE_HEADER + "\nSTATUS\tok\nPLAN\t" + escapeField(plan.base_revision || "") + "\n";
    (plan.changes || []).forEach(function (change) {
      out += "CHANGE\t" + escapeField(change.sheet_id) + "\t" + escapeField(change.address) +
        "\t" + escapeField(change.before) + "\t" + escapeField(change.after) + "\n";
    });
    return out;
  }
  function decodeResponse(input) {
    var lines = String(input == null ? "" : input).split("\n");
    if (lines.shift() !== RESPONSE_HEADER) malformed();
    var status = null;
    var base = null;
    var changes = [];
    lines.forEach(function (line) {
      if (!line) return;
      var fields = line.split("\t");
      if (fields[0] === "STATUS") {
        if (status !== null) malformed();
        if (fields[1] === "ok" && fields.length === 2) status = "ok";
        else if (fields[1] === "refused" && fields.length === 4) {
          status = { code: fields[2], detail: unescapeField(fields[3]) };
        } else malformed();
      } else if (fields[0] === "PLAN") {
        if (fields.length !== 2 || base !== null) malformed();
        base = unescapeField(fields[1]);
      } else if (fields[0] === "CHANGE") {
        if (fields.length !== 5) malformed();
        changes.push({
          sheet_id: unescapeField(fields[1]),
          address: unescapeField(fields[2]),
          before: unescapeField(fields[3]),
          after: unescapeField(fields[4]),
        });
      } else malformed();
    });
    if (status === "ok") {
      if (base === null) malformed();
      return { ok: true, plan: { base_revision: base, changes: changes } };
    }
    if (status && typeof status === "object") {
      if (base !== null || changes.length) malformed();
      return { ok: false, code: status.code, detail: status.detail };
    }
    malformed();
  }
  function planScenarioText(input) {
    return encodeResponse(stageScenario(decodeRequest(input)));
  }

  return {
    REQUEST_HEADER: REQUEST_HEADER,
    RESPONSE_HEADER: RESPONSE_HEADER,
    PROTOCOL_VERSION: PROTOCOL_VERSION,
    MAX_EDITS: MAX_EDITS,
    MAX_CELLS: MAX_CELLS,
    MAX_PROTECTED: MAX_PROTECTED,
    escapeField: escapeField,
    unescapeField: unescapeField,
    normalizeRequest: normalizeRequest,
    stageScenario: stageScenario,
    encodeRequest: encodeRequest,
    decodeRequest: decodeRequest,
    encodeResponse: encodeResponse,
    decodeResponse: decodeResponse,
    planScenarioText: planScenarioText,
  };
});
