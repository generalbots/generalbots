"use strict";
/*
 * #4834 — browser-side mirror of the shared Rust cell-validation evaluator.
 *
 * The Rust `evaluate_cell_rule` function is the authority and compiles to WASM
 * (botsheet-core/validation-wasm). This dependency-free script is the fallback
 * used when the worker/WASM is unavailable and the worker's own fallback; it
 * implements the same deterministic rules and `gb-sheet-validation-v1` text
 * protocol. A local result is feedback only and never reports a saved write.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSheetValidationRules = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var HEADER = "gb-sheet-validation-v1";
  var MAX_BATCH = 10000;
  var FIELD = "\t";
  var VALUE_SEP = "\u001e";
  // The browser cannot evaluate arbitrary spreadsheet formulas. Encode them
  // as an address-marked "any" request so any WASM build echoes the row and
  // decodeBatch restores the canonical unresolved/formula_requires_native
  // outcome; rebuilt WASM modules implement the same rule natively.
  var FORMULA_MARKER = "\u001f";
  var FORMULA_DETAIL = "formula values are evaluated by the native server";

  function escapeField(value) {
    return String(value == null ? "" : value).replace(/%/g, "%25").replace(/\t/g, "%09")
      .replace(/\n/g, "%0A").replace(/\r/g, "%0D").replace(/\u001e/g, "%1E");
  }
  function unescapeField(value) {
    return String(value == null ? "" : value).replace(/%([0-9A-Fa-f]{2})/g, function (m, hex) {
      return String.fromCharCode(parseInt(hex, 16));
    });
  }
  function lower(value) { return String(value == null ? "" : value).trim().toLowerCase(); }

  function normalizeOperator(raw) {
    var text = String(raw == null ? "" : raw).trim();
    if (!text) return "any";
    switch (text.toLowerCase()) {
      case "any": case "none": return "any";
      case "between": case "betweeninclusive": return "between";
      case "notbetween": return "not_between";
      case ">": case "greaterthan": return "greater_than";
      case ">=": case "greaterthanorequal": case "greaterequal": case "greaterthanorequalto":
        return "greater_than_or_equal";
      case "<": case "lessthan": return "less_than";
      case "<=": case "lessthanorequal": case "lessequal": case "lessthanorequalto":
        return "less_than_or_equal";
      case "=": case "==": case "equal": case "equalto": return "equal";
      case "<>": case "!=": case "notequal": case "notequalto": return "not_equal";
      default: return "unsupported";
    }
  }
  function encodeOperator(operator) {
    switch (operator) {
      case "any": return "any";
      case "between": return "between";
      case "not_between": return "not_between";
      case "greater_than": return ">";
      case "greater_than_or_equal": return ">=";
      case "less_than": return "<";
      case "less_than_or_equal": return "<=";
      case "equal": return "=";
      case "not_equal": return "<>";
      default: return "unsupported";
    }
  }
  function decodeOperator(token) {
    switch (token) {
      case "any": return "any";
      case "between": return "between";
      case "not_between": return "not_between";
      case ">": return "greater_than";
      case ">=": return "greater_than_or_equal";
      case "<": return "less_than";
      case "<=": return "less_than_or_equal";
      case "=": return "equal";
      case "<>": return "not_equal";
      default: return "unsupported";
    }
  }

  function normalizeKind(rule) {
    var kind = lower(rule && rule.validation_type);
    switch (kind) {
      case "": case "any": case "none": return { kind: "any" };
      case "number": case "decimal": return { kind: "number" };
      case "integer": case "whole": return { kind: "integer" };
      case "date": return { kind: "date" };
      case "text_length": case "textlength": return { kind: "text_length" };
      case "list": {
        var source = lower(rule && rule.list_source);
        if (source && source !== "literal" && source !== "none") {
          return { kind: "unresolved", code: "list_unresolved",
            detail: "dynamic list source requires native evaluation" };
        }
        if (!rule || !Array.isArray(rule.allowed_values)) {
          return { kind: "unresolved", code: "list_unresolved",
            detail: "list rule has no literal values" };
        }
        return { kind: "list", allowed: rule.allowed_values.map(function (v) { return String(v); }) };
      }
      default:
        return { kind: "unresolved", code: "unsupported_rule_kind",
          detail: "unsupported validation rule type" };
    }
  }

  function normalizeRule(rule) {
    var r = rule || {};
    var kind = normalizeKind(r);
    return {
      kind: kind,
      operator: normalizeOperator(r.operator),
      value1: r.value1 == null ? null : String(r.value1),
      value2: r.value2 == null ? null : String(r.value2),
      advisory: r.advisory === true,
      error_message: r.error_message == null ? null : String(r.error_message),
      allow_blank: r.allow_blank === true
    };
  }

  function formatNumber(number) {
    if (!isFinite(number)) return String(number);
    if (Math.floor(number) === number) return number.toFixed(0);
    var abs = Math.abs(number);
    if (abs > 0 && abs < 1e-9) return number.toExponential();
    return String(number).replace(/(\.\d*?)0+$/, "$1").replace(/\.$/, "");
  }
  function typedValue(raw) {
    var text = String(raw == null ? "" : raw).trim();
    if (!text) return { type: "empty", display: "", blank: true };
    if (/^(true|false)$/i.test(text)) {
      return { type: "bool", value: /^true$/i.test(text),
        display: /^true$/i.test(text) ? "TRUE" : "FALSE", blank: false };
    }
    if (/^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(text)) {
      return { type: "number", value: Number(text), display: formatNumber(Number(text)), blank: false };
    }
    return { type: "text", value: text, display: text, blank: text === "" };
  }
  function numericValue(typed) {
    if (typed.type === "number") return isFinite(typed.value) ? typed.value : null;
    if (typed.type === "text") {
      var text = String(typed.value).trim();
      if (!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(text)) return null;
      var number = Number(text);
      return isFinite(number) ? number : null;
    }
    return null;
  }
  function parseFinite(text) {
    var value = String(text == null ? "" : text).trim();
    if (!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(value)) return null;
    var number = Number(value);
    return isFinite(number) ? number : null;
  }
  function boundText(value) {
    var text = value == null ? "" : String(value).trim();
    return text ? text : null;
  }
  function compareNumber(op, value, left, right) {
    var other = right == null ? left : right;
    switch (op) {
      case "any": return value >= left && (right == null || value <= right);
      case "between": return value >= left && value <= other;
      case "not_between": return value < left || value > other;
      case "greater_than": return value > left;
      case "greater_than_or_equal": return value >= left;
      case "less_than": return value < left;
      case "less_than_or_equal": return value <= left;
      case "equal": return value === left;
      case "not_equal": return value !== left;
      default: return null;
    }
  }
  function checkNumber(rule, value) {
    if (rule.operator === "unsupported") return { error: "invalid_operator" };
    if (rule.operator === "any") {
      var min = boundText(rule.value1), max = boundText(rule.value2);
      var minN = min == null ? null : parseFinite(min);
      var maxN = max == null ? null : parseFinite(max);
      if ((min != null && minN == null) || (max != null && maxN == null)) return { error: "invalid_bound" };
      return { valid: (minN == null || value >= minN) && (maxN == null || value <= maxN) };
    }
    var firstText = boundText(rule.value1);
    if (firstText == null) return { error: "missing_bound" };
    var first = parseFinite(firstText);
    if (first == null) return { error: "invalid_bound" };
    if (rule.operator === "between" || rule.operator === "not_between") {
      var secondText = boundText(rule.value2);
      if (secondText == null) return { error: "missing_bound" };
      var second = parseFinite(secondText);
      if (second == null) return { error: "invalid_bound" };
      return { valid: compareNumber(rule.operator, value, first, second) };
    }
    var single = compareNumber(rule.operator, value, first, null);
    return single == null ? { error: "invalid_operator" } : { valid: single };
  }
  function parseIsoDate(text) {
    var m = /^(\d{1,5})-(\d{2})-(\d{2})$/.exec(String(text == null ? "" : text).trim());
    if (!m) return null;
    var year = parseInt(m[1], 10), month = parseInt(m[2], 10), day = parseInt(m[3], 10);
    if (year < 1 || month < 1 || month > 12 || day < 1) return null;
    var leap = (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
    var limit = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month - 1];
    if (day > limit) return null;
    return year + "-" + String(month).padStart(2, "0") + "-" + String(day).padStart(2, "0");
  }
  function compareDate(op, value, left, right) {
    var other = right == null ? left : right;
    var cmp = value < left ? -1 : value > left ? 1 : 0;
    var cmpRight = value < other ? -1 : value > other ? 1 : 0;
    switch (op) {
      case "any": return cmp >= 0 && (right == null || cmpRight <= 0);
      case "between": return cmp >= 0 && cmpRight <= 0;
      case "not_between": return cmp < 0 || cmpRight > 0;
      case "greater_than": return cmp > 0;
      case "greater_than_or_equal": return cmp >= 0;
      case "less_than": return cmp < 0;
      case "less_than_or_equal": return cmp <= 0;
      case "equal": return cmp === 0;
      case "not_equal": return cmp !== 0;
      default: return null;
    }
  }
  function checkDate(rule, typed) {
    var value = parseIsoDate(typed.display);
    if (value == null) return { rejected: "not_a_date" };
    if (rule.operator === "unsupported") return { error: "invalid_operator" };
    if (rule.operator === "any") {
      var minT = boundText(rule.value1), maxT = boundText(rule.value2);
      var min = minT == null ? null : parseIsoDate(minT);
      var max = maxT == null ? null : parseIsoDate(maxT);
      if ((minT != null && min == null) || (maxT != null && max == null)) return { error: "invalid_bound" };
      return { valid: (min == null || value >= min) && (max == null || value <= max) };
    }
    var firstT = boundText(rule.value1);
    if (firstT == null) return { error: "missing_bound" };
    var first = parseIsoDate(firstT);
    if (first == null) return { error: "invalid_bound" };
    if (rule.operator === "between" || rule.operator === "not_between") {
      var secondT = boundText(rule.value2);
      if (secondT == null) return { error: "missing_bound" };
      var second = parseIsoDate(secondT);
      if (second == null) return { error: "invalid_bound" };
      return { valid: compareDate(rule.operator, value, first, second) };
    }
    var single = compareDate(rule.operator, value, first, null);
    return single == null ? { error: "invalid_operator" } : { valid: single };
  }
  function parseLengthBound(text) {
    if (text == null) return null;
    if (!/^\d+$/.test(String(text).trim())) return NaN;
    return parseInt(String(text).trim(), 10);
  }
  function checkLength(rule, length) {
    if (rule.operator === "unsupported") return { error: "invalid_operator" };
    var first = parseLengthBound(boundText(rule.value1));
    if (typeof first === "number" && isNaN(first)) return { error: "invalid_bound" };
    if (rule.operator === "any") {
      var second = parseLengthBound(boundText(rule.value2));
      if (typeof second === "number" && isNaN(second)) return { error: "invalid_bound" };
      return { valid: (first == null || length >= first) && (second == null || length <= second) };
    }
    if (first == null) return { error: "missing_bound" };
    if (rule.operator === "between" || rule.operator === "not_between") {
      var upper = parseLengthBound(boundText(rule.value2));
      if (upper == null) return { error: "missing_bound" };
      if (isNaN(upper)) return { error: "invalid_bound" };
      return { valid: compareNumber(rule.operator, length, first, upper) };
    }
    var single = compareNumber(rule.operator, length, first, null);
    return single == null ? { error: "invalid_operator" } : { valid: single };
  }
  function rejected(rule, reason) {
    var message = rule.error_message != null && String(rule.error_message).trim()
      ? String(rule.error_message).trim() : "Invalid value";
    return { status: "rejected", reason: reason, message: message, advisory: rule.advisory === true };
  }
  function unresolved(reason, detail) {
    return { status: "unresolved", reason: reason,
      message: "Validation rule cannot be evaluated: " + detail, advisory: false };
  }

  function evaluateNormalized(normalized, typed, allowBlank) {
    if (normalized.kind.kind === "unresolved") {
      return unresolved(normalized.kind.code, normalized.kind.detail);
    }
    if (normalized.kind.kind === "any") {
      return { status: "accepted", reason: null, message: null, advisory: false };
    }
    if (typed.blank) {
      if (allowBlank) return { status: "accepted", reason: null, message: null, advisory: false };
      return rejected(normalized, "blank_not_allowed");
    }
    if (normalized.kind.kind === "list") {
      var text = typed.display;
      var allowed = normalized.kind.allowed || [];
      return allowed.indexOf(text) >= 0
        ? { status: "accepted", reason: null, message: null, advisory: false }
        : rejected(normalized, "not_in_list");
    }
    if (normalized.kind.kind === "number") {
      var number = numericValue(typed);
      if (number == null) return rejected(normalized, "not_a_number");
      var check = checkNumber(normalized, number);
      if (check.error) return unresolved(check.error, "numeric bound/operator");
      return check.valid ? { status: "accepted", reason: null, message: null, advisory: false }
        : rejected(normalized, "out_of_range");
    }
    if (normalized.kind.kind === "integer") {
      var intValue = numericValue(typed);
      if (intValue == null || Math.floor(intValue) !== intValue) {
        return rejected(normalized, "not_an_integer");
      }
      var intCheck = checkNumber(normalized, intValue);
      if (intCheck.error) return unresolved(intCheck.error, "numeric bound/operator");
      return intCheck.valid ? { status: "accepted", reason: null, message: null, advisory: false }
        : rejected(normalized, "out_of_range");
    }
    if (normalized.kind.kind === "date") {
      var dateCheck = checkDate(normalized, typed);
      if (dateCheck.rejected) return rejected(normalized, dateCheck.rejected);
      if (dateCheck.error) return unresolved(dateCheck.error, "date bound/operator");
      return dateCheck.valid ? { status: "accepted", reason: null, message: null, advisory: false }
        : rejected(normalized, "out_of_range");
    }
    if (normalized.kind.kind === "text_length") {
      var lenCheck = checkLength(normalized, Array.from(typed.display).length);
      if (lenCheck.error) return unresolved(lenCheck.error, "length bound/operator");
      return lenCheck.valid ? { status: "accepted", reason: null, message: null, advisory: false }
        : rejected(normalized, "out_of_range");
    }
    return { status: "accepted", reason: null, message: null, advisory: false };
  }

  function isFormulaText(rawValue) {
    return String(rawValue == null ? "" : rawValue).trim().charAt(0) === "=";
  }
  function evaluateRule(rule, rawValue, address, allowBlankOverride) {
    var normalized = normalizeRule(rule);
    var typed = typedValue(rawValue);
    var allowBlank = typeof allowBlankOverride === "boolean"
      ? allowBlankOverride : normalized.allow_blank;
    var outcome;
    if (normalized.kind.kind === "unresolved") {
      outcome = unresolved(normalized.kind.code, normalized.kind.detail);
    } else if (normalized.kind.kind !== "any" && isFormulaText(rawValue)) {
      outcome = unresolved("formula_requires_native", FORMULA_DETAIL);
    } else {
      outcome = evaluateNormalized(normalized, typed, allowBlank);
    }
    outcome.address = address || "";
    return outcome;
  }

  function evaluateBatch(batch) {
    var list = Array.isArray(batch) ? batch : [];
    if (list.length > MAX_BATCH) throw { code: "too-large" };
    return list.map(function (item) {
      var entry = item || {};
      var override = entry.allow_blank === true ? true : undefined;
      if (override === undefined && entry.rule && entry.rule.allow_blank === true) override = true;
      return evaluateRule(entry.rule, entry.value, entry.address, override);
    });
  }

  function encodeValue(raw) {
    var typed = typedValue(raw);
    if (typed.type === "empty") return ["empty", ""];
    if (typed.type === "number") {
      var buffer = new ArrayBuffer(8);
      new DataView(buffer).setFloat64(0, typed.value, false);
      var hex = "";
      new Uint8Array(buffer).forEach(function (byte) { hex += byte.toString(16).padStart(2, "0"); });
      return ["number", hex];
    }
    if (typed.type === "bool") return ["bool", typed.value ? "1" : "0"];
    return ["text", escapeField(typed.value == null ? "" : typed.value)];
  }
  function encodeRequest(item) {
    var entry = item || {};
    var normalized = normalizeRule(entry.rule || {});
    var kind = normalized.kind;
    var deferredFormula = kind.kind !== "unresolved" && kind.kind !== "any" &&
      isFormulaText(entry.value);
    var kindToken = deferredFormula ? "any" : kind.kind;
    var code = deferredFormula ? "" : (kind.code || "");
    var detail = deferredFormula ? "" : (kind.detail || "");
    var allowed = kind.kind === "list" && !deferredFormula
      ? (kind.allowed || []).map(escapeField).join(VALUE_SEP) : "";
    var value = encodeValue(entry.value);
    var address = escapeField(entry.address || "") + (deferredFormula ? FORMULA_MARKER : "");
    return ["E", address,
      entry.allow_blank === true || normalized.allow_blank ? "1" : "0",
      normalized.advisory ? "1" : "0", kindToken, escapeField(code), escapeField(detail),
      encodeOperator(normalized.operator), normalized.value1 == null ? "" : escapeField(normalized.value1),
      normalized.value2 == null ? "" : escapeField(normalized.value2),
      normalized.error_message == null ? "" : escapeField(normalized.error_message),
      allowed, value[0], value[1]].join(FIELD);
  }
  function encodeBatch(batch) {
    var list = Array.isArray(batch) ? batch : [];
    if (list.length > MAX_BATCH) throw { code: "too-large" };
    return [HEADER].concat(list.map(encodeRequest)).join("\n") + "\n";
  }
  function decodeResponse(line) {
    var fields = String(line == null ? "" : line).split(FIELD);
    if (fields.length !== 5) throw { code: "malformed-response" };
    var reasonMap = {
      "": "invalid_value", "not_in_list": "not_in_list", "not_a_number": "not_a_number",
      "not_an_integer": "not_an_integer", "not_a_date": "not_a_date", "out_of_range": "out_of_range",
      "blank_not_allowed": "blank_not_allowed", "list_unresolved": "list_unresolved",
      "unsupported_rule_kind": "unsupported_rule_kind", "invalid_operator": "invalid_operator",
      "invalid_bound": "invalid_bound", "missing_bound": "missing_bound",
      "formula_requires_native": "formula_requires_native"
    };
    var status = fields[1];
    if (status !== "accepted" && status !== "rejected" && status !== "unresolved") {
      throw { code: "malformed-response" };
    }
    var rawAddress = unescapeField(fields[0]);
    var deferredFormula = rawAddress.charAt(rawAddress.length - 1) === FORMULA_MARKER;
    var address = deferredFormula ? rawAddress.slice(0, -1) : rawAddress;
    if (deferredFormula) {
      return {
        address: address,
        status: "unresolved",
        reason: "formula_requires_native",
        message: "Validation rule cannot be evaluated: " + FORMULA_DETAIL,
        advisory: false
      };
    }
    var message = unescapeField(fields[4]);
    return {
      address: address,
      status: status,
      reason: status === "accepted" ? null : (reasonMap[fields[2]] || "invalid_value"),
      message: message || null,
      advisory: fields[3] === "1"
    };
  }
  function decodeBatch(text) {
    var lines = String(text == null ? "" : text).split("\n");
    if (lines[0] !== HEADER) throw { code: "malformed-response" };
    var out = [];
    for (var i = 1; i < lines.length; i += 1) {
      if (!lines[i]) continue;
      out.push(decodeResponse(lines[i]));
    }
    return out;
  }

  return {
    HEADER: HEADER,
    normalizeOperator: normalizeOperator,
    normalizeRule: normalizeRule,
    evaluateRule: evaluateRule,
    evaluateBatch: evaluateBatch,
    encodeBatch: encodeBatch,
    decodeBatch: decodeBatch,
    decodeOperator: decodeOperator
  };
});
