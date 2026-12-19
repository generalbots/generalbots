"use strict";
// Formula tokenizer and parser for imported rule formulas (#4262).
(function () {
  var CELL_RE = /^(\$?)([A-Za-z]{1,3})(\$?)([1-9][0-9]*)$/;
  var WORD_RE = /^[A-Za-z0-9_.$\\?\u00C0-\uFFFF]/;
  function parseCoord(word) {
    var m = CELL_RE.exec(String(word || "").trim());
    if (!m) return null;
    var col = 0;
    var letters = m[2].toUpperCase();
    for (var i = 0; i < letters.length; i++) {
      col = col * 26 + letters.charCodeAt(i) - 64;
    }
    return {
      row: parseInt(m[4], 10) - 1,
      col: col - 1,
      rowAbs: m[3] === "$",
      colAbs: m[1] === "$"
    };
  }

  function structuredColumn(inner) {
    var groups = [];
    var start = 0, depth = 0;
    for (var i = 0; i < inner.length; i++) {
      var ch = inner.charAt(i);
      if (ch === "[") depth += 1;
      else if (ch === "]") depth = Math.max(0, depth - 1);
      else if (ch === "," && depth === 0) { groups.push(inner.slice(start, i)); start = i + 1; }
    }
    groups.push(inner.slice(start));
    for (var g = groups.length - 1; g >= 0; g--) {
      var text = groups[g].trim();
      while (text.length >= 2 && text.charAt(0) === "[" && text.charAt(text.length - 1) === "]") {
        text = text.slice(1, -1).trim();
      }
      if (!text || text.charAt(0) === "#") continue;
      return text;
    }
    return null;
  }

  function readQuoted(text, start, quote) {
    var out = "", i = start + 1;
    while (i < text.length) {
      var ch = text.charAt(i);
      if (ch === quote) {
        if (text.charAt(i + 1) === quote) { out += quote; i += 2; continue; }
        return { value: out, next: i + 1 };
      }
      out += ch;
      i += 1;
    }
    return null;
  }

  function readWord(text, start) {
    var i = start;
    while (i < text.length && WORD_RE.test(text.charAt(i))) i += 1;
    return { value: text.slice(start, i), next: i };
  }

  function readStructured(text, start, table) {
    if (text.charAt(start) !== "[") return null;
    var depth = 1, i = start + 1, inner = "";
    while (i < text.length) {
      var ch = text.charAt(i);
      if (ch === "'") {
        if (i + 1 < text.length) { inner += text.charAt(i + 1); i += 2; continue; }
      }
      if (ch === "[") { depth += 1; inner += ch; }
      else if (ch === "]") {
        depth -= 1;
        if (depth === 0) {
          var column = structuredColumn(inner);
          if (!column) return null;
          return { token: { t: "struct", table: table, column: column }, next: i + 1 };
        }
        inner += ch;
      } else {
        inner += ch;
      }
      i += 1;
    }
    return null;
  }

  function readReference(text, start, sheetName) {
    var word = readWord(text, start);
    if (!word.value) return null;
    if (text.charAt(word.next) === "[") {
      var structured = readStructured(text, word.next, word.value);
      if (!structured) return null;
      structured.token.sheet = sheetName;
      return structured;
    }
    var first = parseCoord(word.value);
    if (!first) return null;
    if (text.charAt(word.next) === ":") {
      var secondWord = readWord(text, word.next + 1);
      var second = parseCoord(secondWord.value);
      if (second) {
        return {
          token: { t: "range", sheet: sheetName, from: first, to: second },
          next: secondWord.next
        };
      }
    }
    return { token: { t: "cell", sheet: sheetName, coord: first }, next: word.next };
  }

  function tokenize(source) {
    var text = String(source || "").trim();
    if (text.charAt(0) === "=") text = text.slice(1);
    var tokens = [], i = 0;
    while (i < text.length) {
      var ch = text.charAt(i);
      if (/\s/.test(ch)) { i += 1; continue; }
      if (ch === '"') {
        var quoted = readQuoted(text, i, '"');
        if (!quoted) return null;
        tokens.push({ t: "str", v: quoted.value });
        i = quoted.next;
        continue;
      }
      if (ch === "'") {
        var sheet = readQuoted(text, i, "'");
        if (!sheet || text.charAt(sheet.next) !== "!") return null;
        var qualified = readReference(text, sheet.next + 1, sheet.value);
        if (!qualified) return null;
        tokens.push(qualified.token);
        i = qualified.next;
        continue;
      }
      if (/[0-9]/.test(ch) || (ch === "." && /[0-9]/.test(text.charAt(i + 1)))) {
        var number = /^(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?/.exec(text.slice(i));
        if (!number) return null;
        tokens.push({ t: "num", v: Number(number[0]) });
        i += number[0].length;
        continue;
      }
      if (WORD_RE.test(ch)) {
        var word = readWord(text, i);
        if (!word.value) return null;
        if (text.charAt(word.next) === "!") {
          var afterSheet = readReference(text, word.next + 1, word.value);
          if (!afterSheet) return null;
          tokens.push(afterSheet.token);
          i = afterSheet.next;
          continue;
        }
        if (text.charAt(word.next) === "[") {
          var struct = readStructured(text, word.next, word.value);
          if (!struct) return null;
          tokens.push(struct.token);
          i = struct.next;
          continue;
        }
        var coord = parseCoord(word.value);
        if (coord) {
          if (text.charAt(word.next) === ":") {
            var rangeEnd = readWord(text, word.next + 1);
            var endCoord = parseCoord(rangeEnd.value);
            if (endCoord) {
              tokens.push({ t: "range", sheet: null, from: coord, to: endCoord });
              i = rangeEnd.next;
              continue;
            }
          } else if (text.charAt(word.next) !== "(") {
            tokens.push({ t: "cell", sheet: null, coord: coord });
            i = word.next;
            continue;
          }
        }
        var upper = word.value.toUpperCase();
        if (upper === "TRUE") tokens.push({ t: "bool", v: true });
        else if (upper === "FALSE") tokens.push({ t: "bool", v: false });
        else tokens.push({ t: "ident", v: word.value });
        i = word.next;
        continue;
      }
      if (ch === "@") { i += 1; continue; }
      if (ch === "(") { tokens.push({ t: "lparen" }); i += 1; continue; }
      if (ch === ")") { tokens.push({ t: "rparen" }); i += 1; continue; }
      if (ch === "," || ch === ";") { tokens.push({ t: "comma" }); i += 1; continue; }
      if (ch === "<" || ch === ">") {
        var next = text.charAt(i + 1);
        var op = next === "=" || (ch === "<" && next === ">") ? ch + next : ch;
        tokens.push({ t: "op", v: op });
        i += op.length;
        continue;
      }
      if ("+-*/^&=%".indexOf(ch) >= 0) {
        tokens.push({ t: "op", v: ch });
        i += 1;
        continue;
      }
      return null;
    }
    return tokens;
  }

  function Parser(tokens) { this.tokens = tokens; this.pos = 0; }
  Parser.prototype.peek = function () { return this.tokens[this.pos] || null; };
  Parser.prototype.next = function () { return this.tokens[this.pos++] || null; };
  Parser.prototype.peekOp = function (values) {
    var token = this.peek();
    return Boolean(token && token.t === "op" && values.indexOf(token.v) >= 0);
  };
  Parser.prototype.parse = function () {
    var expr = this.comparison();
    return expr && this.pos === this.tokens.length ? expr : null;
  };
  Parser.prototype.comparison = function () {
    var left = this.concat();
    while (left && this.peekOp(["=", "<>", "<", ">", "<=", ">="])) {
      var op = this.next().v;
      var right = this.concat();
      left = right ? { t: "bin", v: op, l: left, r: right } : null;
    }
    return left;
  };
  Parser.prototype.concat = function () {
    var left = this.additive();
    while (left && this.peekOp(["&"])) {
      var op = this.next().v;
      var right = this.additive();
      left = right ? { t: "bin", v: op, l: left, r: right } : null;
    }
    return left;
  };
  Parser.prototype.additive = function () {
    var left = this.multiplicative();
    while (left && this.peekOp(["+", "-"])) {
      var op = this.next().v;
      var right = this.multiplicative();
      left = right ? { t: "bin", v: op, l: left, r: right } : null;
    }
    return left;
  };
  Parser.prototype.multiplicative = function () {
    var left = this.power();
    while (left && this.peekOp(["*", "/"])) {
      var op = this.next().v;
      var right = this.power();
      left = right ? { t: "bin", v: op, l: left, r: right } : null;
    }
    return left;
  };
  Parser.prototype.power = function () {
    var left = this.unary();
    while (left && this.peekOp(["^"])) {
      var op = this.next().v;
      var right = this.unary();
      left = right ? { t: "bin", v: op, l: left, r: right } : null;
    }
    return left;
  };
  Parser.prototype.unary = function () {
    if (this.peekOp(["-", "+"])) {
      var op = this.next().v;
      var operand = this.unary();
      return operand ? { t: "un", v: op, operand: operand } : null;
    }
    return this.postfix();
  };
  Parser.prototype.postfix = function () {
    var value = this.primary();
    while (value && this.peekOp(["%"])) {
      this.next();
      value = { t: "post", v: "%", operand: value };
    }
    return value;
  };
  Parser.prototype.primary = function () {
    var token = this.next();
    if (!token) return null;
    if (["num", "str", "bool"].indexOf(token.t) >= 0) return { t: token.t, v: token.v };
    if (token.t === "cell" || token.t === "range" || token.t === "struct") {
      return { t: token.t, sheet: token.sheet, coord: token.coord, from: token.from, to: token.to, table: token.table, column: token.column };
    }
    if (token.t === "ident") {
      if (this.peek() && this.peek().t === "lparen") {
        this.next();
        var args = [];
        if (!this.peek() || this.peek().t !== "rparen") {
          do {
            var arg = this.comparison();
            if (!arg) return null;
            args.push(arg);
            if (this.peek() && this.peek().t === "comma") this.next();
            else break;
          } while (true);
        }
        var close = this.next();
        if (!close || close.t !== "rparen") return null;
        return { t: "call", v: token.v.toUpperCase(), args: args };
      }
      return { t: "ident", v: token.v };
    }
    if (token.t === "lparen") {
      var inner = this.comparison();
      var end = this.next();
      return inner && end && end.t === "rparen" ? inner : null;
    }
    return null;
  };

  window.SheetRuleFormulaParser = {
    parse: function (source) {
      var tokens = tokenize(source);
      return tokens ? new Parser(tokens).parse() : null;
    }
  };
})();
