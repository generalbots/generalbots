"use strict";
/*
 * #4836 — Paste Special changes values, formulas, styles and number formats in
 * one step, so its undo history entry restores all of them together. The entry
 * stacks stay in 04_undo.js; this module snapshots and applies both text and
 * format fields through the existing cell/format write paths.
 */
(function (window) {
  "use strict";

  function defaults() { return window.SheetDefaults || {}; }

  function activeGrid() {
    var D = defaults();
    var inst = D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
    return (inst && inst.grid) || window.SheetVirtualGrid || null;
  }

  function colName(index) {
    if (window.SheetCore && typeof window.SheetCore.colName === "function") {
      return window.SheetCore.colName(index);
    }
    var n = Number(index) + 1, out = "";
    while (n > 0) {
      out = String.fromCharCode(65 + ((n - 1) % 26)) + out;
      n = Math.floor((n - 1) / 26);
    }
    return out || "A";
  }

  function textOf(cell) {
    if (!cell) return "";
    return cell.formula ? String(cell.formula) : (cell.value != null ? String(cell.value) : "");
  }

  function sameStyle(left, right) {
    return JSON.stringify(left || null) === JSON.stringify(right || null);
  }

  function sameFormat(left, right) {
    return String(left == null ? "" : left) === String(right == null ? "" : right);
  }

  function snapshot(keys) {
    var g = activeGrid();
    var out = {};
    (keys || []).forEach(function (key) {
      var cell = g && g.cells ? g.cells.get(key) : null;
      out[key] = cell ? {
        value: cell.value != null ? String(cell.value) : "",
        formula: cell.formula ? String(cell.formula) : "",
        style: cell.style ? Object.assign({}, cell.style) : null,
        format: cell.format != null ? String(cell.format) : ""
      } : null;
    });
    return out;
  }

  function equal(left, right) {
    var leftKeys = Object.keys(left || {});
    var rightKeys = Object.keys(right || {});
    if (leftKeys.length !== rightKeys.length) return false;
    for (var i = 0; i < leftKeys.length; i += 1) {
      var key = leftKeys[i];
      if (!Object.prototype.hasOwnProperty.call(right || {}, key)) return false;
      var a = left[key], b = right[key];
      if (!a || !b) {
        if (a !== b) return false;
        continue;
      }
      if (textOf(a) !== textOf(b) || !sameStyle(a.style, b.style) ||
          !sameFormat(a.format, b.format)) return false;
    }
    return true;
  }

  function formatView(cell) {
    return {
      style: cell && cell.style ? cell.style : null,
      format: cell && cell.format != null ? String(cell.format) : ""
    };
  }

  function apply(target, previous, owner) {
    var g = owner && owner.grid ? owner.grid : activeGrid();
    if (!g || !g.cells) return false;
    var D = defaults();
    var api = D.SheetAPI || window.SheetAPI || null;
    var updates = [];
    var formatTarget = {};
    var formatPrevious = {};
    var prevSuspend = window.__gbSuspendUndo;
    window.__gbSuspendUndo = true;
    try {
      Object.keys(target || {}).forEach(function (key) {
        var cell = target[key] || null;
        var prev = previous && previous[key] ? previous[key] : null;
        var existing = Object.assign({}, g.cells.get(key) || {});
        var textChanged = textOf(cell) !== textOf(prev) || !cell !== !prev;
        if (textChanged) {
          if (cell && cell.formula) {
            existing.value = cell.value != null ? String(cell.value) : "";
            existing.formula = cell.formula;
          } else {
            existing.value = cell && cell.value != null ? String(cell.value) : "";
            delete existing.formula;
          }
          var parts = String(key).split(",");
          var row = parseInt(parts[0], 10);
          var col = parseInt(parts[1], 10);
          if (api && typeof api.updateCell === "function" && !isNaN(row) && !isNaN(col)) {
            updates.push(api.updateCell(colName(col) + (row + 1), textOf(cell), owner && owner.ctx));
          }
        }
        if (cell && cell.style) existing.style = Object.assign({}, cell.style);
        else delete existing.style;
        if (cell && cell.format) existing.format = String(cell.format);
        else delete existing.format;
        g.cells.set(key, existing);
        var formatChanged = !cell !== !prev ||
          !sameStyle(cell && cell.style, prev && prev.style) ||
          !sameFormat(cell && cell.format, prev && prev.format);
        if (formatChanged) {
          formatTarget[key] = formatView(cell);
          formatPrevious[key] = formatView(prev);
        }
      });
    } finally {
      window.__gbSuspendUndo = prevSuspend;
    }
    var formatWork = null;
    var handler = window.SheetFormatUndo;
    if (handler && typeof handler.apply === "function" && Object.keys(formatTarget).length) {
      formatWork = handler.apply(formatTarget, formatPrevious, owner);
    }
    function repaint() {
      var current = owner && owner.grid ? owner.grid : activeGrid();
      if (!current) return;
      current.lastRenderedRange = null;
      if (typeof current.requestRange === "function") current.requestRange();
    }
    if (updates.length && typeof Promise !== "undefined") {
      Promise.all(updates).then(repaint, repaint);
    } else {
      repaint();
    }
    if (formatWork && typeof formatWork.then === "function") {
      formatWork.then(repaint, repaint);
    }
    return true;
  }

  window.SheetPasteUndo = {
    snapshot: snapshot,
    apply: apply,
    equal: equal
  };
})(typeof window !== "undefined" ? window : globalThis);
