"use strict";
(function (window) {
  var NS = (window.DocsTables = window.DocsTables || {});
  var UI = (window.DocsTablesUI = window.DocsTablesUI || {});
  var SVG_NS = "http://www.w3.org/2000/svg";
  var toolbar = null;
  var statusNode = null;
  var lastRange = null;
  var statusTable = null;
  var recentStyles = [];
  var VALIGN = ["top", "middle", "bottom"];

  var GROUPS = [
    {
      id: "table", key: "docs-command-insert", fallback: "Insert", buttons: [
        ["insertRowAbove", "docs-tables-insert-row-above", "Insert row above", "M3 8h18M12 3v10"],
        ["insertRowBelow", "docs-tables-insert-row-below", "Insert row below", "M3 16h18M12 21V11", true],
        ["insertColLeft", "docs-tables-insert-col-left", "Insert column to the left", "M8 3v18M3 12h10"],
        ["insertColRight", "docs-tables-insert-col-right", "Insert column to the right", "M16 3v18M11 12h10", true],
      ],
    },
    {
      id: "cells", key: "docs-tables-merge", fallback: "Merge cells", buttons: [
        ["merge", "docs-tables-merge", "Merge cells", "M3 4h8v16H3zM13 4h8v16h-8zM11 12h2", true],
        ["split", "docs-tables-split", "Split cells", "M12 3v18M3 12h18"],
      ],
    },
    {
      id: "design", key: "docs-tables-styles", fallback: "Table styles", buttons: [
        ["header", "docs-tables-header-row", "Toggle header row", "M3 4h18v6H3zM3 12h18v8H3z", true],
        ["banded", "docs-tables-banded-rows", "Toggle banded rows", "M3 4h18v5H3zM3 10h18v5H3zM3 16h18v5H3z", true],
        ["borders", "docs-tables-borders", "Toggle borders", "M3 3h18v18H3zM3 12h18M12 3v18", true],
        ["shading", "docs-tables-shading", "Toggle cell shading", "M4 4h16v16H4zM4 12h16"],
        ["cellFill", "docs-tables-cell-fill", "Cell fill", "M4 4h16v16H4z"],
        ["bordersOptions", "docs-tables-border-options", "Borders and lines", "M3 3h18v18H3zM3 12h18"],
        ["regions", "docs-tables-regions", "Table regions", "M3 4h18v16H3zM9 4v16M15 4v16"],
        ["styles", "docs-tables-styles", "Table styles", "M12 3l3 5 6 1-4 4 1 6-6-3-6 3 1-6-4-4 6-1z", true],
      ],
    },
    {
      id: "layout", key: "docs-command-alignment", fallback: "Alignment", buttons: [
        ["padInc", "docs-tables-padding-inc", "Increase cell padding", "M4 4h16v16H4zM8 8h8v8H8z"],
        ["padDec", "docs-tables-padding-dec", "Decrease cell padding", "M4 4h16v16H4zM10 10h4v4h-4z"],
        ["valignTop", "docs-tables-valign-top", "Align cell content to top", "M4 4h16v16H4zM8 8h8"],
        ["valignMiddle", "docs-tables-valign-middle", "Align cell content to middle", "M4 4h16v16H4zM8 12h8"],
        ["valignBottom", "docs-tables-valign-bottom", "Align cell content to bottom", "M4 4h16v16H4zM8 16h8"],
        ["colWidth", "docs-tables-col-width", "Set column width", "M4 4h8v16H4zM14 9h6M14 15h6"],
        ["autofit", "docs-tables-autofit", "Autofit columns", "M3 6h18M3 12h12M3 18h16"],
        ["sortAsc", "docs-tables-sort-asc", "Sort column A to Z", "M7 4v16M4 7l3-3 3 3M14 6h6M14 12h4M14 18h2"],
        ["sortDesc", "docs-tables-sort-desc", "Sort column Z to A", "M7 4v16M4 17l3 3 3-3M14 6h2M14 12h4M14 18h6"],
      ],
    },
    {
      id: "danger", key: "docs-tables-delete-row", fallback: "Delete row", buttons: [
        ["deleteRow", "docs-tables-delete-row", "Delete row", "M3 12h18M8 6l8 12M16 6L8 18", false, true],
        ["deleteCol", "docs-tables-delete-col", "Delete column", "M12 3v18M6 8l12 8M18 8L6 16", false, true],
      ],
    },
    {
      id: "convert", key: "docs-tables-table-to-text", fallback: "Convert table to text", buttons: [
        ["textToTable", "docs-tables-text-to-table", "Convert text to table", "M3 5h8v14H3zM13 5h8v14h-8zM3 12h18"],
        ["tableToText", "docs-tables-table-to-text", "Convert table to text", "M3 5h18v14H3zM6 9h12M6 13h12M6 17h8"],
        ["a11y", "docs-tables-a11y-check", "Check table accessibility", "M12 3l9 16H3zM12 9v5M12 17h.01"],
      ],
    },
  ];

  function el(tag, className) {
    var node = document.createElement(tag);
    if (className) node.setAttribute("class", className);
    return node;
  }
  function svgNode(tag) {
    if (document.createElementNS) return document.createElementNS(SVG_NS, tag);
    var node = el(tag);
    node.setAttribute("xmlns", SVG_NS);
    return node;
  }
  function icon(path) {
    var svg = svgNode("svg");
    svg.setAttribute("width", "15");
    svg.setAttribute("height", "15");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("fill", "none");
    svg.setAttribute("stroke", "currentColor");
    svg.setAttribute("stroke-width", "1.8");
    svg.setAttribute("stroke-linecap", "round");
    svg.setAttribute("stroke-linejoin", "round");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("focusable", "false");
    var shape = svgNode("path");
    shape.setAttribute("d", path);
    svg.appendChild(shape);
    return svg;
  }
  function label(node, key, fallback) {
    var value = NS.tr(key, fallback);
    node.setAttribute("data-i18n-title", key);
    node.setAttribute("data-i18n-aria-label", key);
    node.setAttribute("title", value);
    node.setAttribute("aria-label", value);
    return node;
  }
  function button(action, key, fallback, path, primary, danger) {
    var classes = "gb-dtbl-btn" + (primary ? " gb-dtbl-has-label" : "") + (danger ? " gb-dtbl-danger" : "");
    var node = el("button", classes);
    node.setAttribute("type", "button");
    node.setAttribute("data-docs-table-action", action);
    node.setAttribute("tabindex", "-1");
    label(node, key, fallback);
    node.appendChild(icon(path));
    if (primary) {
      var text = el("span", "gb-dtbl-btn-label");
      text.setAttribute("data-i18n", key);
      text.textContent = NS.tr(key, fallback);
      node.appendChild(text);
    }
    return node;
  }

  function build() {
    if (toolbar) return toolbar;
    toolbar = el("div");
    toolbar.id = "gb-docs-tbl-toolbar";
    toolbar.setAttribute("role", "toolbar");
    toolbar.setAttribute("aria-orientation", "horizontal");
    label(toolbar, "docs-tables-toolbar", "Table tools");
    var first = null;
    GROUPS.forEach(function (groupSpec) {
      var group = el("div", "gb-dtbl-group");
      var groupLabel = NS.tr(groupSpec.key, groupSpec.fallback);
      group.setAttribute("role", "group");
      group.setAttribute("data-docs-table-group", groupSpec.id);
      group.setAttribute("data-i18n-aria-label", groupSpec.key);
      group.setAttribute("aria-label", groupLabel);
      groupSpec.buttons.forEach(function (spec) {
        var node = button(spec[0], spec[1], spec[2], spec[3], spec[4], spec[5]);
        group.appendChild(node);
        if (!first) first = node;
      });
      toolbar.appendChild(group);
    });
    if (first) first.setAttribute("tabindex", "0");
    statusNode = el("div", "gb-dtbl-status");
    statusNode.setAttribute("role", "status");
    statusNode.setAttribute("aria-live", "polite");
    toolbar.appendChild(statusNode);
    (document.body || document.documentElement).appendChild(toolbar);
    toolbar.addEventListener("click", onClick);
    toolbar.addEventListener("keydown", function (event) {
      if (UI.onToolbarKeyDown) UI.onToolbarKeyDown(event);
    });
    toolbar.addEventListener("focusin", function (event) {
      var node = closestFrom(event.target, "button", toolbar);
      if (!node || node.disabled) return;
      rovingTab(node);
    });
    toolbar.addEventListener("mousedown", function (event) {
      var node = closestFrom(event.target, "button", toolbar);
      if (!node || node.disabled) return;
      if (event.preventDefault) event.preventDefault();
    });
    return toolbar;
  }

  UI.setStatus = function (message) {
    if (!statusNode) return;
    var next = message || "";
    if (statusNode.textContent === next) return;
    statusNode.textContent = next;
  };
  UI.rememberStyle = function (name) {
    if (!NS.STYLE_PRESETS || !NS.STYLE_PRESETS[name]) return;
    recentStyles = [name].concat(recentStyles.filter(function (item) { return item !== name; })).slice(0, 4);
  };
  UI.recentStyles = function () { return recentStyles.slice(); };

  function relabel() {
    if (!toolbar) return;
    label(toolbar, "docs-tables-toolbar", "Table tools");
    GROUPS.forEach(function (groupSpec) {
      var group = toolbar.querySelector('[data-docs-table-group="' + groupSpec.id + '"]');
      if (group) {
        var groupLabel = NS.tr(groupSpec.key, groupSpec.fallback);
        group.setAttribute("data-i18n-aria-label", groupSpec.key);
        group.setAttribute("aria-label", groupLabel);
      }
      groupSpec.buttons.forEach(function (spec) {
        var node = toolbar.querySelector('[data-docs-table-action="' + spec[0] + '"]');
        if (!node) return;
        label(node, spec[1], spec[2]);
        var text = node.querySelector(".gb-dtbl-btn-label");
        if (text) {
          text.setAttribute("data-i18n", spec[1]);
          text.textContent = NS.tr(spec[1], spec[2]);
        }
      });
    });
    if (toolbar.classList.contains("gb-dtbl-open")) {
      UI.setStatus(NS.tr("docs-tables-toolbar-hint", "Editing table — select cells or place the cursor"));
      if (UI.scheduleRefresh) UI.scheduleRefresh();
    }
  }

  function hideToolbar() {
    if (!toolbar) return;
    toolbar.classList.remove("gb-dtbl-open");
    toolbar.classList.add("gb-dtbl-suspended");
    statusTable = null;
    UI.setStatus("");
  }
  function showToolbar() {
    if (!toolbar) return;
    toolbar.classList.remove("gb-dtbl-suspended");
    toolbar.classList.add("gb-dtbl-open");
  }

  UI.init = function () {
    build();
    if (document.addEventListener) {
      document.addEventListener("selectionchange", function () { UI.refresh(); });
      document.addEventListener("keydown", function (event) {
        if (event.key === "Escape" && toolbar && toolbar.contains(event.target)) {
          event.preventDefault();
          if (event.stopPropagation) event.stopPropagation();
          restoreSelection();
        }
      }, true);
      window.addEventListener("localeChanged", function () { relabel(); });
      if (UI.bindPlacement) UI.bindPlacement();
    }
    UI.refresh();
  };

  function rememberSelection() {
    try {
      var sel = window.getSelection ? window.getSelection() : null;
      if (!sel || !sel.rangeCount || !sel.getRangeAt) return;
      var range = sel.getRangeAt(0);
      if (!range) return;
      lastRange = typeof range.cloneRange === "function" ? range.cloneRange() : range;
    } catch (error) {   }
  }
  function restoreSelection() {
    if (toolbar && document.activeElement && toolbar.contains(document.activeElement) && NS.getArticle) {
      var article = NS.getArticle();
      if (article && article.focus) { try { article.focus({ preventScroll: true }); } catch (error) { article.focus(); } }
    }
    var restored = false;
    try {
      if (lastRange && window.getSelection) {
        var sel = window.getSelection();
        if (sel.removeAllRanges && sel.addRange) {
          sel.removeAllRanges();
          sel.addRange(lastRange);
          restored = true;
        }
      }
    } catch (error) { restored = false; }
    if (!restored && NS.cellFromSelection && NS.focusCell) {
      var cur = NS.cellFromSelection();
      if (cur) NS.focusCell(cur.table, cur.row, cur.col);
    }
  }
  UI.restoreSelection = restoreSelection;

  UI.refresh = function (table) {
    if (!toolbar) return;
    table = table || NS.activeTable();
    if (!table || (UI.modalOpen && UI.modalOpen())) {
      hideToolbar();
      return;
    }
    rememberSelection();
    showToolbar();
    var design = NS.resolveDesign ? NS.resolveDesign(table) : null;
    if (design) toolbar.setAttribute("data-docs-tbl-style", design.style);
    if (statusTable !== table || !statusNode || !statusNode.textContent) { statusTable = table; UI.setStatus(NS.tr("docs-tables-toolbar-hint", "Editing table — select cells or place the cursor")); }
    if (design) {
      setPressed("header", design.header);
      setPressed("banded", design.banded);
      setPressed("borders", design.borders);
    }
    updateCellControls(table);
    updateDisabled(table);
    ensureRovingTab();
    if (UI.position) UI.position(table);
  };

  function setPressed(action, value) {
    var node = toolbar.querySelector('[data-docs-table-action="' + action + '"]');
    if (!node) return;
    if (value === "mixed") node.setAttribute("aria-pressed", "mixed");
    else node.setAttribute("aria-pressed", value ? "true" : "false");
  }
  function setDisabled(action, disabled) {
    var node = toolbar.querySelector('[data-docs-table-action="' + action + '"]');
    if (!node) return;
    node.disabled = !!disabled;
    if (disabled) {
      node.setAttribute("disabled", "");
      node.setAttribute("aria-disabled", "true");
      node.setAttribute("tabindex", "-1");
    } else {
      node.removeAttribute("disabled");
      node.removeAttribute("aria-disabled");
    }
  }
  function cellHasClass(cell, name) {
    return !!cell && String(cell.getAttribute("class") || "").split(/\s+/).indexOf(name) >= 0;
  }
  function updateCellControls(table) {
    var selected = NS.selectedCells ? NS.selectedCells(table) : [];
    if (!selected.length && NS.cellFromSelection) {
      var cur = NS.cellFromSelection();
      if (cur && cur.cell) selected = [cur.cell];
    }
    var shaded = 0;
    selected.forEach(function (cell) { if (cellHasClass(cell, "docs-cell-shade")) shaded += 1; });
    setPressed("shading", shaded === 0 ? false : (shaded === selected.length ? true : "mixed"));
    var fills = selected.map(function (cell) {
      var raw = String(cell.getAttribute("style") || "");
      var match = raw.match(/(?:^|;)\s*background-color\s*:\s*([^;]+)/i);
      var value = match ? match[1].trim().toLowerCase() : "";
      return /^(transparent|none)$/.test(value) ? "" : value;
    });
    var distinctFills = fills.filter(function (value, index) { return fills.indexOf(value) === index; });
    if (selected.length && distinctFills.length > 1) setPressed("cellFill", "mixed");
    else setPressed("cellFill", distinctFills.length === 1 && distinctFills[0] !== "");
    var lineVals = selected.map(function (cell) {
      try { return typeof getComputedStyle === "function" ? getComputedStyle(cell).borderTopColor : ""; }
      catch (error) { return ""; }
    });
    var distinctLines = lineVals.filter(function (value, index) { return lineVals.indexOf(value) === index; });
    if (selected.length && distinctLines.length > 1) setPressed("bordersOptions", "mixed");
    else setPressed("bordersOptions", distinctLines.length === 1 && distinctLines[0] !== "rgba(0, 0, 0, 0)");
    var align = [];
    selected.forEach(function (cell) {
      var found = "";
      VALIGN.forEach(function (value) {
        if (cellHasClass(cell, "docs-cell-valign-" + value)) found = value;
      });
      align.push(found);
    });
    var distinct = align.filter(function (value, index) { return align.indexOf(value) === index; });
    VALIGN.forEach(function (value) {
      if (selected.length && distinct.length === 1 && distinct[0] === value) setPressed("valign" + value.charAt(0).toUpperCase() + value.slice(1), true);
      else if (selected.length && distinct.length > 1) setPressed("valign" + value.charAt(0).toUpperCase() + value.slice(1), "mixed");
      else setPressed("valign" + value.charAt(0).toUpperCase() + value.slice(1), false);
    });
  }
  function updateDisabled(table) {
    var model = NS.buildModel ? NS.buildModel(table) : null;
    var selected = NS.selectedCells ? NS.selectedCells(table) : [];
    if (!selected.length && NS.cellFromSelection) {
      var cur = NS.cellFromSelection();
      if (cur && cur.cell) selected = [cur.cell];
    }
    setDisabled("deleteRow", !model || model.rows <= 1);
    setDisabled("deleteCol", !model || model.cols <= 1);
    setDisabled("merge", selected.length < 2);
    var canSplit = selected.some(function (cell) {
      return parseInt(cell.getAttribute("rowspan") || "1", 10) > 1 ||
        parseInt(cell.getAttribute("colspan") || "1", 10) > 1;
    });
    setDisabled("split", !canSplit);
    var hasSpans = !!model && model.placements.some(function (p) {
      return p.ref.rowSpan > 1 || p.ref.colSpan > 1;
    });
    setDisabled("sortAsc", hasSpans);
    setDisabled("sortDesc", hasSpans);
    var classes = String(table.getAttribute("class") || "").split(/\s+/);
    setDisabled("padDec", classes.indexOf("docs-tbl-pad-compact") >= 0);
    setDisabled("padInc", classes.indexOf("docs-tbl-pad-relaxed") >= 0);
  }

  function closestFrom(node, selector, root) {
    var cursor = node;
    while (cursor && cursor !== root && cursor.nodeType === 1) {
      if (cursor.matches ? cursor.matches(selector) : (cursor.getAttribute && cursor.getAttribute("data-docs-table-action"))) {
        return cursor;
      }
      cursor = cursor.parentNode;
    }
    return null;
  }
  function toolbarButtons() {
    if (!toolbar || !toolbar.querySelectorAll) return [];
    return Array.prototype.slice.call(toolbar.querySelectorAll("button"));
  }
  function rovingTab(node) {
    toolbarButtons().forEach(function (item) {
      item.setAttribute("tabindex", item === node ? "0" : "-1");
    });
  }
  function ensureRovingTab() {
    var enabled = toolbarButtons().filter(function (node) {
      return !node.disabled && node.getAttribute("aria-disabled") !== "true";
    });
    var active = document.activeElement, activeButton = active && toolbar.contains(active) ? closestFrom(active, "button", toolbar) : null;
    if (activeButton && activeButton.disabled) {
      if (enabled[0]) { rovingTab(enabled[0]); if (enabled[0].focus) enabled[0].focus(); }
      return;
    }
    if (!enabled.some(function (node) { return node.getAttribute("tabindex") === "0"; }) && enabled[0]) enabled[0].setAttribute("tabindex", "0");
  }
  function onClick(event) {
    var node = closestFrom(event.target, "[data-docs-table-action]", toolbar);
    if (!node || !toolbar.contains(node) || node.disabled) return;
    if (NS.cellFromSelection && !NS.cellFromSelection() && UI.restoreSelection) UI.restoreSelection();
    dispatch(node.getAttribute("data-docs-table-action"));
  }

  function dispatch(action) {
    var ops = NS.ops || {};
    switch (action) {
      case "insertRowAbove": ops.insertRow && ops.insertRow("above"); break;
      case "insertRowBelow": ops.insertRow && ops.insertRow("below"); break;
      case "deleteRow": ops.deleteRow && ops.deleteRow(); break;
      case "insertColLeft": ops.insertCol && ops.insertCol("left"); break;
      case "insertColRight": ops.insertCol && ops.insertCol("right"); break;
      case "deleteCol": ops.deleteCol && ops.deleteCol(); break;
      case "merge": ops.merge && ops.merge(); break;
      case "split": ops.split && ops.split(); break;
      case "header": ops.toggleHeader && ops.toggleHeader(); break;
      case "banded": ops.toggleBanded && ops.toggleBanded(); break;
      case "borders": ops.toggleBorders && ops.toggleBorders(); break;
      case "shading": ops.toggleShading && ops.toggleShading(); break;
      case "cellFill": if (UI.openFillDialog) UI.openFillDialog(); break;
      case "bordersOptions": if (UI.openBorderDialog) UI.openBorderDialog(); break;
      case "regions": if (UI.openRegionsDialog) UI.openRegionsDialog(); break;
      case "padInc": ops.cellPadding && ops.cellPadding(1); break;
      case "padDec": ops.cellPadding && ops.cellPadding(-1); break;
      case "valignTop": ops.vAlign && ops.vAlign("top"); break;
      case "valignMiddle": ops.vAlign && ops.vAlign("middle"); break;
      case "valignBottom": ops.vAlign && ops.vAlign("bottom"); break;
      case "autofit": if (UI.openAutofitDialog) UI.openAutofitDialog(); else if (ops.autofit) ops.autofit(); break;
      case "sortAsc": ops.sort && ops.sort(false); break;
      case "sortDesc": ops.sort && ops.sort(true); break;
      case "tableToText": ops.tableToText && ops.tableToText(); break;
      case "colWidth": UI.openWidthDialog(); break;
      case "styles": UI.openStylePicker(); break;
      case "textToTable": UI.openTextToTable(); break;
      case "a11y": if (window.DocsTablesA11y) window.DocsTablesA11y.open(); break;
      default: break;
    }
    UI.refresh();
  }
  UI.dispatch = dispatch;

  UI.toggle = function () {
    if (!toolbar) return;
    if (toolbar.classList.contains("gb-dtbl-open")) {
      hideToolbar();
      return;
    }
    if (UI.modalOpen && UI.modalOpen()) return;
    toolbar.classList.remove("gb-dtbl-suspended");
    toolbar.classList.add("gb-dtbl-open");
    UI.refresh();
  };

  UI.el = el;
  UI.makeButton = button;
  UI.label = label;
  UI.icon = icon;
  UI.shortcutHint = function () {
    return NS.tr("docs-tables-shortcut", "Press Ctrl+Alt+T to open table tools");
  };
})(window);
