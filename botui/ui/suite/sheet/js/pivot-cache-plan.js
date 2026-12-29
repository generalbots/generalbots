"use strict";
/*
 * #4838 — browser-side mirror of the shared Rust typed pivot-cache planner.
 *
 * The Rust `plan_pivot_items` function (botsheet-core/types/pivot_cache.rs)
 * is the authority and compiles to WASM (botsheet-core/pivot-wasm). This
 * dependency-free module (with pivot-cache-values.js) mirrors its typed
 * identity, per-field shared-item dictionary, record indexes, validation and
 * `gb-pivot-cache-v1` text protocol so the worker falls back byte-for-byte
 * when WASM is unavailable. A plan is preview/cache metadata only: it never
 * writes cells or reports a saved edit.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("./pivot-cache-values.js"));
  } else {
    root.GBSheetPivotPlan = factory(root.GBSheetPivotValues);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (values) {
  "use strict";
  var REQUEST_HEADER = "gb-pivot-cache-v1";
  var RESPONSE_HEADER = "gb-pivot-cache-response-v1";
  var PROTOCOL_VERSION = 1;
  var MAX_INPUT_CHARS = 512 * 1024;
  var MAX_OUTPUT_BYTES = 1024 * 1024;
  var MAX_COLUMNS = values.MAX_COLUMNS;
  var MAX_ROWS = values.MAX_ROWS;
  var pivotFailure = values.pivotFailure;
  var escapeField = values.escapeField;
  var unescapeField = values.unescapeField;
  var parseU32 = values.parseU32;
  var parseColumns = values.parseColumns;
  var parseFlag = values.parseFlag;
  var flag = values.flag;
  var codeError = values.codeError;
  var normalizeValue = values.normalizeValue;
  var resolveValue = values.resolveValue;
  var cloneValue = values.cloneValue;
  var encodeValueToken = values.encodeValueToken;
  var decodeValueToken = values.decodeValueToken;
  var itemKey = values.itemKey;
  var refreshMetadata = values.refreshMetadata;
  var emptyField = values.emptyField;
  var detailWidth = values.detailWidth;
  var detailFieldCount = values.detailFieldCount;
  var detailRecordWidth = values.detailRecordWidth;
  var detailUnresolved = values.detailUnresolved;
  var detailTooMany = values.detailTooMany;
  var detailBlankItem = values.detailBlankItem;
  var detailNonFiniteItem = values.detailNonFiniteItem;
  var detailNonFiniteInput = values.detailNonFiniteInput;
  var detailDuplicate = values.detailDuplicate;
  var throwFailure = values.throwFailure;

  function validatePlan(plan) {
    if (!plan || typeof plan !== "object" || !Array.isArray(plan.fields) ||
        !Array.isArray(plan.records) || !Number.isInteger(plan.columns)) {
      return pivotFailure("malformed-encoding", "malformed pivot plan");
    }
    if (plan.fields.length !== plan.columns) {
      return pivotFailure("field-count-mismatch",
        detailFieldCount(plan.columns, plan.fields.length));
    }
    for (var column = 0; column < plan.fields.length; column += 1) {
      var field = plan.fields[column];
      var items = field && Array.isArray(field.sharedItems) ? field.sharedItems : [];
      var seen = Object.create(null);
      for (var position = 0; position < items.length; position += 1) {
        var item = normalizeValue(items[position]);
        if (item.kind === "number" && !isFinite(item.value)) {
          return pivotFailure("non-finite-number", detailNonFiniteItem(column, position));
        }
        var key = itemKey(item);
        if (key === null) {
          return pivotFailure("blank-shared-item", detailBlankItem(column, position));
        }
        if (seen[key]) {
          return pivotFailure("duplicate-shared-item", detailDuplicate(column, position));
        }
        seen[key] = true;
      }
    }
    for (var recordIndex = 0; recordIndex < plan.records.length; recordIndex += 1) {
      var record = plan.records[recordIndex];
      var cells = record && Array.isArray(record.cells) ? record.cells : null;
      if (!cells) {
        return pivotFailure("malformed-encoding", "malformed pivot plan record");
      }
      if (cells.length !== plan.columns) {
        return pivotFailure("record-width-mismatch",
          detailRecordWidth(recordIndex, plan.columns, cells.length));
      }
      for (var cellColumn = 0; cellColumn < cells.length; cellColumn += 1) {
        var index = cells[cellColumn];
        if (index === null || index === undefined) continue;
        var count = plan.fields[cellColumn] && Array.isArray(plan.fields[cellColumn].sharedItems)
          ? plan.fields[cellColumn].sharedItems.length : 0;
        if (!Number.isInteger(index) || index < 0 || index >= count) {
          return pivotFailure("unresolved-item-index",
            detailUnresolved(cellColumn, recordIndex, index, count));
        }
      }
    }
    return { ok: true };
  }
  function planPivotItems(columns, rows) {
    var fields = [];
    var lookups = [];
    for (var c = 0; c < columns; c += 1) {
      fields.push(emptyField());
      lookups.push(new Map());
    }
    var records = [];
    for (var rowIndex = 0; rowIndex < rows.length; rowIndex += 1) {
      var row = rows[rowIndex];
      if (!Array.isArray(row) || row.length !== columns) {
        throwFailure("width-mismatch", detailWidth(rowIndex, columns,
          Array.isArray(row) ? row.length : 0));
      }
      var values = row.map(function (cell) { return resolveValue(normalizeValue(cell)); });
      var allBlank = values.every(function (value) { return value.kind === "blank"; });
      if (allBlank) continue;
      var cells = new Array(columns);
      for (var col = 0; col < columns; col += 1) {
        var value = values[col];
        if (value.kind === "blank") {
          fields[col].containsBlank = true;
          cells[col] = null;
          continue;
        }
        if (value.kind === "number" && !isFinite(value.value)) {
          throwFailure("non-finite-input", detailNonFiniteInput(col, rowIndex));
        }
        var key = itemKey(value);
        if (key === null) {
          throwFailure("blank-shared-item", detailBlankItem(col, rowIndex));
        }
        var lookup = lookups[col];
        var index = lookup.get(key);
        if (index === undefined) {
          var next = fields[col].sharedItems.length;
          if (next > 4294967295) throwFailure("too-many-items", detailTooMany(col));
          fields[col].sharedItems.push(cloneValue(value));
          lookup.set(key, next);
          index = next;
        }
        cells[col] = index;
      }
      records.push({ cells: cells });
    }
    fields.forEach(refreshMetadata);
    var plan = { columns: columns, fields: fields, records: records };
    var checked = validatePlan(plan);
    if (!checked.ok) throwFailure(checked.code, checked.detail);
    return plan;
  }
  function normalizeRequest(request) {
    if (!request || typeof request !== "object") throw codeError("malformed-encoding");
    var columns = Number(request.columns);
    if (!Number.isInteger(columns) || columns < 1 || columns > MAX_COLUMNS) {
      throw codeError("malformed-encoding");
    }
    if (!Array.isArray(request.rows) || request.rows.length > MAX_ROWS) {
      throw codeError("malformed-encoding");
    }
    var rows = request.rows.map(function (row) {
      if (!Array.isArray(row)) throw codeError("malformed-encoding");
      return row.map(normalizeValue);
    });
    return { columns: columns, rows: rows };
  }
  function planPivot(request) {
    try {
      var normalized = normalizeRequest(request);
      return { ok: true, plan: planPivotItems(normalized.columns, normalized.rows) };
    } catch (error) {
      if (error && error.pivotFailure) {
        return pivotFailure(error.pivotFailure.code, error.pivotFailure.detail);
      }
      if (error && error.code === "malformed-encoding") {
        return pivotFailure("malformed-encoding", error.message || "malformed-encoding");
      }
      throw error;
    }
  }
  function encodePlanRequest(request) {
    var normalized = normalizeRequest(request);
    var lines = [REQUEST_HEADER, "OP\tplan", "COLS\t" + normalized.columns];
    normalized.rows.forEach(function (row) {
      lines.push("ROW\t" + row.map(encodeValueToken).join("\t"));
    });
    return lines.join("\n") + "\n";
  }
  function encodeValidateRequest(plan) {
    if (!plan || typeof plan !== "object" || !Number.isInteger(plan.columns)) {
      throw codeError("malformed-encoding");
    }
    var fields = Array.isArray(plan.fields) ? plan.fields : [];
    var records = Array.isArray(plan.records) ? plan.records : [];
    var lines = [REQUEST_HEADER, "OP\tvalidate", "COLS\t" + plan.columns];
    fields.forEach(function (field, index) {
      var f = field || {};
      lines.push([
        "FIELD", index,
        flag(f.containsString), flag(f.containsNumber), flag(f.containsInteger),
        flag(f.containsBoolean), flag(f.containsError), flag(f.containsBlank),
        flag(f.containsMixedTypes)
      ].join("\t"));
    });
    fields.forEach(function (field, index) {
      var items = field && Array.isArray(field.sharedItems) ? field.sharedItems : [];
      items.forEach(function (item, position) {
        lines.push("ITEM\t" + index + "\t" + position + "\t" + encodeValueToken(item));
      });
    });
    records.forEach(function (record) {
      var cells = record && Array.isArray(record.cells) ? record.cells : [];
      var tokens = cells.map(function (cell) {
        if (cell === null || cell === undefined) return "-";
        if (!Number.isInteger(Number(cell))) throw codeError("malformed-encoding");
        return String(Number(cell));
      });
      lines.push("RECORD" + (tokens.length ? "\t" + tokens.join("\t") : ""));
    });
    return lines.join("\n") + "\n";
  }
  function encodeResponse(outcome) {
    if (outcome && outcome.ok === true) {
      var plan = outcome.plan || null;
      var lines = [RESPONSE_HEADER, "STATUS\tok"];
      if (plan) {
        lines.push("COLS\t" + plan.columns);
        plan.fields.forEach(function (field, index) {
          lines.push([
            "FIELD", index,
            flag(field.containsString), flag(field.containsNumber), flag(field.containsInteger),
            flag(field.containsBoolean), flag(field.containsError), flag(field.containsBlank),
            flag(field.containsMixedTypes)
          ].join("\t"));
        });
        plan.fields.forEach(function (field, index) {
          field.sharedItems.forEach(function (item, position) {
            lines.push("ITEM\t" + index + "\t" + position + "\t" + encodeValueToken(item));
          });
        });
        plan.records.forEach(function (record) {
          lines.push("RECORD\t" + record.cells.map(function (cell) {
            return cell === null || cell === undefined ? "-" : String(cell);
          }).join("\t"));
        });
      }
      return lines.join("\n") + "\n";
    }
    var failure = outcome || {};
    return RESPONSE_HEADER + "\nSTATUS\trefused\t" +
      String(failure.code || "malformed-encoding") + "\t" +
      escapeField(failure.detail || "") + "\n";
  }
  function decodePlanBody(lines, columns) {
    var fields = [];
    var seenFields = [];
    for (var c = 0; c < columns; c += 1) {
      fields.push(emptyField());
      seenFields.push(false);
    }
    var records = [];
    for (var i = 0; i < lines.length; i += 1) {
      var line = lines[i];
      if (!line) continue;
      var tokens = line.split("\t");
      if (tokens[0] === "FIELD") {
        if (tokens.length !== 9) throw codeError("malformed-encoding");
        var column = parseU32(tokens[1]);
        if (column >= columns || seenFields[column]) throw codeError("malformed-encoding");
        seenFields[column] = true;
        fields[column].containsString = parseFlag(tokens[2]);
        fields[column].containsNumber = parseFlag(tokens[3]);
        fields[column].containsInteger = parseFlag(tokens[4]);
        fields[column].containsBoolean = parseFlag(tokens[5]);
        fields[column].containsError = parseFlag(tokens[6]);
        fields[column].containsBlank = parseFlag(tokens[7]);
        fields[column].containsMixedTypes = parseFlag(tokens[8]);
      } else if (tokens[0] === "ITEM") {
        if (tokens.length !== 4) throw codeError("malformed-encoding");
        var itemColumn = parseU32(tokens[1]);
        var position = parseU32(tokens[2]);
        if (itemColumn >= columns || position !== fields[itemColumn].sharedItems.length) {
          throw codeError("malformed-encoding");
        }
        fields[itemColumn].sharedItems.push(decodeValueToken(tokens[3]));
      } else if (tokens[0] === "RECORD") {
        if (tokens.length !== columns + 1) throw codeError("malformed-encoding");
        var cells = [];
        for (var k = 1; k < tokens.length; k += 1) {
          cells.push(tokens[k] === "-" ? null : parseU32(tokens[k]));
        }
        records.push({ cells: cells });
      } else {
        throw codeError("malformed-encoding");
      }
    }
    return { columns: columns, fields: fields, records: records };
  }
  function decodeRequestText(input) {
    var lines = String(input == null ? "" : input).split(/\r?\n/);
    if (lines[0] !== REQUEST_HEADER) throw codeError("malformed-encoding");
    var op = lines[1];
    if (op === "OP\tplan") {
      var columns = null;
      var rows = [];
      for (var i = 2; i < lines.length; i += 1) {
        var line = lines[i];
        if (!line) continue;
        var tokens = line.split("\t");
        if (tokens[0] === "COLS") {
          if (tokens.length !== 2 || columns !== null) throw codeError("malformed-encoding");
          columns = parseColumns(tokens[1]);
        } else if (tokens[0] === "ROW") {
          if (columns === null || tokens.length !== columns + 1 || rows.length >= MAX_ROWS) {
            throw codeError("malformed-encoding");
          }
          rows.push(tokens.slice(1).map(decodeValueToken));
        } else {
          throw codeError("malformed-encoding");
        }
      }
      if (columns === null) throw codeError("malformed-encoding");
      return { op: "plan", columns: columns, rows: rows };
    }
    if (op === "OP\tvalidate") {
      var validateColumns = null;
      var body = [];
      for (var j = 2; j < lines.length; j += 1) {
        var validateLine = lines[j];
        if (!validateLine) continue;
        var validateTokens = validateLine.split("\t");
        if (validateTokens[0] === "COLS") {
          if (validateTokens.length !== 2 || validateColumns !== null) {
            throw codeError("malformed-encoding");
          }
          validateColumns = parseColumns(validateTokens[1]);
        } else {
          body.push(validateLine);
        }
      }
      if (validateColumns === null) throw codeError("malformed-encoding");
      return { op: "validate", plan: decodePlanBody(body, validateColumns) };
    }
    throw codeError("malformed-encoding");
  }
  function decodeResponse(input) {
    var lines = String(input == null ? "" : input).split(/\r?\n/);
    if (lines[0] !== RESPONSE_HEADER) throw codeError("malformed-encoding");
    var status = lines[1] || "";
    var tokens = status.split("\t");
    if (tokens.length === 4 && tokens[0] === "STATUS" && tokens[1] === "refused") {
      return { ok: false, code: tokens[2], detail: unescapeField(tokens[3]) };
    }
    if (tokens.length !== 2 || tokens[0] !== "STATUS" || tokens[1] !== "ok") {
      throw codeError("malformed-encoding");
    }
    var rest = lines.slice(2).filter(function (line) { return line !== ""; });
    if (!rest.length) return { ok: true, plan: null };
    var columns = null;
    var body = [];
    for (var i = 0; i < rest.length; i += 1) {
      var line = rest[i];
      var fields = line.split("\t");
      if (fields[0] === "COLS") {
        if (fields.length !== 2 || columns !== null) throw codeError("malformed-encoding");
        columns = parseColumns(fields[1]);
      } else {
        body.push(line);
      }
    }
    if (columns === null) throw codeError("malformed-encoding");
    return { ok: true, plan: decodePlanBody(body, columns) };
  }
  function planPivotText(input) {
    var request = decodeRequestText(input);
    if (request.op === "plan") {
      var outcome = planPivot({ columns: request.columns, rows: request.rows });
      return encodeResponse(outcome);
    }
    var checked = validatePlan(request.plan);
    return encodeResponse(checked);
  }

  return {
    PROTOCOL_VERSION: PROTOCOL_VERSION,
    REQUEST_HEADER: REQUEST_HEADER,
    RESPONSE_HEADER: RESPONSE_HEADER,
    MAX_INPUT_CHARS: MAX_INPUT_CHARS,
    MAX_OUTPUT_BYTES: MAX_OUTPUT_BYTES,
    MAX_COLUMNS: MAX_COLUMNS,
    MAX_ROWS: MAX_ROWS,
    escapeField: values.escapeField,
    unescapeField: values.unescapeField,
    canonicalErrorLiteral: values.canonicalErrorLiteral,
    fromUntypedText: values.fromUntypedText,
    fromCell: values.fromCell,
    valueFromCell: values.valueFromCell,
    normalizeValue: values.normalizeValue,
    resolveValue: values.resolveValue,
    encodeValueToken: values.encodeValueToken,
    decodeValueToken: values.decodeValueToken,
    normalizeRequest: normalizeRequest,
    planPivotItems: planPivotItems,
    planPivot: planPivot,
    validatePlan: validatePlan,
    encodePlanRequest: encodePlanRequest,
    encodeValidateRequest: encodeValidateRequest,
    encodeResponse: encodeResponse,
    decodeRequestText: decodeRequestText,
    decodeResponse: decodeResponse,
    planPivotText: planPivotText
  };
});