"use strict";
(function () {
  var ERROR_RE = /^#(DIV\/0!|VALUE!|REF!|NAME\?|N\/A|NUM!|NULL!)/;
  var CELL_RE = /^\$?[A-Za-z]{1,3}\$?[1-9][0-9]*$/;
  var IDENT_RE = /^[A-Za-zÀ-ÿ\u4e00-\u9fff가-힣_$][A-Za-zÀ-ÿ0-9\u4e00-\u9fff가-힣_.$]*/;
  var FALLBACK = {
    en: { decimal: ".", group: "," }, "pt-BR": { decimal: ",", group: "." },
    es: { decimal: ",", group: "." }, fr: { decimal: ",", group: " " },
    de: { decimal: ",", group: "." }, it: { decimal: ",", group: "." },
    ru: { decimal: ",", group: " " }, ja: { decimal: ".", group: "," },
    ko: { decimal: ".", group: "," }, "zh-CN": { decimal: ".", group: "," },
  };

  function localeInfo(options) {
    var settings = options && options.settings;
    var locale = (options && options.locale) || (settings && settings.locale) || null;
    var separators = options && options.separators;
    var table = (window.SheetFunctionsSettings && window.SheetFunctionsSettings.SEPARATORS) || FALLBACK;
    if (!separators && options && options.locale && table[locale]) separators = table[locale];
    if (!separators && settings && settings.separators) separators = settings.separators;
    if (!separators && locale && table[locale]) separators = table[locale];
    if (!separators && window.SheetFunctionsSettings && window.SheetFunctionsSettings.state) {
      try {
        var current = window.SheetFunctionsSettings.state();
        locale = locale || current.locale;
        separators = current.separators;
      } catch (error) { separators = null; }
    }
    if (!separators) separators = FALLBACK[locale] || FALLBACK.en;
    var decimal = separators.decimal === "," ? "," : ".";
    var group = separators.group === undefined || separators.group === "" ? (decimal === "," ? "." : ",") : String(separators.group).slice(0, 1);
    if (!group || group === decimal) group = decimal === "," ? "." : ",";
    return { locale: locale || "en", decimal: decimal, group: group };
  }

  function tokenize(text) {
    var source = String(text || "").trim();
    if (source.charAt(0) === "=") source = source.slice(1);
    var tokens = [];
    var i = 0;
    while (i < source.length) {
      var rest = source.slice(i);
      var ch = source.charAt(i);
      if (/\s/.test(ch)) { i += 1; continue; }
      var error = rest.match(ERROR_RE);
      if (error) { tokens.push({ type: "err", value: "#" + error[1] }); i += error[0].length; continue; }
      if (/[0-9.]/.test(ch)) {
        var number = rest.match(/^(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?/);
        if (!number) return null;
        tokens.push({ type: "num", value: Number(number[0]) }); i += number[0].length; continue;
      }
      if (ch === "\"") {
        var end = i + 1, raw = "";
        while (end < source.length) {
          if (source.charAt(end) === "\"" && source.charAt(end + 1) === "\"") { raw += "\""; end += 2; continue; }
          if (source.charAt(end) === "\"") break;
          raw += source.charAt(end); end += 1;
        }
        if (end >= source.length) return null;
        tokens.push({ type: "str", value: raw }); i = end + 1; continue;
      }
      var ident = rest.match(IDENT_RE);
      if (ident) { tokens.push({ type: "ident", value: ident[0] }); i += ident[0].length; continue; }
      var pair = rest.slice(0, 2);
      if (pair === "<=" || pair === ">=" || pair === "<>") { tokens.push({ type: "op", value: pair }); i += 2; continue; }
      if ("+-*/^&=%:,;()[]<>".indexOf(ch) >= 0) {
        tokens.push({ type: ch === "(" || ch === ")" || ch === "," || ch === ";" || ch === "[" || ch === "]" ? ch : "op", value: ch });
        i += 1; continue;
      }
      return null;
    }
    return tokens;
  }

  function node(type, value, extra) {
    var result = { t: type, v: value };
    if (extra) Object.keys(extra).forEach(function (key) { result[key] = extra[key]; });
    return result;
  }

  function Parser(tokens) { this.tokens = tokens; this.index = 0; }
  Parser.prototype.peek = function (value) {
    var token = this.tokens[this.index];
    if (!token) return false;
    return value === undefined ? true : token.value === value;
  };
  Parser.prototype.peekOp = function (value) {
    var token = this.tokens[this.index];
    if (!token || token.type !== "op") return false;
    return value === undefined ? true : token.value === value;
  };
  Parser.prototype.peekAnyOp = function (values) {
    var token = this.tokens[this.index];
    return Boolean(token && token.type === "op" && values.indexOf(token.value) >= 0);
  };
  Parser.prototype.take = function () { return this.tokens[this.index++]; };
  Parser.prototype.expect = function (value) {
    if (!this.peek(value)) return false;
    this.take(); return true;
  };
  Parser.prototype.parse = function () {
    var result = this.comparison();
    return this.index === this.tokens.length ? result : null;
  };
  Parser.prototype.comparison = function () {
    var left = this.concat();
    while (this.peekAnyOp(["=", "<>", "<", ">", "<=", ">="])) {
      left = node("bin", this.take().value, { l: left, r: this.concat() });
    }
    return left;
  };
  Parser.prototype.concat = function () {
    var left = this.additive();
    while (this.peekOp("&")) { this.take(); left = node("bin", "&", { l: left, r: this.additive() }); }
    return left;
  };
  Parser.prototype.additive = function () {
    var left = this.multiplicative();
    while (this.peekAnyOp(["+", "-"])) { left = node("bin", this.take().value, { l: left, r: this.multiplicative() }); }
    return left;
  };
  Parser.prototype.multiplicative = function () {
    var left = this.power();
    while (this.peekAnyOp(["*", "/"])) { left = node("bin", this.take().value, { l: left, r: this.power() }); }
    return left;
  };
  Parser.prototype.power = function () {
    var left = this.signed();
    while (this.peekOp("^")) { this.take(); left = node("bin", "^", { l: left, r: this.signed() }); }
    return left;
  };
  Parser.prototype.signed = function () {
    if (this.peekOp("-") || this.peekOp("+")) return node("un", this.take().value, { operand: this.signed() });
    return this.postfix();
  };
  Parser.prototype.postfix = function () {
    var result = this.primary();
    while (this.peekOp("%")) { this.take(); result = node("post", "%", { operand: result }); }
    return result;
  };
  Parser.prototype.primary = function () {
    var token = this.take();
    if (!token) return null;
    if (token.type === "num" || token.type === "str" || token.type === "err") return node(token.type, token.value);
    if (token.value === "(") {
      var inner = this.comparison();
      return this.expect(")") ? inner : null;
    }
    if (token.value === "[") {
      var items = [];
      if (!this.peek("]")) { do { items.push(this.comparison()); } while (this.expect(",") || this.expect(";")); }
      return this.expect("]") ? node("array", null, { items: items }) : null;
    }
    if (token.type !== "ident") return null;
    if (this.peek("(")) {
      this.take();
      var args = [];
      if (!this.peek(")")) { do { args.push(this.comparison()); } while (this.expect(",") || this.expect(";")); }
      return this.expect(")") ? node("call", token.value.toUpperCase(), { args: args }) : null;
    }
    var upper = token.value.toUpperCase();
    if (upper === "TRUE") return node("bool", true);
    if (upper === "FALSE") return node("bool", false);
    var ref = token.value.replace(/\$/g, "");
    if (CELL_RE.test(ref)) {
      var normal = ref.toUpperCase();
      if (this.peek(":") && this.tokens[this.index + 1] && CELL_RE.test(String(this.tokens[this.index + 1].value).replace(/\$/g, ""))) {
        this.take();
        return node("range", null, { from: normal, to: this.take().value.toUpperCase().replace(/\$/g, "") });
      }
      return node("cell", normal);
    }
    return node("ident", upper);
  };

  function scanNumber(source, start, info, allowGroup) {
    var i = start, raw = "", seenDigit = false, seenDecimal = false;
    while (i < source.length) {
      var ch = source.charAt(i);
      if (/[0-9]/.test(ch)) { raw += ch; seenDigit = true; i += 1; continue; }
      if (ch === info.decimal) {
        if (seenDecimal) return { error: "multiple-decimal", index: i, raw: raw };
        if (!seenDigit && !/[0-9]/.test(source.charAt(i + 1))) break;
        seenDecimal = true; raw += ch; i += 1; continue;
      }
      if (allowGroup && info.group !== info.decimal && ch === info.group) {
        if (!seenDigit || !/[0-9]/.test(source.charAt(i + 1))) break;
        raw += ch; i += 1; continue;
      }
      break;
    }
    if (!seenDigit) return null;
    var exponent = source.slice(i).match(/^[eE][+-]?\d+/);
    if (exponent) { raw += exponent[0]; i += exponent[0].length; }
    return { raw: raw, end: i };
  }

  function groupDigits(digits, group) { return digits.replace(/\B(?=(\d{3})+(?!\d))/g, group); }

  function canonicalNumber(raw, info, allowGroup) {
    var exponent = "", exp = raw.match(/([eE][+-]?\d+)$/);
    if (exp) { exponent = exp[1]; raw = raw.slice(0, exp.index); }
    var index = raw.indexOf(info.decimal);
    var integer = index >= 0 ? raw.slice(0, index) : raw;
    var fraction = index >= 0 ? raw.slice(index + 1) : null;
    if (fraction !== null && fraction.indexOf(info.decimal) >= 0) return { error: "A number can only have one decimal mark." };
    if (fraction !== null && info.group !== info.decimal && fraction.indexOf(info.group) >= 0) return { error: "A group mark cannot appear after the decimal mark." };
    var groups = info.group === info.decimal ? [integer] : integer.split(info.group);
    if (groups.length > 1) {
      if (!allowGroup) return { error: "Grouping is not valid in invariant formula values." };
      var invalid = !groups[0].length || groups[0].length > 3 || groups[0].replace(/[0-9]/g, "").length;
      for (var i = 1; !invalid && i < groups.length; i += 1) invalid = groups[i].length !== 3 || groups[i].replace(/[0-9]/g, "").length;
      if (invalid) return { error: "Grouped values need groups of three digits, for example 1,234.5.", grouping: true, integer: integer };
    }
    var digits = groups.join("") || "0";
    if (!/^\d+$/.test(digits)) return { error: "Invalid digit sequence." };
    if (fraction !== null && !/^\d*$/.test(fraction)) return { error: "Invalid decimal fraction." };
    var canonical = digits + (fraction !== null ? "." + fraction : "") + exponent;
    var value = Number(canonical);
    if (!Number.isFinite(value)) return { error: "Number is outside the supported range." };
    return { canonical: canonical, value: value };
  }

  function formatLocal(value, info) {
    var text = String(value), exponent = "", exp = text.match(/([eE][+-]?\d+)$/);
    if (exp) { exponent = exp[1]; text = text.slice(0, exp.index); }
    var parts = text.split(".");
    parts[0] = groupDigits(parts[0], info.group);
    return parts.join(info.decimal) + exponent;
  }

  function groupingCorrection(raw, error, info, sign) {
    if (!error.grouping) return null;
    var digits = error.integer.split(info.group).join("");
    if (!/^\d+$/.test(digits)) return null;
    var index = raw.indexOf(info.decimal);
    var fraction = index >= 0 ? raw.slice(index + 1) : null;
    return sign + formatLocal(Number(digits + (fraction !== null ? "." + fraction : "")), info);
  }

  function wholeNumber(text, info) {
    var source = String(text || "").trim(), sign = "";
    if (source.charAt(0) === "+" || source.charAt(0) === "-") { sign = source.charAt(0) === "-" ? "-" : ""; source = source.slice(1); }
    var scanned = scanNumber(source, 0, info, true);
    if (!scanned || scanned.end !== source.length) return { error: "Enter a single number, using the selected locale's decimal and group marks." };
    var canonical = canonicalNumber(scanned.raw, info, true);
    if (canonical.error) {
      var correction = groupingCorrection(scanned.raw, canonical, info, sign);
      if (!correction) {
        var alternate = info.decimal === "," ? { decimal: ".", group: "," } : { decimal: ",", group: "." };
        var other = scanNumber(source, 0, alternate, true);
        if (other && other.end === source.length) {
          var parsed = canonicalNumber(other.raw, alternate, true);
          if (!parsed.error) correction = sign + formatLocal(parsed.value, info);
        }
      }
      return { error: canonical.error, correction: correction };
    }
    return { canonical: sign + canonical.canonical, value: Number(sign + canonical.canonical) };
  }

  function maskLiterals(body) {
    var out = "", inString = false, bracket = 0;
    for (var i = 0; i < body.length; i += 1) {
      var ch = body.charAt(i);
      if (inString) {
        out += " ";
        if (ch === "\"") {
          if (body.charAt(i + 1) === "\"") { out += " "; i += 1; continue; }
          inString = false;
        }
        continue;
      }
      if (ch === "\"") { inString = true; out += " "; continue; }
      if (ch === "[") { bracket += 1; out += " "; continue; }
      if (ch === "]") { bracket = Math.max(0, bracket - 1); out += " "; continue; }
      out += bracket > 0 ? " " : ch;
    }
    return out;
  }

  function hasUnquotedSemicolon(body) { return maskLiterals(body).indexOf(";") >= 0; }
  function hasAmbiguousComma(body) { return /(?:^|[(\-+*/^&=<>;,{])\s*\d[\d.,]*,\d/.test(maskLiterals(body)); }

  function normalizeFormula(source, info, options) {
    var text = String(source || "").trim(), leading = text.charAt(0) === "=";
    var body = leading ? text.slice(1) : text;
    var out = "", i = 0, inString = false, bracket = 0;
    while (i < body.length) {
      var ch = body.charAt(i);
      if (inString) {
        out += ch;
        if (ch === "\"") {
          if (body.charAt(i + 1) === "\"") { out += "\""; i += 2; continue; }
          inString = false;
        }
        i += 1; continue;
      }
      if (ch === "\"") { inString = true; out += ch; i += 1; continue; }
      var numberInfo = bracket > 0 ? { decimal: ".", group: "," } : info;
      var allowGroup = bracket === 0 && numberInfo.decimal === ",";
      if (/[0-9]/.test(ch) || ch === numberInfo.decimal) {
        var scanned = scanNumber(body, i, numberInfo, allowGroup);
        if (!scanned) return { status: "invalid", detail: "Invalid number.", correction: null };
        if (scanned.error) {
          if (options && options.repair && numberInfo.decimal === ",") {
            out += body.slice(i, scanned.index) + ";";
            i = scanned.index + 1; continue;
          }
          return { status: "invalid", detail: "A number can only have one decimal mark.", correction: null };
        }
        var canonical = canonicalNumber(scanned.raw, numberInfo, allowGroup);
        if (canonical.error) return {
          status: "invalid", detail: canonical.error,
          correction: groupingCorrection(scanned.raw, canonical, numberInfo, ""),
        };
        out += canonical.canonical; i = scanned.end; continue;
      }
      if (ch === ";") { out += ","; i += 1; continue; }
      if (ch === "[") { bracket += 1; out += ch; i += 1; continue; }
      if (ch === "]") { bracket = Math.max(0, bracket - 1); out += ch; i += 1; continue; }
      out += ch; i += 1;
    }
    return { status: "ok", formula: (leading ? "=" : "") + out };
  }

  function normalizeInput(text, options) {
    var info = localeInfo(options);
    var source = String(text === undefined || text === null ? "" : text).trim();
    if (!source) return { status: "invalid", detail: "Enter a number or formula.", correction: null, locale: info.locale };
    if (source.charAt(0) !== "=") {
      var number = wholeNumber(source, info);
      if (!number.error) return { status: "ok", formula: number.canonical, value: number.value, literal: source, locale: info.locale };
      return { status: "invalid", detail: number.error, correction: number.correction || null, literal: source, locale: info.locale };
    }
    var body = source.slice(1), semicolon = hasUnquotedSemicolon(body);
    if (info.decimal === "," && !semicolon && hasAmbiguousComma(body)) {
      var repaired = normalizeFormula(source, info, { repair: true });
      return {
        status: "ambiguous", formula: null, correction: repaired.status === "ok" ? repaired.formula : null,
        detail: "Comma is ambiguous: the selected locale uses ',' as the decimal mark and ';' between arguments.",
        literal: source, locale: info.locale,
      };
    }
    if (info.decimal === "." && !semicolon) {
      var whole = wholeNumber(body, info);
      if (whole.canonical && /^[+\-\d.,\s]+$/.test(body)) return {
        status: "ok", formula: "=" + whole.canonical, value: whole.value, literal: source, locale: info.locale,
      };
    }
    if (!semicolon && info.decimal === ",") return { status: "ok", formula: source, literal: source, locale: info.locale };
    var normalized = normalizeFormula(source, info, {});
    normalized.literal = source; normalized.locale = info.locale;
    return normalized;
  }

  function parseInput(text, options) {
    var normalized = normalizeInput(text, options);
    return normalized.status === "ok" ? parse(normalized.formula) : null;
  }

  function prepareForEvaluation(text, options) {
    var info = localeInfo(options);
    var source = String(text === undefined || text === null ? "" : text);
    if (info.decimal !== ",") return { formula: source };
    var body = source.charAt(0) === "=" ? source.slice(1) : source;
    if (!hasUnquotedSemicolon(body)) return { formula: source };
    var normalized = normalizeFormula(source, info, {});
    if (normalized.status !== "ok") return { formula: source, detail: normalized.detail, correction: normalized.correction || null };
    return { formula: normalized.formula };
  }

  function parse(text, options) {
    var prepared = options ? prepareForEvaluation(text, options) : { formula: text };
    if (prepared.detail) return null;
    var tokens = tokenize(prepared.formula);
    if (!tokens || !tokens.length) return null;
    return new Parser(tokens).parse();
  }

  window.SheetFunctionsParser = {
    tokenize: tokenize, parse: parse, parseInput: parseInput,
    normalizeInput: normalizeInput, prepareForEvaluation: prepareForEvaluation,
    normalizeFormula: normalizeFormula,
  };
})();
