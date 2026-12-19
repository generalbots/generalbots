"use strict";
// Formula evaluation for imported data-validation lists and conditional formats
// (#4262). Keeps dynamic sources live: structured table columns and IF-based
// lists are resolved against the current cells/table bounds, never flattened.
(function () {
  function sheetDoc() { return window.__LOADED_SHEET || null; }

  function wsIndex() {
    if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") {
      return window.SheetCore.wsIndex();
    }
    try {
      var saved = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
      return isNaN(saved) || saved < 0 ? 0 : saved;
    } catch (e) { return 0; }
  }

  function grid() {
    if (window.SheetCore && typeof window.SheetCore.getGrid === "function") {
      return window.SheetCore.getGrid();
    }
    return window.SheetVirtualGrid || null;
  }

  function worksheet() {
    var doc = sheetDoc();
    if (!doc || !Array.isArray(doc.worksheets)) return null;
    return doc.worksheets[wsIndex()] || null;
  }

  function cellDataAt(ws, row, col) {
    if (!ws || row < 0 || col < 0) return null;
    var key = row + "," + col;
    var g = grid();
    var data = g && g.cells && typeof g.cells.get === "function" ? g.cells.get(key) : null;
    if (!data && ws.data && typeof ws.data === "object") data = ws.data[key] || null;
    return data;
  }

  function cellValueAt(ws, row, col) {
    var data = cellDataAt(ws, row, col);
    if (!data) return null;
    if (data.value !== null && data.value !== undefined) return String(data.value);
    if (data.typed) {
      if (data.typed.v !== undefined && data.typed.v !== null) return String(data.typed.v);
      if (typeof data.typed.as_number === "function") return String(data.typed.as_number());
    }
    return "";
  }
  function toText(value) {
    if (value === null || value === undefined) return "";
    if (Array.isArray(value)) return value.map(toText).join(", ");
    if (typeof value === "number" && value % 1 === 0 && Math.abs(value) < 1e15) return String(value);
    if (typeof value === "boolean") return value ? "TRUE" : "FALSE";
    return String(value);
  }

  function toNumber(value) {
    if (value === null || value === undefined) return 0;
    if (typeof value === "number") return value;
    if (typeof value === "boolean") return value ? 1 : 0;
    var text = String(value).trim();
    if (!text) return 0;
    var number = Number(text);
    return isFinite(number) ? number : NaN;
  }

  function truthy(value) {
    if (Array.isArray(value)) return value.length > 0;
    return value === true || (typeof value === "number" && value !== 0) ||
      (typeof value === "string" && value.length > 0);
  }

  function resolveSheet(name) {
    if (!name) return worksheet();
    var doc = sheetDoc();
    var list = doc && Array.isArray(doc.worksheets) ? doc.worksheets : [];
    var wanted = String(name).toLowerCase();
    for (var i = 0; i < list.length; i++) {
      if (String(list[i].name || "").toLowerCase() === wanted) return list[i];
    }
    return null;
  }

  function adjustCoord(coord, ctx) {
    return {
      row: coord.rowAbs ? coord.row : coord.row + ctx.row - ctx.anchorRow,
      col: coord.colAbs ? coord.col : coord.col + ctx.col - ctx.anchorCol
    };
  }

  function readCell(node, ctx) {
    var ws = resolveSheet(node.sheet);
    var coord = adjustCoord(node.coord, ctx);
    if (!ws || coord.row < 0 || coord.col < 0) return null;
    return cellValueAt(ws, coord.row, coord.col);
  }

  function rangeValues(node, ctx) {
    var ws = resolveSheet(node.sheet);
    if (!ws) return null;
    var a = adjustCoord(node.from, ctx), b = adjustCoord(node.to, ctx);
    var r1 = Math.min(a.row, b.row), r2 = Math.max(a.row, b.row);
    var c1 = Math.min(a.col, b.col), c2 = Math.max(a.col, b.col);
    if (r1 < 0 || c1 < 0 || (r2 - r1 + 1) * (c2 - c1 + 1) > 1000000) return null;
    var values = [];
    for (var r = r1; r <= r2; r++) {
      for (var c = c1; c <= c2; c++) {
        var text = cellValueAt(ws, r, c);
        if (text !== null && String(text).trim() !== "") values.push(String(text).trim());
      }
    }
    return values;
  }

  function tableColumns(table, ws) {
    if (Array.isArray(table.columns) && table.columns.length) return table.columns.slice();
    if (table.has_header_row === false) return [];
    var columns = [];
    for (var col = table.start_col; col <= table.end_col; col++) {
      var header = cellValueAt(ws, table.start_row, col);
      columns.push(header === null ? "" : String(header).trim());
    }
    return columns;
  }

  function tableEntry(node) {
    var wantedTable = String(node.table || "").toLowerCase();
    var preferred = [];
    if (node.sheet) {
      var named = resolveSheet(node.sheet);
      if (named) preferred.push(named);
    } else {
      var current = worksheet();
      if (current) preferred.push(current);
    }
    var doc = sheetDoc();
    var list = doc && Array.isArray(doc.worksheets) ? doc.worksheets : [];
    for (var i = 0; i < list.length; i++) {
      if (preferred.indexOf(list[i]) < 0) preferred.push(list[i]);
    }
    for (var s = 0; s < preferred.length; s++) {
      var ws = preferred[s];
      if (!ws || !Array.isArray(ws.tables)) continue;
      for (var t = 0; t < ws.tables.length; t++) {
        if (String(ws.tables[t].name || "").toLowerCase() === wantedTable) {
          return { table: ws.tables[t], ws: ws };
        }
      }
    }
    return null;
  }

  function structuredValues(node, ctx) {
    var entry = tableEntry(node);
    if (!entry) return null;
    var table = entry.table;
    var ws = entry.ws;
    var columns = tableColumns(table, ws);
    var wantedColumn = String(node.column || "").toLowerCase();
    var colIndex = -1;
    for (var c = 0; c < columns.length; c++) {
      if (String(columns[c]).toLowerCase() === wantedColumn) { colIndex = c; break; }
    }
    if (colIndex < 0) return null;
    var startRow = table.start_row + (table.has_header_row === false ? 0 : 1);
    var values = [];
    for (var row = startRow; row <= table.end_row; row++) {
      var value = cellValueAt(ws, row, table.start_col + colIndex);
      if (value !== null && String(value).trim() !== "") values.push(String(value).trim());
    }
    return values;
  }

  function compareValues(op, left, right) {
    if (Array.isArray(left) || Array.isArray(right)) return null;
    var numericLike = function (value) {
      if (typeof value === "number") return true;
      if (typeof value === "string" && value.trim() !== "") return isFinite(Number(value));
      return false;
    };
    if (numericLike(left) && numericLike(right)) {
      var x = toNumber(left), y = toNumber(right);
      if (isFinite(x) && isFinite(y)) {
        if (op === "=") return x === y;
        if (op === "<>") return x !== y;
        if (op === "<") return x < y;
        if (op === ">") return x > y;
        if (op === "<=") return x <= y;
        if (op === ">=") return x >= y;
      }
    }
    var a = toText(left).toLowerCase(), b = toText(right).toLowerCase();
    if (op === "=") return a === b;
    if (op === "<>") return a !== b;
    if (op === "<") return a < b;
    if (op === ">") return a > b;
    if (op === "<=") return a <= b;
    if (op === ">=") return a >= b;
    return null;
  }

  function evaluateCall(name, argNodes, ctx) {
    var upper = String(name || "").toUpperCase();
    if (upper === "IF") {
      if (argNodes.length < 2) return null;
      var condition = evalNode(argNodes[0], ctx);
      if (condition === null && argNodes[0].t !== "cell") return null;
      if (truthy(condition)) return evalNode(argNodes[1], ctx);
      return argNodes.length > 2 ? evalNode(argNodes[2], ctx) : false;
    }
    var args = argNodes.map(function (node) { return evalNode(node, ctx); });
    if (upper === "AND" || upper === "OR") {
      var result = upper === "AND";
      for (var i = 0; i < args.length; i++) {
        result = upper === "AND" ? result && truthy(args[i]) : result || truthy(args[i]);
      }
      return result;
    }
    if (upper === "NOT") return !truthy(args[0]);
    if (upper === "ISBLANK") return args[0] === null || args[0] === "";
    if (upper === "ISNUMBER") return typeof args[0] === "number";
    if (upper === "ISTEXT") return typeof args[0] === "string";
    if (upper === "LEN") return toText(args[0]).length;
    if (upper === "TRIM") return toText(args[0]).trim();
    if (upper === "UPPER") return toText(args[0]).toUpperCase();
    if (upper === "LOWER") return toText(args[0]).toLowerCase();
    if (upper === "LEFT" || upper === "RIGHT") {
      var text = toText(args[0]);
      var count = args.length > 1 ? Math.max(0, Math.floor(toNumber(args[1]))) : 1;
      return upper === "LEFT" ? text.slice(0, count) : text.slice(Math.max(0, text.length - count));
    }
    if (upper === "CONCAT" || upper === "CONCATENATE") return args.map(toText).join("");
    if (upper === "ABS") return Math.abs(toNumber(args[0]));
    if (upper === "ROUND") {
      var factor = Math.pow(10, Math.max(-100, Math.min(100, Math.floor(toNumber(args[1]) || 0))));
      return Math.round(toNumber(args[0]) * factor) / factor;
    }
    if (upper === "SUM" || upper === "COUNT") {
      var flat = [];
      args.forEach(function (value) { flat = flat.concat(Array.isArray(value) ? value : [value]); });
      var numbers = flat.map(toNumber).filter(function (n) { return isFinite(n); });
      if (upper === "COUNT") return numbers.length;
      return numbers.reduce(function (a, b) { return a + b; }, 0);
    }
    if (upper === "COUNTIF") {
      var range = Array.isArray(args[0]) ? args[0] : [args[0]];
      var criterion = args[1];
      var match = /^(<=|>=|<>|<|>|=)?\s*(-?\d+(?:\.\d+)?)$/.exec(toText(criterion).trim());
      return range.filter(function (value) {
        if (match) {
          var left = toNumber(value), right = Number(match[2]), op = match[1] || "=";
          if (!isFinite(left)) return false;
          return compareValues(op, left, right) === true;
        }
        return toText(value).toLowerCase() === toText(criterion).toLowerCase();
      }).length;
    }
    return null;
  }

  function evalNode(node, ctx) {
    if (!node) return null;
    if (node.t === "num" || node.t === "str" || node.t === "bool") return node.v;
    if (node.t === "cell") return readCell(node, ctx);
    if (node.t === "range") return rangeValues(node, ctx);
    if (node.t === "struct") return structuredValues(node, ctx);
    if (node.t === "ident") return null;
    if (node.t === "un") {
      var operand = toNumber(evalNode(node.operand, ctx));
      return isFinite(operand) ? (node.v === "-" ? -operand : operand) : null;
    }
    if (node.t === "post") {
      var percent = toNumber(evalNode(node.operand, ctx));
      return isFinite(percent) ? percent / 100 : null;
    }
    if (node.t === "bin") {
      var left = evalNode(node.l, ctx), right = evalNode(node.r, ctx);
      if (["=", "<>", "<", ">", "<=", ">="].indexOf(node.v) >= 0) return compareValues(node.v, left, right);
      if (node.v === "&") return toText(left) + toText(right);
      var a = toNumber(left), b = toNumber(right);
      if (!isFinite(a) || !isFinite(b)) return null;
      if (node.v === "+") return a + b;
      if (node.v === "-") return a - b;
      if (node.v === "*") return a * b;
      if (node.v === "/") return b === 0 ? null : a / b;
      if (node.v === "^") return Math.pow(a, b);
      return null;
    }
    if (node.t === "call") return evaluateCall(node.v, node.args || [], ctx);
    return null;
  }

  function evaluateExpression(expression, ctx) {
    var parser = window.SheetRuleFormulaParser;
    var ast = parser ? parser.parse(expression) : null;
    return ast ? evalNode(ast, ctx) : null;
  }

  function literalValues(expression) {
    var text = String(expression || "").trim();
    if (text.charAt(0) === "=") text = text.slice(1).trim();
    if (text.length < 2 || text.charAt(0) !== '"' || text.charAt(text.length - 1) !== '"') return null;
    var inner = text.slice(1, -1), out = "";
    for (var i = 0; i < inner.length; i++) {
      if (inner.charAt(i) === '"') {
        if (inner.charAt(i + 1) === '"') { out += '"'; i += 1; }
        else return null;
      } else out += inner.charAt(i);
    }
    var values = out.split(",").map(function (v) { return v.trim(); }).filter(Boolean);
    return values.length ? values : null;
  }

  function normalizeList(value) {
    if (Array.isArray(value)) {
      return value.map(function (v) { return toText(v).trim(); }).filter(Boolean);
    }
    if (value === null || value === undefined) return null;
    var text = toText(value).trim();
    return text ? [text] : [];
  }

  function resolveValidationList(rule, row, col, wsOverride) {
    if (!rule || rule.validation_type !== "list") return null;
    var ws = wsOverride || worksheet();
    var raw = rule.value1;
    var source = rule.list_expression !== null && rule.list_expression !== undefined &&
      String(rule.list_expression).trim() !== "" ? rule.list_expression : raw;
    if (source === null || source === undefined || String(source).trim() === "") {
      return Array.isArray(rule.allowed_values) ? rule.allowed_values.slice() : null;
    }
    var expression = String(source).trim();
    var literal = literalValues(expression);
    if (literal) return literal;
    var trimmed = expression.charAt(0) === "=" ? expression.slice(1).trim() : expression;
    var ctx = { ws: ws, row: row, col: col, anchorRow: row, anchorCol: col };
    var values = normalizeList(evaluateExpression(trimmed, ctx));
    if (values !== null) return values;
    if (Array.isArray(rule.allowed_values)) return rule.allowed_values.slice();
    return null;
  }

  function isFormulaCondition(rule) {
    if (!rule) return false;
    var condition = String(rule.condition || "").trim();
    if (!condition) return false;
    if (rule.rule_type === "expression") return true;
    if (/^(?:>=|<=|<>|>|<|=)\s*-?\d/.test(condition)) return false;
    if (/^(?:text:|between:)/.test(condition) || condition === "countif" || condition === "min:max") return false;
    if (condition.indexOf("(") >= 0) return true;
    if (/\$?[A-Za-z]{1,3}\$?[1-9][0-9]*/.test(condition)) return true;
    if (/[A-Za-z_][\w.]*\[[^\]]+\]/.test(condition)) return true;
    return /=|<>|<|>/.test(condition);
  }

  function evaluateCondition(rule, row, col, wsOverride) {
    if (!isFormulaCondition(rule)) return null;
    var ws = wsOverride || worksheet();
    var ctx = {
      ws: ws, row: row, col: col,
      anchorRow: Number(rule.start_row) || 0,
      anchorCol: Number(rule.start_col) || 0
    };
    var value = evaluateExpression(String(rule.condition || ""), ctx);
    if (value === null || value === undefined) return false;
    if (Array.isArray(value)) return value.length > 0;
    return value === true || (typeof value === "number" && value !== 0);
  }

  window.SheetRuleFormula = {
    resolveValidationList: resolveValidationList,
    isFormulaCondition: isFormulaCondition,
    evaluateCondition: evaluateCondition,
    evaluateExpression: evaluateExpression
  };
})();
