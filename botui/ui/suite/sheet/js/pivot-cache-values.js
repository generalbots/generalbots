"use strict";
/*
 * #4838 — shared typed value classifier and identity rules for the pivot
 * cache planner. Mirrors botserver/crates/botsheet-core/src/types/pivot_cache.rs
 * (plus the small token codec used by the worker/WASM protocol) so native,
 * WASM and browser fallback agree on text IDs vs numbers, blank vs empty text,
 * booleans, errors and stable item keys.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSheetPivotValues = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var MAX_COLUMNS = 16384;
  var MAX_ROWS = 100000;
  var ERROR_CODES = [
    "#DIV/0!", "#N/A", "#NAME?", "#NULL!", "#NUM!", "#REF!", "#VALUE!",
    "#SPILL!", "#CALC!", "#FIELD!", "#BLOCK!", "#CONNECT!", "#UNKNOWN!",
    "#BUSY!", "#GETTING_DATA", "#ERROR!"
  ];
  var NUMERIC_RE = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/;
  var ORDINARY_KINDS = { blank: true, text: true, number: true, boolean: true, error: true };

  function codeError(code, detail) {
    var error = new Error(detail || code || "malformed-encoding");
    error.code = code || "malformed-encoding";
    return error;
  }
  function pivotFailure(code, detail) {
    return { ok: false, code: code, detail: detail };
  }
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
      else throw codeError("malformed-encoding");
    }
    return out;
  }
  function parseU32(raw) {
    if (!/^\d+$/.test(String(raw))) throw codeError("malformed-encoding");
    var value = Number(raw);
    if (!Number.isSafeInteger(value) || value < 0 || value > 4294967295) {
      throw codeError("malformed-encoding");
    }
    return value;
  }
  function parseColumns(raw) {
    var columns = parseU32(raw);
    if (columns < 1 || columns > MAX_COLUMNS) throw codeError("malformed-encoding");
    return columns;
  }
  function parseFlag(raw) {
    if (raw === "1") return true;
    if (raw === "0") return false;
    throw codeError("malformed-encoding");
  }
  function flag(value) {
    return value ? "1" : "0";
  }
  function asciiLower(text) {
    return String(text).replace(/[A-Z]/g, function (ch) {
      return String.fromCharCode(ch.charCodeAt(0) + 32);
    });
  }
  function canonicalErrorLiteral(literal) {
    var lowered = asciiLower(literal);
    for (var i = 0; i < ERROR_CODES.length; i += 1) {
      if (asciiLower(ERROR_CODES[i]) === lowered) return ERROR_CODES[i];
    }
    return null;
  }
  function canonicalNumber(value) {
    if (typeof value !== "number" || !isFinite(value)) return null;
    return value === 0 ? 0 : value;
  }
  function looksLikeTextIdentifier(value) {
    var trimmed = String(value).trim();
    return trimmed.length >= 2 && trimmed.charAt(0) === "0" &&
      /^[0-9]+$/.test(trimmed.slice(1));
  }
  function parseFiniteNumber(text) {
    if (!NUMERIC_RE.test(text)) return null;
    var value = Number(text);
    return isFinite(value) ? value : null;
  }
  function cloneValue(value) {
    if (!value || typeof value !== "object") return { kind: "blank" };
    if (value.kind === "blank") return { kind: "blank" };
    if (value.kind === "number") return { kind: "number", value: Number(value.value) };
    if (value.kind === "boolean") return { kind: "boolean", value: !!value.value };
    if (value.kind === "text" || value.kind === "error" || value.kind === "legacy") {
      return { kind: value.kind, value: String(value.value == null ? "" : value.value) };
    }
    return { kind: "blank" };
  }
  function fromUntypedText(text) {
    if (looksLikeTextIdentifier(text)) return { kind: "text", value: text };
    var trimmed = String(text).trim();
    if (trimmed !== "") {
      var number = parseFiniteNumber(trimmed);
      if (number !== null) return { kind: "number", value: canonicalNumber(number) };
      var lower = asciiLower(trimmed);
      if (lower === "true") return { kind: "boolean", value: true };
      if (lower === "false") return { kind: "boolean", value: false };
      var error = canonicalErrorLiteral(trimmed);
      if (error) return { kind: "error", value: error };
    }
    return { kind: "text", value: String(text) };
  }
  function normalizeTyped(typed) {
    if (typed === null || typed === undefined) return null;
    if (typeof typed === "number") return { kind: "number", value: typed };
    if (typeof typed === "string") return { kind: "text", value: typed };
    if (typeof typed === "boolean") return { kind: "boolean", value: typed };
    if (typeof typed !== "object") return null;
    var tag = typed.t !== undefined ? asciiLower(String(typed.t)) : asciiLower(String(typed.kind || ""));
    if (tag === "empty" || tag === "blank") return { kind: "blank" };
    if (tag === "bool") tag = "boolean";
    if (tag === "number") return { kind: "number", value: Number(typed.v) };
    if (tag === "text") return { kind: "text", value: String(typed.v == null ? "" : typed.v) };
    if (tag === "boolean") return { kind: "boolean", value: !!typed.v };
    if (tag === "error") return { kind: "error", value: String(typed.v == null ? "" : typed.v) };
    if (Object.prototype.hasOwnProperty.call(typed, "Number")) {
      return { kind: "number", value: Number(typed.Number) };
    }
    if (Object.prototype.hasOwnProperty.call(typed, "Text")) {
      return { kind: "text", value: String(typed.Text) };
    }
    if (Object.prototype.hasOwnProperty.call(typed, "Bool")) {
      return { kind: "boolean", value: !!typed.Bool };
    }
    if (Object.prototype.hasOwnProperty.call(typed, "Error")) {
      return { kind: "error", value: String(typed.Error) };
    }
    return null;
  }
  function fromCell(typed, display) {
    var normalized = normalizeTyped(typed);
    if (normalized) {
      if (normalized.kind === "blank") return { kind: "blank" };
      if (normalized.kind === "number") {
        var number = canonicalNumber(normalized.value);
        return number === null
          ? { kind: "error", value: "#NUM!" }
          : { kind: "number", value: number };
      }
      if (normalized.kind === "text") {
        return { kind: "text", value: String(normalized.value == null ? "" : normalized.value) };
      }
      if (normalized.kind === "boolean") {
        return { kind: "boolean", value: !!normalized.value };
      }
      if (normalized.kind === "error") {
        return { kind: "error", value: String(normalized.value == null ? "" : normalized.value) };
      }
    }
    if (display === null || display === undefined) return { kind: "blank" };
    return fromUntypedText(String(display));
  }
  function valueFromCell(cell) {
    if (cell === null || cell === undefined) return fromCell(null, null);
    if (typeof cell !== "object") {
      if (typeof cell === "number") return fromCell({ t: "number", v: cell }, null);
      if (typeof cell === "boolean") return fromCell({ t: "bool", v: cell }, null);
      return fromCell(null, String(cell));
    }
    var typed = cell.typed !== undefined ? cell.typed : null;
    var display = null;
    if (cell.value !== undefined && cell.value !== null) display = String(cell.value);
    else if (cell.v !== undefined && cell.v !== null) display = String(cell.v);
    return fromCell(typed, display);
  }
  function normalizeValue(value) {
    if (value === null || value === undefined) return { kind: "blank" };
    if (typeof value === "object" && typeof value.kind === "string") {
      if (value.kind === "legacy") return { kind: "legacy", value: String(value.value == null ? "" : value.value) };
      if (!ORDINARY_KINDS[value.kind]) throw codeError("malformed-encoding");
      return cloneValue(value);
    }
    if (typeof value === "string" || typeof value === "number" || typeof value === "boolean") {
      return fromCell(null, String(value));
    }
    return valueFromCell(value);
  }
  function resolveValue(value) {
    return value && value.kind === "legacy"
      ? fromUntypedText(String(value.value == null ? "" : value.value))
      : value;
  }
  function numberBits(value) {
    var number = Number(value);
    if (typeof DataView !== "function") {
      return (number === 0 ? "0" : String(number));
    }
    var view = new DataView(new ArrayBuffer(8));
    view.setFloat64(0, number, false);
    var hi = view.getUint32(0, false).toString(16).padStart(8, "0");
    var lo = view.getUint32(4, false).toString(16).padStart(8, "0");
    return hi + lo;
  }
  function bitsNumber(hex) {
    if (!/^[0-9a-fA-F]{16}$/.test(hex)) throw codeError("malformed-encoding");
    if (typeof DataView !== "function") throw codeError("malformed-encoding");
    var view = new DataView(new ArrayBuffer(8));
    view.setUint32(0, parseInt(hex.slice(0, 8), 16), false);
    view.setUint32(4, parseInt(hex.slice(8, 16), 16), false);
    return view.getFloat64(0, false);
  }
  function encodeValueToken(value) {
    var item = resolveValue(normalizeValue(value));
    if (item.kind === "blank") return "blank";
    if (item.kind === "text") return "text:" + escapeField(item.value);
    if (item.kind === "number") return "number:" + numberBits(item.value);
    if (item.kind === "boolean") return item.value ? "bool:1" : "bool:0";
    if (item.kind === "error") return "error:" + escapeField(item.value);
    throw codeError("malformed-encoding");
  }
  function decodeValueToken(token) {
    if (token === "blank") return { kind: "blank" };
    if (token === "bool:1") return { kind: "boolean", value: true };
    if (token === "bool:0") return { kind: "boolean", value: false };
    if (token.indexOf("text:") === 0) {
      return { kind: "text", value: unescapeField(token.slice(5)) };
    }
    if (token.indexOf("error:") === 0) {
      return { kind: "error", value: unescapeField(token.slice(6)) };
    }
    if (token.indexOf("legacy:") === 0) {
      return fromUntypedText(unescapeField(token.slice(7)));
    }
    if (token.indexOf("number:") === 0) {
      return { kind: "number", value: bitsNumber(token.slice(7)) };
    }
    throw codeError("malformed-encoding");
  }
  function itemKey(value) {
    if (!value || value.kind === "blank") return null;
    if (value.kind === "text") return JSON.stringify(["text", String(value.value)]);
    if (value.kind === "error") return JSON.stringify(["error", String(value.value)]);
    if (value.kind === "boolean") return JSON.stringify(["boolean", !!value.value]);
    if (value.kind === "number") {
      var canonical = canonicalNumber(Number(value.value));
      if (canonical === null) return JSON.stringify(["number", "non-finite", String(value.value)]);
      return JSON.stringify(["number", numberBits(canonical)]);
    }
    return null;
  }
  function refreshMetadata(field) {
    field.containsString = false;
    field.containsNumber = false;
    field.containsInteger = false;
    field.containsBoolean = false;
    field.containsError = false;
    var kinds = 0;
    var allIntegers = true;
    for (var i = 0; i < field.sharedItems.length; i += 1) {
      var item = field.sharedItems[i];
      if (item.kind === "blank") continue;
      if (item.kind === "text") {
        if (!field.containsString) { field.containsString = true; kinds += 1; }
      } else if (item.kind === "number") {
        if (!field.containsNumber) { field.containsNumber = true; kinds += 1; }
        if (!isFinite(item.value) || item.value % 1 !== 0) allIntegers = false;
      } else if (item.kind === "boolean") {
        if (!field.containsBoolean) { field.containsBoolean = true; kinds += 1; }
      } else if (item.kind === "error") {
        if (!field.containsError) { field.containsError = true; kinds += 1; }
      }
    }
    field.containsInteger = field.containsNumber && allIntegers;
    field.containsMixedTypes = kinds > 1;
  }
  function emptyField() {
    return {
      sharedItems: [],
      containsBlank: false,
      containsString: false,
      containsNumber: false,
      containsInteger: false,
      containsBoolean: false,
      containsError: false,
      containsMixedTypes: false
    };
  }
  function detailWidth(row, expected, actual) {
    return "pivot cache row " + row + " has " + actual + " cells; expected " + expected;
  }
  function detailFieldCount(expected, actual) {
    return "pivot cache has " + actual + " fields; expected " + expected;
  }
  function detailRecordWidth(record, expected, actual) {
    return "pivot cache record " + record + " has " + actual + " cells; expected " + expected;
  }
  function detailUnresolved(column, record, index, count) {
    return "pivot cache record " + record + " column " + column +
      " references unresolved shared item " + index + " (count " + count + ")";
  }
  function detailTooMany(column) {
    return "pivot cache column " + column + " exceeds the item index range";
  }
  function detailBlankItem(column, position) {
    return "pivot cache column " + column + " shared item " + position + " is blank";
  }
  function detailNonFiniteItem(column, position) {
    return "pivot cache column " + column + " shared item " + position + " is not finite";
  }
  function detailNonFiniteInput(column, row) {
    return "pivot cache column " + column + " row " + row + " is not a finite number";
  }
  function detailDuplicate(column, position) {
    return "pivot cache column " + column + " shared item " + position + " duplicates an earlier item";
  }
  function throwFailure(code, detail) {
    var error = new Error(detail);
    error.pivotFailure = { code: code, detail: detail };
    throw error;
  }
  return {
    MAX_COLUMNS: MAX_COLUMNS,
    MAX_ROWS: MAX_ROWS,
    codeError: codeError,
    pivotFailure: pivotFailure,
    escapeField: escapeField,
    unescapeField: unescapeField,
    parseU32: parseU32,
    parseColumns: parseColumns,
    parseFlag: parseFlag,
    flag: flag,
    canonicalErrorLiteral: canonicalErrorLiteral,
    fromUntypedText: fromUntypedText,
    fromCell: fromCell,
    valueFromCell: valueFromCell,
    normalizeValue: normalizeValue,
    resolveValue: resolveValue,
    cloneValue: cloneValue,
    encodeValueToken: encodeValueToken,
    decodeValueToken: decodeValueToken,
    itemKey: itemKey,
    refreshMetadata: refreshMetadata,
    emptyField: emptyField,
    detailWidth: detailWidth,
    detailFieldCount: detailFieldCount,
    detailRecordWidth: detailRecordWidth,
    detailUnresolved: detailUnresolved,
    detailTooMany: detailTooMany,
    detailBlankItem: detailBlankItem,
    detailNonFiniteItem: detailNonFiniteItem,
    detailNonFiniteInput: detailNonFiniteInput,
    detailDuplicate: detailDuplicate,
    throwFailure: throwFailure
  };
});
