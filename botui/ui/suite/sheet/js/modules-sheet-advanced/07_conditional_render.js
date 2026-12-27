"use strict";

(function () {
  let wrapped = false;

  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  const wsIndex = window.SheetCore.wsIndex;

  function t(key, fallback) {
    if (window.SheetI18n && window.SheetI18n.t) return window.SheetI18n.t(key, fallback);
    return fallback || key;
  }

  function rulesFor() {
    const sheet = window.__LOADED_SHEET;
    if (!sheet || !sheet.worksheets || !sheet.worksheets[wsIndex()]) return [];
    const ws = sheet.worksheets[wsIndex()];
    return ws.conditional_formats || [];
  }

  function validationsFor() {
    const sheet = window.__LOADED_SHEET;
    if (!sheet || !sheet.worksheets || !sheet.worksheets[wsIndex()]) return {};
    const ws = sheet.worksheets[wsIndex()];
    return ws.validations || {};
  }

  function currentWorksheet() {
    const sheet = window.__LOADED_SHEET;
    return sheet && sheet.worksheets ? sheet.worksheets[wsIndex()] || null : null;
  }

  function ruleFormula() {
    return window.SheetRuleFormula || null;
  }

  function isNum(v) {
    if (v == null || v === "") return false;
    return !isNaN(Number(v));
  }

  function validationOutcome(value, rule, row, col) {
    const engine = window.GBSheetValidationRules;
    if (engine && typeof engine.evaluateRule === "function") {
      return engine.evaluateRule(rule, value);
    }
    return validateCellValue(value, rule, row, col)
      ? { status: "accepted", reason: null, message: null, advisory: false }
      : { status: "rejected", reason: "invalid_value",
        message: rule.error_message || t("sheet-invalid-value", "Invalid value"), advisory: false };
  }

  function validateCellValue(value, rule, row, col) {
    const v = value == null ? "" : String(value);
    if (v === "" && rule.allow_blank === true) return true;
    switch (rule.validation_type) {
      case "number":
        return isNum(v);
      case "integer":
        return /^-?\d+$/.test(v.trim());
      case "list": {
        let allowed = rule.allowed_values;
        const formula = ruleFormula();
        if (formula && row != null && col != null && rule.value1) {
          const resolved = formula.resolveValidationList(rule, row, col, currentWorksheet());
          if (resolved) allowed = resolved;
        }
        if (allowed) return allowed.indexOf(v) >= 0;
        return false;
      }
      case "date":
        return /^\d{4}-\d{2}-\d{2}$/.test(v);
      case "text_length": {
        const len = v.length;
        const min = rule.value1 != null && rule.value1 !== "" ? parseInt(rule.value1, 10) : 0;
        const max = rule.value2 != null && rule.value2 !== "" ? parseInt(rule.value2, 10) : Number.MAX_SAFE_INTEGER;
        return len >= min && len <= max;
      }
      default:
        return true;
    }
  }

  function validationForCell(row, col) {
    const vals = validationsFor();
    return vals[row + "," + col] || null;
  }

  function validateEdit(row, col, value) {
    const rule = validationForCell(row, col);
    if (!rule) return { valid: true, message: null, status: "accepted" };
    const outcome = validationOutcome(value, rule, row, col);
    return {
      valid: outcome.status === "accepted",
      message: outcome.status === "accepted" ? null :
        (outcome.message || rule.error_message || t("sheet-invalid-value", "Invalid value")),
      status: outcome.status,
      reason: outcome.reason || null,
      advisory: outcome.advisory === true
    };
  }

  function num(v) {
    if (v == null || v === "") return NaN;
    return Number(v);
  }

  function str(v) {
    return v == null ? "" : String(v);
  }

  function evalRule(rule, cellValue) {
    const cond = rule.condition || "";
    const cv = str(cellValue);
    const n = num(cellValue);
    if (rule.rule_type === "colorScale") return true;
    if (rule.rule_type === "duplicates") return true;
    if (cond.indexOf("text:contains:") === 0) return cv.toLowerCase().indexOf(cond.slice(14).toLowerCase()) >= 0;
    if (cond.indexOf("text:startswith:") === 0) return cv.toLowerCase().indexOf(cond.slice(16).toLowerCase()) === 0;
    if (cond.indexOf("text:endswith:") === 0) return cv.toLowerCase().endsWith(cond.slice(14).toLowerCase());
    if (cond.indexOf("between:") === 0) {
      const parts = cond.slice(8).split(":");
      const lo = num(parts[0]);
      const hi = num(parts[1]);
      return !isNaN(n) && n >= lo && n <= hi;
    }
    const m = cond.match(/^(>=|<=|<>|>|<|=)\s*(.+)$/);
    if (!m) return false;
    const op = m[1];
    const rhs = m[2].trim();
    const rhsNum = num(rhs);
    if (!isNaN(rhsNum) && !isNaN(n)) {
      switch (op) {
        case ">": return n > rhsNum;
        case "<": return n < rhsNum;
        case ">=": return n >= rhsNum;
        case "<=": return n <= rhsNum;
        case "=": return n === rhsNum;
        case "<>": return n !== rhsNum;
      }
    }
    switch (op) {
      case ">": return cv > rhs;
      case "<": return cv < rhs;
      case ">=": return cv >= rhs;
      case "<=": return cv <= rhs;
      case "=": return cv === rhs;
      case "<>": return cv !== rhs;
    }
    return false;
  }

  function countInRange(rule, value) {
    const g = grid();
    if (!g) return 0;
    let count = 0;
    for (let r = rule.start_row; r <= rule.end_row; r++) {
      for (let c = rule.start_col; c <= rule.end_col; c++) {
        const d = g.cells.get(r + "," + c);
        const v = d ? (d.value != null ? String(d.value) : "") : "";
        if (v === String(value)) count++;
      }
    }
    return count;
  }

  function orderedRules(rules) {
    return rules.map(function (rule, index) {
      const priority = Number(rule.priority);
      return { rule: rule, index: index, priority: isFinite(priority) && priority > 0 ? priority : 0 };
    }).sort(function (a, b) {
      if (a.priority && b.priority && a.priority !== b.priority) return a.priority - b.priority;
      return a.index - b.index;
    }).map(function (entry) { return entry.rule; });
  }

  function mergeStyle(target, style) {
    if (!style) return;
    const keys = ["background", "color", "font_weight", "font_style", "text_decoration",
      "font_family", "font_size", "text_align", "vertical_align", "border"];
    keys.forEach(function (key) {
      if (target[key] === undefined && style[key] !== undefined && style[key] !== null) {
        target[key] = style[key];
      }
    });
  }

  function matchesRule(rule, row, col, display) {
    if (rule.rule_type === "duplicates") return display !== "" && countInRange(rule, display) > 1;
    const formula = ruleFormula();
    if (formula && formula.isFormulaCondition(rule)) {
      return formula.evaluateCondition(rule, row, col, currentWorksheet()) === true;
    }
    return evalRule(rule, display);
  }

  function styleForCell(row, col, cellData) {
    const rules = rulesFor();
    if (!rules.length) return null;
    const g = grid();
    const cell = cellData || (g && g.cells ? g.cells.get(row + "," + col) : null);
    const display = cell && cell.value != null ? String(cell.value) : "";
    const merged = {};
    let matched = false;
    const ordered = orderedRules(rules);
    for (let i = 0; i < ordered.length; i++) {
      const rule = ordered[i];
      if (row < rule.start_row || row > rule.end_row || col < rule.start_col || col > rule.end_col) continue;
      if (!matchesRule(rule, row, col, display)) continue;
      matched = true;
      mergeStyle(merged, rule.style);
      if (rule.stop_if_true) break;
    }
    return matched ? merged : null;
  }

  function applyRules() {
    const g = grid();
    const rules = rulesFor();
    if (!g) return;
    const visible = g.visibleRowRange();
    const ordered = orderedRules(rules);
    const states = {};
    for (let i = 0; i < ordered.length; i++) {
      const rule = ordered[i];
      for (let r = Math.max(rule.start_row, visible.start); r <= Math.min(rule.end_row, visible.end - 1); r++) {
        for (let c = rule.start_col; c <= rule.end_col; c++) {
          const key = r + "," + c;
          let state = states[key];
          if (state && state.stopped) continue;
          const d = g.cells.get(key);
          const display = d && d.value != null ? String(d.value) : "";
          if (!matchesRule(rule, r, c, display)) continue;
          if (!state) state = states[key] = { style: {}, stopped: false };
          mergeStyle(state.style, rule.style);
          if (rule.stop_if_true) state.stopped = true;
        }
      }
    }
    Object.keys(states).forEach(function (key) {
      const parts = key.split(",");
      const node = g.bodyInner.querySelector('[data-row="' + parts[0] + '"][data-col="' + parts[1] + '"]');
      if (node) applyRuleStyle(node, states[key].style);
    });
    applyValidationMarkers(g, visible);
  }

  function applyValidationMarkers(g, visible) {
    const vals = validationsFor();
    const hasVals = Object.keys(vals).length > 0;
    const cols = g.visibleColRange ? g.visibleColRange() : { start: 0, end: g.totalCols };
    for (let r = visible.start; r < visible.end; r++) {
      for (let c = cols.start; c < cols.end; c++) {
        const key = r + "," + c;
        const d = g.cells.get(key);
        const hasVal = hasVals && !!vals[key];
        const hasComment = d && (d.has_comment || d.note);
        if (!hasVal && !hasComment) continue;
        const node = g.bodyInner.querySelector('[data-row="' + r + '"][data-col="' + c + '"]');
        if (!node) continue;
        if (hasVal && !node.querySelector(".ss-validation-dot")) {
          const dot = document.createElement("span");
          dot.className = "ss-validation-dot";
          dot.style.cssText = "position:absolute;right:2px;top:2px;width:6px;height:6px;border-radius:50%;background:var(--id-danger-icon);";
          node.appendChild(dot);
        }
        if (hasComment && !node.querySelector(".ss-comment-marker")) {
          const mark = document.createElement("span");
          mark.className = "ss-comment-marker";
          mark.style.cssText = "position:absolute;right:2px;bottom:2px;width:0;height:0;border-right:6px solid transparent;border-bottom:6px solid var(--id-warn);cursor:pointer;";
          mark.dataset.row = r;
          mark.dataset.col = c;
          node.appendChild(mark);
          if (d.note) {
            mark.title = String(d.note);
          }
        }
      }
    }
  }

  function applyRuleStyle(node, style) {
    if (!style) return;
    if (style.background) node.style.backgroundColor = style.background;
    if (style.color) node.style.color = style.color;
    if (style.font_weight) node.style.fontWeight = style.font_weight;
    if (style.font_style) node.style.fontStyle = style.font_style;
    if (style.text_decoration) node.style.textDecoration = style.text_decoration;
    if (style.font_family) node.style.fontFamily = style.font_family;
    if (style.font_size) node.style.fontSize = style.font_size + "px";
    if (style.text_align) node.style.textAlign = style.text_align;
    if (style.vertical_align) node.style.verticalAlign = style.vertical_align;
    if (style.border) node.style.border = style.border;
  }

  function wrapRender() {
    const g = grid();
    if (!g || wrapped) return;
    const orig = g.render.bind(g);
    g.render = function () {
      orig();
      applyRules();
    };
    wrapped = true;
  }

  function wire() {
    if (!grid() || !grid().render) {
      setTimeout(wire, 100);
      return;
    }
    wrapRender();
    applyRules();
  }

  window.SheetConditionalRender = {
    apply: applyRules,
    wire: wire,
    styleForCell: styleForCell,
  };

  if (window.SheetCore) {
    window.SheetCore.conditionalRender = applyRules;
    window.SheetCore.validateEdit = validateEdit;
    window.SheetCore.validationForCell = validationForCell;
  }

  setTimeout(wire, 0);
})();