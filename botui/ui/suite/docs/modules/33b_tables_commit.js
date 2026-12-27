"use strict";
(function (window) {
  var NS = (window.DocsTables = window.DocsTables || {});
  function activeTable() {
    var article = NS.getArticle();
    if (!article || !window.getSelection) return null;
    var sel = window.getSelection();
    var node = sel && sel.anchorNode;
    var cell = NS.ownCell(node);
    if (!cell || !article.contains(cell)) return null;
    var table = NS.closestEl(cell, "table");
    return table && article.contains(table) ? table : null;
  }
  NS.activeTable = activeTable;
  function cellAt(table, row, col) {
    var model = NS.buildModel(table);
    if (!model) return null;
    var occ = NS.layout(model);
    var entry = occ[row] && occ[row][col];
    if (!entry) return null;
    return NS.ownCells(table)[entry.ref._idx] || null;
  }
  NS.cellAt = cellAt;
  function cellFromSelection() {
    var table = activeTable();
    if (!table || !window.getSelection()) return null;
    var cell = NS.ownCell(window.getSelection().anchorNode);
    var idx = NS.ownCells(table).indexOf(cell);
    var model = NS.buildModel(table);
    if (!model || idx < 0) return null;
    var occ = NS.layout(model);
    for (var r = 0; r < model.rows; r++) {
      for (var c = 0; c < model.cols; c++) {
        if (occ[r][c] && occ[r][c].ref._idx === idx) {
          return { table: table, cell: cell, row: r, col: c, ref: occ[r][c].ref, model: model };
        }
      }
    }
    return null;
  }
  NS.cellFromSelection = cellFromSelection;
  function selectedCells(table) {
    var found = [];
    if (!table || !window.getSelection || !window.getSelection()) return found;
    var sel = window.getSelection();
    if (!sel.getRangeAt || !sel.rangeCount) return found;
    var range;
    try { range = sel.getRangeAt(0); } catch (error) { return found; }
    NS.ownCells(table).forEach(function (cell) {
      var inside = false;
      try {
        inside = typeof range.intersectsNode === "function"
          ? range.intersectsNode(cell)
          : !!(range.commonAncestorContainer && cell.contains(range.commonAncestorContainer));
      } catch (error) { inside = false; }
      if (inside || cell === NS.ownCell(sel.anchorNode) || cell === NS.ownCell(sel.focusNode)) {
        found.push(cell);
      }
    });
    return found;
  }
  NS.selectedCells = selectedCells;
  function selectionRect(table) {
    var cells = selectedCells(table);
    if (!cells.length) return null;
    var model = NS.buildModel(table);
    var occ = NS.layout(model);
    var indexes = cells.map(function (cell) { return NS.ownCells(table).indexOf(cell); });
    var minR = model.rows, minC = model.cols, maxR = -1, maxC = -1;
    for (var r = 0; r < model.rows; r++) {
      for (var c = 0; c < model.cols; c++) {
        var entry = occ[r][c];
        if (entry && indexes.indexOf(entry.ref._idx) >= 0) {
          minR = Math.min(minR, r); minC = Math.min(minC, c);
          maxR = Math.max(maxR, r); maxC = Math.max(maxC, c);
        }
      }
    }
    return maxR < 0 ? null : { minR: minR, minC: minC, maxR: maxR, maxC: maxC, model: model };
  }
  NS.selectionRect = selectionRect;
  function focusCell(table, row, col) {
    var cell = cellAt(table, row, col);
    if (!cell || !window.getSelection || !document.createRange) return;
    try {
      var range = document.createRange();
      range.selectNodeContents(cell);
      range.collapse(true);
      var sel = window.getSelection();
      sel.removeAllRanges();
      sel.addRange(range);
    } catch (error) {   }
  }
  NS.focusCell = focusCell;
  function replaceTable(table, newTable, focus) {
    if (!table || !table.parentNode || !newTable) return null;
    var id = table.getAttribute("data-docs-tables-id") || NS.uid();
    table.setAttribute("data-docs-tables-id", id);
    newTable.setAttribute("data-docs-tables-id", id);
    var html = newTable.outerHTML;
    if (!html) return null;
    var committed = false;
    try {
      if (typeof document.execCommand === "function" && document.createRange && window.getSelection) {
        var range = document.createRange();
        range.selectNode(table);
        var sel = window.getSelection();
        sel.removeAllRanges();
        sel.addRange(range);
        committed = !!gbFormat("insertHTML", html);
      }
    } catch (error) { committed = false; }
    if (!committed) {
      try { table.outerHTML = html; } catch (replaceError) { return null; }
    }
    NS.save();
    var article = NS.getArticle();
    var query = '[data-docs-tables-id="' + id + '"]';
    var next = article && article.querySelector ? article.querySelector(query) : null;
    if (focus && next) focusCell(next, focus.row, focus.col);
    if (next && window.DocsTablesUI && typeof window.DocsTablesUI.refresh === "function") {
      window.DocsTablesUI.refresh(next);
    }
    return next;
  }
  NS.replaceTable = replaceTable;
  function clearDesignOverrides(table, includeCustom) {
    if (!table) return;
    ["data-docs-tbl-line-color", "data-docs-tbl-line-width", "data-docs-tbl-line-style",
     "data-docs-tbl-border-width", "data-docs-tbl-edges"].forEach(function (name) {
      table.removeAttribute(name);
    });
    var pattern = includeCustom ? /^--gb-dtbl-/ : /^--gb-dtbl-(line|outer)-/;
    var raw = String(table.getAttribute("style") || "");
    var kept = raw.split(";").map(function (decl) { return decl.trim(); }).filter(function (decl) {
      return decl && !pattern.test(decl);
    });
    if (kept.length) table.setAttribute("style", kept.join(";"));
    else if (table.getAttribute("style") !== null) table.removeAttribute("style");
  }
  NS.clearDesignOverrides = clearDesignOverrides;
  function patchElementAttrs(el, attrs, skip) {
    if (!el || !el.getAttribute) return;
    var desired = {}, skipNames = skip || [], existing = [], source = el.attributes;
    (attrs || []).forEach(function (pair) { desired[String(pair[0]).toLowerCase()] = String(pair[1]); });
    if (source) {
      if (typeof source.length === "number") {
        for (var i = 0; i < source.length; i++) if (source[i] && source[i].name) existing.push(source[i].name);
      } else Object.keys(source).forEach(function (name) { existing.push(name); });
    }
    existing.forEach(function (name) {
      if (skipNames.indexOf(String(name).toLowerCase()) >= 0) return;
      if (!Object.prototype.hasOwnProperty.call(desired, name)) el.removeAttribute(name);
    });
    Object.keys(desired).forEach(function (name) {
      if (skipNames.indexOf(name) >= 0) return;
      if (el.getAttribute(name) !== desired[name]) el.setAttribute(name, desired[name]);
    });
  }
  NS.patchElementAttrs = patchElementAttrs;
  function detach(node) {
    if (!node || !node.parentNode) return;
    var parent = node.parentNode;
    if (typeof parent.removeChild === "function") { parent.removeChild(node); return; }
    if (parent.childNodes) {
      var index = Array.prototype.indexOf.call(parent.childNodes, node);
      if (index >= 0) Array.prototype.splice.call(parent.childNodes, index, 1);
    }
    node.parentNode = null;
  }
  function insertBefore(parent, node, reference) {
    if (!parent || !node) return;
    if (node.parentNode) detach(node);
    if (typeof parent.insertBefore === "function") { parent.insertBefore(node, reference || null); return; }
    if (reference && parent.childNodes) {
      var index = Array.prototype.indexOf.call(parent.childNodes, reference);
      if (index >= 0) {
        Array.prototype.splice.call(parent.childNodes, index, 0, node);
        node.parentNode = parent;
        return;
      }
    }
    parent.appendChild(node);
  }
  function appendNode(parent, node) {
    if (!parent || !node) return;
    if (node.parentNode) detach(node);
    parent.appendChild(node);
  }
  function replaceNode(parent, oldNode, newNode) {
    if (!parent || !oldNode || !newNode) return;
    var index = parent.childNodes ? Array.prototype.indexOf.call(parent.childNodes, oldNode) : -1;
    if (index < 0) return;
    var next = parent.childNodes[index + 1] || null;
    if (newNode.parentNode) detach(newNode);
    detach(oldNode);
    insertBefore(parent, newNode, next);
  }
  function matchingChildren(parent, tags) {
    var found = [];
    Array.prototype.forEach.call(parent && parent.childNodes || [], function (child) {
      if (child.nodeType === 1 && tags.indexOf(String(child.tagName || "").toLowerCase()) >= 0) found.push(child);
    });
    return found;
  }
  function orderChildren(parent, desired, tags) {
    if (!parent) return;
    matchingChildren(parent, tags).forEach(function (child) { if (desired.indexOf(child) < 0) detach(child); });
    for (var i = 0; i < desired.length; i++) {
      var node = desired[i], present = matchingChildren(parent, tags), at = present[i] || null;
      if (node.parentNode !== parent || at !== node) {
        if (at) insertBefore(parent, node, at); else appendNode(parent, node);
      }
    }
  }
  function applyCellAttributes(ref, cell) {
    patchElementAttrs(cell, ref.attrs || [], ["rowspan", "colspan", "scope"]);
    [["rowspan", ref.rowSpan > 1 ? String(ref.rowSpan) : null],
     ["colspan", ref.colSpan > 1 ? String(ref.colSpan) : null],
     ["scope", ref.scope || null]].forEach(function (entry) {
      if (entry[1] === null) { if (cell.getAttribute(entry[0]) !== null) cell.removeAttribute(entry[0]); }
      else if (cell.getAttribute(entry[0]) !== entry[1]) cell.setAttribute(entry[0], entry[1]);
    });
  }
  function applyCellContent(ref, cell) {
    var html = ref.html || "&nbsp;";
    if (!ref.el || ref.originalHtml == null || ref.html !== ref.originalHtml) {
      if (cell.innerHTML !== html) cell.innerHTML = html;
      ref.originalHtml = html;
    }
    ref.el = cell;
  }
  function ensureCell(ref, cell, rowEl) {
    var wantedTag = ref.tag || "td";
    if (String(cell.tagName || "").toLowerCase() !== wantedTag) {
      var fresh = document.createElement(wantedTag);
      applyCellAttributes(ref, fresh);
      fresh.innerHTML = ref.html || "&nbsp;";
      ref.originalHtml = ref.html || "&nbsp;";
      replaceNode(rowEl, cell, fresh);
      ref.el = fresh;
      return fresh;
    }
    applyCellAttributes(ref, cell);
    applyCellContent(ref, cell);
    return cell;
  }
  function applyModel(model) {
    if (!model || !model.table || !model.table.parentNode) return false;
    var table = model.table, rows = model.rows || 0, sections = model.sections || [], bySection = {};
    for (var r = 0; r < rows; r++) {
      var sIdx = model.rowSectionIdx && model.rowSectionIdx.length ? model.rowSectionIdx[r] : 0;
      if (!bySection[sIdx]) bySection[sIdx] = [];
      bySection[sIdx].push(r);
    }
    var desiredSections = [];
    sections.forEach(function (sec, index) {
      if (!sec.el) {
        sec.el = document.createElement(sec.tag || "tbody");
        patchElementAttrs(sec.el, sec.attrs || [], []);
        var nextEl = null;
        for (var next = index + 1; next < sections.length && !nextEl; next++) {
          if (sections[next].el && sections[next].el.parentNode === table) nextEl = sections[next].el;
        }
        for (var prev = index - 1; prev >= 0 && !nextEl; prev--) {
          if (sections[prev].el && sections[prev].el.parentNode === table) nextEl = sections[prev].el.nextSibling || null;
        }
        if (nextEl) insertBefore(table, sec.el, nextEl); else appendNode(table, sec.el);
      } else {
        patchElementAttrs(sec.el, sec.attrs || [], []);
        if (sec.el.parentNode !== table) appendNode(table, sec.el);
      }
      desiredSections.push(sec.el);
    });
    matchingChildren(table, ["thead", "tbody", "tfoot"]).forEach(function (child) {
      if (desiredSections.indexOf(child) < 0) detach(child);
    });
    orderChildren(table, desiredSections, ["thead", "tbody", "tfoot"]);
    var desiredRowsAll = [];
    sections.forEach(function (sec, index) {
      if (!sec.el) return;
      var desiredRows = (bySection[index] || []).map(function (rowIndex) {
        var rowEl = model.rowEls ? model.rowEls[rowIndex] : null;
        if (!rowEl) { rowEl = document.createElement("tr"); if (model.rowEls) model.rowEls[rowIndex] = rowEl; }
        patchElementAttrs(rowEl, model.rowAttrs[rowIndex] || [], []);
        var desiredCells = [];
        model.placements.filter(function (p) { return p.row === rowIndex; })
          .sort(function (a, b) { return a.col - b.col; })
          .forEach(function (placement) {
            var ref = placement.ref, cell = ref.el || document.createElement(ref.tag || "td");
            desiredCells.push(ensureCell(ref, cell, rowEl));
          });
        matchingChildren(rowEl, ["td", "th"]).forEach(function (child) {
          if (desiredCells.indexOf(child) < 0) detach(child);
        });
        orderChildren(rowEl, desiredCells, ["td", "th"]);
        return rowEl;
      });
      matchingChildren(sec.el, ["tr"]).forEach(function (child) {
        if (desiredRows.indexOf(child) < 0) detach(child);
      });
      orderChildren(sec.el, desiredRows, ["tr"]);
      desiredRowsAll = desiredRowsAll.concat(desiredRows);
    });
    matchingChildren(table, ["tr"]).forEach(function (child) {
      if (desiredRowsAll.indexOf(child) < 0) detach(child);
    });
    return true;
  }
  NS.applyModel = applyModel;
  function serializeNode(node) {
    if (!node) return "";
    if (typeof node.outerHTML === "string") return node.outerHTML;
    if (node.nodeType === 3) return node.nodeValue || node.data || "";
    var tag = String(node.tagName || "").toLowerCase(), attrs = "", map = node.attributes || {};
    if (typeof map.length === "number") {
      for (var i = 0; i < map.length; i++) if (map[i] && map[i].name) {
        attrs += " " + map[i].name + '="' + String(map[i].value).replace(/"/g, "&quot;") + '"';
      }
    } else Object.keys(map).forEach(function (name) {
      attrs += " " + name + '="' + String(map[name]).replace(/"/g, "&quot;") + '"';
    });
    if (["col", "br", "img", "hr", "input", "meta", "link"].indexOf(tag) >= 0) return "<" + tag + attrs + ">";
    var html = "<" + tag + attrs + ">";
    Array.prototype.forEach.call(node.childNodes || [], function (child) { html += serializeNode(child); });
    return html + "</" + tag + ">";
  }
  function parseTableSnapshot(html) {
    var holder = document.createElement("div");
    holder.innerHTML = html;
    if (holder.querySelector) {
      var found = holder.querySelector("table");
      if (found) return found;
    }
    var children = holder.childNodes || [];
    for (var i = 0; i < children.length; i++) {
      if (children[i].nodeType === 1 && String(children[i].tagName || "").toLowerCase() === "table") return children[i];
    }
    return null;
  }
  var tableUndo = [], tableRedo = [], undoHookInstalled = false, undoInputBound = false;
  function captureFocus(table) {
    var cur = NS.cellFromSelection();
    return cur && cur.table === table ? { row: cur.row, col: cur.col } : null;
  }
  function restoreSnapshot(entry, side) {
    var article = NS.getArticle(), current = article && article.querySelector
      ? article.querySelector('[data-docs-tables-id="' + entry.id + '"]') : null;
    if (!current || !current.parentNode) return null;
    var fresh = parseTableSnapshot(entry[side]);
    if (!fresh) return null;
    replaceNode(current.parentNode, current, fresh);
    if (entry[side + "Focus"]) focusCell(fresh, entry[side + "Focus"].row, entry[side + "Focus"].col);
    NS.save();
    if (window.DocsTablesUI && typeof window.DocsTablesUI.refresh === "function") window.DocsTablesUI.refresh(fresh);
    return fresh;
  }
  function applyTableHistory(side) {
    var from = side === "undo" ? tableUndo : tableRedo, to = side === "undo" ? tableRedo : tableUndo;
    if (!from.length) return false;
    var entry = from.pop(), result = restoreSnapshot(entry, side === "undo" ? "before" : "after");
    if (!result) { from.push(entry); return false; }
    to.push(entry);
    return true;
  }
  NS.undoTableEdit = function () { return applyTableHistory("undo"); };
  NS.redoTableEdit = function () { return applyTableHistory("redo"); };
  function installUndoHook() {
    if (undoHookInstalled || typeof window.gbFormat !== "function") return;
    undoHookInstalled = true;
    var original = window.gbFormat;
    window.gbFormat = function (command) {
      if (command === "undo" && tableUndo.length) return !!applyTableHistory("undo");
      if (command === "redo" && tableRedo.length) return !!applyTableHistory("redo");
      return original.apply(this, arguments);
    };
    if (!undoInputBound) {
      undoInputBound = true;
      var article = NS.getArticle();
      if (article && typeof article.addEventListener === "function") {
        article.addEventListener("input", function () { tableUndo.length = 0; tableRedo.length = 0; });
      }
    }
  }
  function commitTable(table, mutate, options) {
    if (!table || !table.parentNode) return false;
    var opts = options || {};
    if (!table.getAttribute("data-docs-tables-id")) table.setAttribute("data-docs-tables-id", NS.uid());
    var article = NS.getArticle(), ctrl = article && article.__docsVirtualCtrl, changed = false;
    var execute = function () {
      if (typeof mutate === "function" && mutate() === false) return false;
      if (opts.focus) focusCell(table, opts.focus.row, opts.focus.col);
      changed = true;
      return true;
    };
    if (ctrl && typeof ctrl.formatTransaction === "function") {
      var transaction = ctrl.formatTransaction(execute);
      if (transaction === false || !changed) return false;
    } else {
      var beforeHtml = serializeNode(table), beforeFocus = captureFocus(table);
      if (!execute()) return false;
      var afterHtml = serializeNode(table);
      if (beforeHtml && afterHtml && beforeHtml !== afterHtml) {
        installUndoHook();
        tableUndo.push({
          id: table.getAttribute("data-docs-tables-id"), before: beforeHtml, after: afterHtml,
          beforeFocus: beforeFocus, afterFocus: captureFocus(table),
        });
        if (tableUndo.length > 30) tableUndo.shift();
        tableRedo.length = 0;
      }
    }
    NS.save();
    if (window.DocsTablesUI && typeof window.DocsTablesUI.refresh === "function") window.DocsTablesUI.refresh(table);
    return true;
  }
  NS.commitTable = commitTable;
  NS.commitModel = function (model, focus) {
    if (!model || !model.table) return false;
    return commitTable(model.table, function () { return applyModel(model); }, { focus: focus });
  };
  NS.replaceNode = function (node, html, callback) {
    if (!node || !node.parentNode || !html) return false;
    var committed = false;
    try {
      if (typeof document.execCommand === "function" && document.createRange && window.getSelection) {
        var range = document.createRange();
        range.selectNode(node);
        var sel = window.getSelection();
        sel.removeAllRanges();
        sel.addRange(range);
        committed = !!gbFormat("insertHTML", html);
      }
    } catch (error) { committed = false; }
    if (!committed) {
      try { node.outerHTML = html; } catch (replaceError) { return false; }
    }
    NS.save();
    if (typeof callback === "function") callback();
    return true;
  };
  NS.cellText = function (cell) {
    return (cell.textContent || "").replace(/\u00a0/g, " ").trim();
  };
})(window);
