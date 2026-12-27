"use strict";
/*
 * #4846 — browser-side mirror of the shared Rust merged-table occupancy and
 * row-insertion planner.
 *
 * The Rust function `plan_merged_row_insert` is the authority and compiles to
 * WASM (table-merged-wasm). This dependency-free script is the worker fallback
 * and implements the exact same deterministic rules and `gb-table-merged-v1`
 * text protocol. A preview never reports a saved edit.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSlidesTableMergedRules = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var MAX_TABLE_ROWS = 1000;
  var MAX_TABLE_COLS = 1000;
  var MAX_TABLE_CELLS = 10000;
  var HEADER = "gb-table-merged-v1";

  function refusal(code) {
    return { status: "refused", refusal: { code: code } };
  }
  function safeAdd(a, b) {
    var value = a + b;
    return Number.isSafeInteger(value) ? value : null;
  }
  function safeMultiply(a, b) {
    var value = a * b;
    return Number.isSafeInteger(value) ? value : null;
  }
  function boundaryCrossesSpan(first, height, before) {
    if (height === 0) return null;
    var end = safeAdd(first, height);
    if (end === null) return null;
    return first < before && before < end;
  }
  function buildOccupancy(rows, cols, cells) {
    if (rows === 0 || cols === 0) return refusal("empty-grid");
    var total = safeMultiply(rows, cols);
    if (total === null) return refusal("grid-size-overflow");
    if (rows > MAX_TABLE_ROWS || cols > MAX_TABLE_COLS || total > MAX_TABLE_CELLS) {
      return refusal("grid-too-large");
    }
    var slots = new Array(total);
    var i;
    for (i = 0; i < total; i += 1) slots[i] = null;
    for (i = 0; i < cells.length; i += 1) {
      var cell = cells[i];
      if (cell.h_merge || cell.v_merge) continue;
      if (cell.row >= rows || cell.col >= cols) return refusal("cell-out-of-bounds");
      if (cell.grid_span === 0 || cell.row_span === 0) return refusal("zero-span");
      var endRow = safeAdd(cell.row, cell.row_span);
      if (endRow === null || endRow > rows) return refusal("span-out-of-bounds");
      var endCol = safeAdd(cell.col, cell.grid_span);
      if (endCol === null || endCol > cols) return refusal("span-out-of-bounds");
      for (var r = cell.row; r < endRow; r += 1) {
        for (var c = cell.col; c < endCol; c += 1) {
          var slot = r * cols + c;
          if (slots[slot] !== null) return refusal("overlapping-owners");
          slots[slot] = {
            row: cell.row, col: cell.col,
            origin: r === cell.row && c === cell.col
          };
        }
      }
    }
    for (i = 0; i < cells.length; i += 1) {
      var continuation = cells[i];
      if (!continuation.h_merge && !continuation.v_merge) continue;
      if (continuation.row >= rows || continuation.col >= cols) return refusal("cell-out-of-bounds");
      if (continuation.grid_span === 0 || continuation.row_span === 0) return refusal("zero-span");
      var owner = slots[continuation.row * cols + continuation.col];
      if (!owner) return refusal("continuation-without-owner");
      if (owner.origin) return refusal("malformed-continuation");
      if (continuation.h_merge && !(owner.row === continuation.row && owner.col < continuation.col)) {
        return refusal("malformed-continuation");
      }
      if (continuation.v_merge && !(owner.col <= continuation.col && owner.row < continuation.row)) {
        return refusal("malformed-continuation");
      }
    }
    var owners = [];
    for (i = 0; i < total; i += 1) {
      if (!slots[i]) return refusal("incomplete-coverage");
      owners.push(slots[i]);
    }
    return { status: "ok", owners: owners };
  }
  function ordinaryRow(row, cols, owners, cells) {
    for (var col = 0; col < cols; col += 1) {
      var owner = owners[row * cols + col];
      if (!owner || !owner.origin || owner.row !== row || owner.col !== col) return false;
    }
    for (var i = 0; i < cells.length; i += 1) {
      var cell = cells[i];
      if (cell.row === row && (cell.h_merge || cell.v_merge ||
          cell.grid_span !== 1 || cell.row_span !== 1 || cell.col >= cols)) {
        return false;
      }
    }
    return true;
  }
  function selectTemplateRow(rows, cols, before, owners, cells) {
    for (var row = before; row < rows; row += 1) {
      if (ordinaryRow(row, cols, owners, cells)) return row;
    }
    for (var previous = Math.min(before, rows) - 1; previous >= 0; previous -= 1) {
      if (ordinaryRow(previous, cols, owners, cells)) return previous;
    }
    return null;
  }
  function makeInsertedId(before, rowIds) {
    var id = "new-row-" + before;
    var suffix = 1;
    while (rowIds.indexOf(id) >= 0) {
      id = "new-row-" + before + "-" + suffix;
      suffix += 1;
    }
    return id;
  }
  function plan(rows, cols, cells, before, rowIds) {
    var occupancy = buildOccupancy(rows, cols, cells);
    if (occupancy.status !== "ok") return occupancy;
    var ownersBefore = occupancy.owners;
    if (before > rows) return refusal("boundary-out-of-range");
    for (var i = 0; i < cells.length; i += 1) {
      var cell = cells[i];
      if (cell.h_merge || cell.v_merge || cell.row_span <= 1) continue;
      if (safeAdd(cell.row, cell.row_span) === null) return refusal("span-out-of-bounds");
      if (boundaryCrossesSpan(cell.row, cell.row_span, before) === true) {
        return refusal("crosses-vertical-span");
      }
    }
    var templateRow = selectTemplateRow(rows, cols, before, ownersBefore, cells);
    if (templateRow === null) return refusal("missing-template");
    var supplied = Array.isArray(rowIds) ? rowIds : [];
    if (supplied.length && supplied.length !== rows) return refusal("row-ids-mismatch");
    var remappedIds = supplied.length ? supplied.slice() : [];
    if (!remappedIds.length) {
      for (var r = 0; r < rows; r += 1) remappedIds.push("r" + r);
    }
    var insertedId = makeInsertedId(before, remappedIds);
    remappedIds.splice(before, 0, insertedId);
    var newRows = safeAdd(rows, 1);
    if (newRows === null) return refusal("grid-size-overflow");
    if (newRows > MAX_TABLE_ROWS) return refusal("grid-too-large");
    var newTotal = safeMultiply(newRows, cols);
    if (newTotal === null) return refusal("grid-size-overflow");
    if (newTotal > MAX_TABLE_CELLS) return refusal("grid-too-large");
    var ownersAfter = [];
    for (var newRow = 0; newRow < newRows; newRow += 1) {
      for (var col = 0; col < cols; col += 1) {
        if (newRow === before) {
          ownersAfter.push({ row: newRow, col: col, origin: true });
          continue;
        }
        var sourceRow = newRow < before ? newRow : newRow - 1;
        var owner = ownersBefore[sourceRow * cols + col];
        ownersAfter.push({
          row: owner.row >= before ? owner.row + 1 : owner.row,
          col: owner.col,
          origin: owner.origin
        });
      }
    }
    return {
      status: "ok",
      plan: {
        source_rows: rows,
        columns: cols,
        before: before,
        template_row: templateRow,
        new_rows: newRows,
        owners_before: ownersBefore,
        owners_after: ownersAfter,
        row_ids: remappedIds
      }
    };
  }
  function escapeField(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/%/g, "%25").replace(/\t/g, "%09").replace(/\n/g, "%0A").replace(/\r/g, "%0D");
  }
  function unescapeField(value) {
    return String(value || "").replace(/%0A/g, "\n").replace(/%0D/g, "\r")
      .replace(/%09/g, "\t").replace(/%25/g, "%");
  }
  function parseUnsigned(raw) {
    if (!/^\d+$/.test(String(raw || ""))) return null;
    var value = Number(raw);
    return Number.isSafeInteger(value) ? value : null;
  }
  function encodeRequest(rows, cols, before, rowIds, cells) {
    var out = HEADER + "\n";
    out += "G\t" + rows + "\t" + cols + "\t" + before + "\n";
    var ids = Array.isArray(rowIds) ? rowIds : [];
    out += "R\t" + ids.length;
    ids.forEach(function (id) { out += "\t" + escapeField(id); });
    out += "\n";
    (cells || []).forEach(function (cell) {
      out += "C\t" + cell.row + "\t" + cell.col + "\t" +
        cell.grid_span + "\t" + cell.row_span + "\t" +
        (cell.h_merge ? 1 : 0) + "\t" + (cell.v_merge ? 1 : 0) + "\n";
    });
    return out;
  }
  function decodeRequest(text) {
    var lines = String(text || "").split("\n");
    if (lines.shift() !== HEADER) return { error: "unsupported table merged protocol" };
    var grid = null;
    var rowIds = null;
    var cells = [];
    if (lines.length && lines[lines.length - 1] === "") lines.pop();
    for (var i = 0; i < lines.length; i += 1) {
      var line = lines[i];
      if (!line) continue;
      var fields = line.split("\t");
      if (fields[0] === "G") {
        if (fields.length !== 4 || grid) return { error: "malformed grid row" };
        var rows = parseUnsigned(fields[1]);
        var cols = parseUnsigned(fields[2]);
        var before = parseUnsigned(fields[3]);
        if (rows === null || cols === null || before === null) return { error: "invalid grid row" };
        grid = { rows: rows, cols: cols, before: before };
      } else if (fields[0] === "R") {
        if (fields.length < 2 || rowIds) return { error: "malformed row id row" };
        var count = parseUnsigned(fields[1]);
        if (count === null || fields.length !== count + 2) return { error: "row id count does not match" };
        rowIds = fields.slice(2).map(unescapeField);
      } else if (fields[0] === "C") {
        if (fields.length !== 7) return { error: "malformed cell row" };
        var nums = [];
        for (var f = 1; f <= 4; f += 1) {
          var parsed = parseUnsigned(fields[f]);
          if (parsed === null) return { error: "invalid cell field" };
          nums.push(parsed);
        }
        if ((fields[5] !== "0" && fields[5] !== "1") || (fields[6] !== "0" && fields[6] !== "1")) {
          return { error: "invalid merge flag" };
        }
        cells.push({
          row: nums[0], col: nums[1], grid_span: nums[2], row_span: nums[3],
          h_merge: fields[5] === "1", v_merge: fields[6] === "1"
        });
      } else {
        return { error: "unknown table merged row" };
      }
    }
    if (!grid || !rowIds) return { error: "incomplete request" };
    return { rows: grid.rows, cols: grid.cols, before: grid.before, rowIds: rowIds, cells: cells };
  }
  function encodeOwnerRows(prefix, rows, cols, owners) {
    var out = "";
    for (var row = 0; row < rows; row += 1) {
      out += prefix + "\t" + row;
      for (var col = 0; col < cols; col += 1) {
        var owner = owners[row * cols + col];
        out += "\t" + (owner.row * cols + owner.col) + (owner.origin ? "*" : "");
      }
      out += "\n";
    }
    return out;
  }
  function encodePlan(outcome) {
    var selected = outcome.plan || outcome;
    var out = "ok\n";
    out += "P\t" + selected.source_rows + "\t" + selected.columns + "\t" +
      selected.before + "\t" + selected.template_row + "\t" + selected.new_rows + "\n";
    out += "R\t" + selected.row_ids.length;
    selected.row_ids.forEach(function (id) { out += "\t" + escapeField(id); });
    out += "\n";
    out += encodeOwnerRows("B", selected.source_rows, selected.columns, selected.owners_before);
    out += encodeOwnerRows("A", selected.new_rows, selected.columns, selected.owners_after);
    return out;
  }
  function encodeRefusal(code) {
    return "refused\t" + code + "\n";
  }
  function encodeOutcome(outcome) {
    if (!outcome) return encodeRefusal("malformed-encoding");
    if (outcome.status === "ok") return encodePlan(outcome);
    var code = outcome.refusal && outcome.refusal.code ? outcome.refusal.code : "malformed-encoding";
    return encodeRefusal(code);
  }
  function planText(text) {
    var decoded = decodeRequest(text);
    if (decoded.error) return encodeRefusal("malformed-encoding");
    return encodeOutcome(plan(decoded.rows, decoded.cols, decoded.cells, decoded.before, decoded.rowIds));
  }
  function outcomeFromText(text) {
    var lines = String(text || "").split("\n");
    if (lines[0] === "ok") {
      var p = (lines[1] || "").split("\t");
      if (p[0] === "P" && p.length === 6) {
        return {
          allowed: true,
          code: "ok",
          source_rows: Number(p[1]),
          columns: Number(p[2]),
          before: Number(p[3]),
          template_row: Number(p[4]),
          new_rows: Number(p[5])
        };
      }
      return { allowed: false, code: "malformed-encoding" };
    }
    if (lines[0] && lines[0].indexOf("refused\t") === 0) {
      return { allowed: false, code: String(lines[0]).split("\t")[1] || "malformed-encoding" };
    }
    return { allowed: false, code: "malformed-encoding" };
  }
  return {
    HEADER: HEADER,
    MAX_TABLE_ROWS: MAX_TABLE_ROWS,
    MAX_TABLE_COLS: MAX_TABLE_COLS,
    MAX_TABLE_CELLS: MAX_TABLE_CELLS,
    boundaryCrossesSpan: boundaryCrossesSpan,
    buildOccupancy: buildOccupancy,
    plan: plan,
    encodeRequest: encodeRequest,
    decodeRequest: decodeRequest,
    encodePlan: encodePlan,
    encodeRefusal: encodeRefusal,
    encodeOutcome: encodeOutcome,
    planText: planText,
    outcomeFromText: outcomeFromText
  };
});
