"use strict";
/*
 * #4282 — formatting is part of the sheet's one-step undo history.
 * The text history in 04_undo.js owns the stacks; this module snapshots and
 * restores cell styles/number formats through /api/sheet/format. Sparse style
 * patches cannot delete a property, so reverting to an absent property sends
 * the neutral value for that CSS property.
 */
(function (window) {
  var DEFAULTS = {
    font_weight: "normal",
    font_style: "normal",
    text_decoration: "none",
    font_family: "",
    font_size: 11,
    color: "",
    background: "",
    text_align: "left",
    vertical_align: "middle",
    border: ""
  };
  var STYLE_PROPS = [
    "fontWeight", "fontStyle", "textDecoration", "fontFamily", "fontSize",
    "color", "backgroundColor", "textAlign", "verticalAlign", "border"
  ];

  function defaults() {
    return window.SheetDefaults || {};
  }

  function activeGrid() {
    var D = defaults();
    var inst = D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
    return (inst && inst.grid) || window.SheetVirtualGrid || null;
  }

  function snapshot(keys) {
    var g = activeGrid(), out = {};
    (keys || []).forEach(function (key) {
      var cell = g && g.cells ? g.cells.get(key) : null;
      out[key] = {
        style: cell && cell.style ? Object.assign({}, cell.style) : null,
        format: cell && cell.format != null ? String(cell.format) : ""
      };
    });
    return out;
  }

  function stylePatch(targetStyle, otherStyle) {
    var target = targetStyle || {}, other = otherStyle || {}, patch = {};
    var keys = {};
    Object.keys(target).forEach(function (key) { keys[key] = true; });
    Object.keys(other).forEach(function (key) { keys[key] = true; });
    Object.keys(keys).forEach(function (key) {
      var value = target[key];
      if (value !== undefined && value !== null && value !== "") patch[key] = value;
      else if (other[key] !== undefined && other[key] !== null && other[key] !== "")
        patch[key] = DEFAULTS[key] != null ? DEFAULTS[key] : "";
    });
    return patch;
  }

  function clearNodeStyle(node) {
    if (!node || !node.style) return;
    STYLE_PROPS.forEach(function (prop) {
      try { node.style[prop] = ""; } catch (e) {}
    });
  }

  function apply(target, other, owner) {
    var g = activeGrid();
    if (!g) return false;
    var D = defaults();
    var id = D.currentSheetId ? D.currentSheetId(g.instance || g) : "current";
    var ws = g.instance && typeof g.instance.worksheetIndex === "number"
      ? g.instance.worksheetIndex : (typeof D.WORKSHEET_INDEX === "number" ? D.WORKSHEET_INDEX : 0);
    var jobs = [];
    Object.keys(target || {}).forEach(function (key) {
      var cell = target[key] || {};
      var prev = other && other[key] ? other[key] : {};
      var existing = g.cells.get(key) || {};
      if (cell.style) existing.style = Object.assign({}, cell.style);
      else delete existing.style;
      if (cell.format) existing.format = cell.format;
      else delete existing.format;
      g.cells.set(key, existing);
      var parts = String(key).split(",");
      var row = parseInt(parts[0], 10), col = parseInt(parts[1], 10);
      if (isNaN(row) || isNaN(col)) return;
      var node = g.bodyInner ? g.bodyInner.querySelector('[data-row="' + row + '"][data-col="' + col + '"]') : null;
      if (node) {
        clearNodeStyle(node);
        if (existing.style && typeof g.applyCellStyle === "function") g.applyCellStyle(node, existing);
      }
      var body = {
        sheet_id: id,
        worksheet_index: ws,
        start_row: row,
        start_col: col,
        end_row: row,
        end_col: col
      };
      var patch = stylePatch(cell.style, prev.style);
      if (Object.keys(patch).length) body.style = patch;
      if ((cell.format || "") !== (prev.format || "")) body.format = cell.format || "";
      if (!body.style && body.format === undefined) return;
      if (D.SheetAPI && typeof D.SheetAPI.format === "function") {
        jobs.push(D.SheetAPI.format(body).catch(function (err) {
          if (window.sheetNotify) window.sheetNotify((err && err.message) || "Format undo failed", true);
        }));
      }
    });
    function repaint() {
      g.lastRenderedRange = null;
      if (typeof g.requestRange === "function") g.requestRange();
    }
    if (!jobs.length) { repaint(); return Promise.resolve([]); }
    return Promise.all(jobs).then(function (results) {
      if (D.notifyChartDataChanged) D.notifyChartDataChanged(id);
      repaint();
      return results;
    });
  }

  function toolbarRoot() {
    return (document.getElementById && document.getElementById("sheet-app")) ||
      (document.querySelector && document.querySelector('[data-gb-app="sheets"]')) || document;
  }

  function toolbarButton(id) {
    var root = toolbarRoot();
    return (root && typeof root.querySelector === "function" && root.querySelector("#" + id)) ||
      (document.getElementById ? document.getElementById(id) : null);
  }

  function activeStyle() {
    var g = activeGrid();
    if (!g || !g.cells || g.selectedRow == null || g.selectedCol == null) return {};
    var cell = g.cells.get(g.selectedRow + "," + g.selectedCol);
    return (cell && cell.style) || {};
  }

  function styleMatches(style, prop, pattern) {
    return pattern.test(String(style[prop] == null ? "" : style[prop]).toLowerCase());
  }

  function syncButtons() {
    var style = activeStyle();
    var align = String(style.text_align || "left").toLowerCase();
    var states = {
      boldBtn: styleMatches(style, "font_weight", /bold|[6-9]00/),
      italicBtn: styleMatches(style, "font_style", /italic|oblique/),
      underlineBtn: styleMatches(style, "text_decoration", /underline/),
      strikeBtn: styleMatches(style, "text_decoration", /line-through/),
      alignLeftBtn: align === "left" || align === "start",
      alignCenterBtn: align === "center",
      alignRightBtn: align === "right" || align === "end"
    };
    Object.keys(states).forEach(function (id) {
      var button = toolbarButton(id);
      if (button && button.setAttribute) button.setAttribute("aria-pressed", states[id] ? "true" : "false");
    });
    return states;
  }

  window.SheetFormatUndo = {
    snapshot: snapshot,
    stylePatch: stylePatch,
    apply: apply,
    activeStyle: activeStyle,
    syncButtons: syncButtons
  };
})(typeof window !== "undefined" ? window : globalThis);
