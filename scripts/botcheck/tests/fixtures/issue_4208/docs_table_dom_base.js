"use strict";

/*
 * Offline DOM scenario for #4208 (Docs table preservation).
 * Loaded by scripts/botcheck/src/bin/ui_tests_batch_141/docs_table_preservation.rs
 * inside QuickJS after botui/tests/lib/mini_dom.js and the real Docs table
 * modules. Each operation runs on a fresh table copy and compares serialized
 * structure, rendered layout signature, keyboard focus, saved content and
 * accessibility references before/after one undo/redo step.
 */

var window = globalThis;
globalThis.window = globalThis;

var __docs4208Document = createDocument();
var __docs4208Article = __docs4208Document.createElement("article");
__docs4208Article.setAttribute("contenteditable", "true");
__docs4208Article.setAttribute("data-doc-id", "doc-4208");
__docs4208Document.body.appendChild(__docs4208Article);
var document = __docs4208Document;
globalThis.document = __docs4208Document;

var __docs4208Events = { saves: [], refreshes: 0, formats: [], styles: [] };

function __docs4208ScheduleSave(docId, html) {
  __docs4208Events.saves.push({ id: String(docId || ""), html: String(html || "") });
}
function __docs4208UpdatePageCount() {}
function __docs4208GbFormat(command) {
  __docs4208Events.formats.push(String(command));
  return false;
}
globalThis.scheduleSave = __docs4208ScheduleSave;
globalThis.updatePageCount = __docs4208UpdatePageCount;
window.scheduleSave = __docs4208ScheduleSave;
window.updatePageCount = __docs4208UpdatePageCount;
window.gbFormat = __docs4208GbFormat;

var __docs4208Selection = {
  anchorNode: null,
  focusNode: null,
  _ranges: [],
  get rangeCount() { return this._ranges.length; },
  getRangeAt(index) { return this._ranges[index]; },
  removeAllRanges() { this._ranges = []; },
  addRange(range) {
    this._ranges.push(range);
    this.anchorNode = range._contents || range._node || this.anchorNode;
    this.focusNode = this.anchorNode;
  },
};
document.createRange = function () {
  return {
    _contents: null,
    _node: null,
    _collapsed: false,
    commonAncestorContainer: null,
    intersectsNode(node) {
      return this._contents === node || this._node === node ||
        (this._intersects && this._intersects.indexOf(node) >= 0);
    },
    selectNode(node) { this._node = node; this.commonAncestorContainer = node.parentNode || node; },
    selectNodeContents(node) { this._contents = node; this.commonAncestorContainer = node; },
    collapse() { this._collapsed = true; },
  };
};
window.getSelection = function () { return __docs4208Selection; };
window.DocsTablesUI = {
  refresh() { __docs4208Events.refreshes += 1; },
  setStatus() {},
  rememberStyle(name) { __docs4208Events.styles.push(String(name)); },
};

var __docs4208Passed = 0;
var __docs4208Failures = [];
function __docs4208Check(condition, label) {
  if (condition) { __docs4208Passed += 1; return true; }
  __docs4208Failures.push(label);
  return false;
}

var STRICT_TABLE =
  '<table data-docs-tables-id="tbl4208" class="docs-table docs-tbl-style-grid" data-custom="keep" ' +
  'aria-labelledby="cap4208" style="margin-left:20px;width:82%;background:#0f766e">' +
  '<caption id="cap4208">Fruit table</caption>' +
  '<colgroup id="cols4208"><col id="col-a" style="width:80%"><col id="col-b" style="width:20%"></colgroup>' +
  '<thead><tr id="row-head"><th id="h-item" scope="col">Item</th><th id="h-qty" scope="col">Qty</th></tr></thead>' +
  '<tbody id="group-a"><tr id="row-a" data-row="a"><td headers="h-item"><span class="rich">Apple</span>' +
  '<table class="nested"><caption id="nested-cap">Nested</caption>' +
  '<colgroup><col class="inner-col" style="width:33%"></colgroup>' +
  '<tbody><tr><td>inner</td></tr></tbody></table></td>' +
  '<td headers="h-qty">2</td></tr></tbody>' +
  '<tbody id="group-b"><tr id="row-b" data-row="b"><td headers="h-item"><span class="rich">Pear</span></td>' +
  '<td headers="h-qty">10</td></tr></tbody>' +
  '<tfoot><tr id="row-foot"><td>Total</td><td>12</td></tr></tfoot>' +
  '</table>';

var MERGED_TABLE =
  '<table data-docs-tables-id="tblmerge" class="docs-table docs-tbl-style-grid" ' +
  'style="margin-left:12px;width:82%;background:#f0f0f0">' +
  '<caption id="merge-cap">Merged</caption>' +
  '<colgroup id="merge-cols"><col id="merge-c1" style="width:60%"><col id="merge-c2" style="width:40%"></colgroup>' +
  '<thead><tr><th id="merge-h1" scope="col">Name</th><th id="merge-h2" scope="col">Value</th></tr></thead>' +
  '<tbody id="merge-body"><tr id="m-row"><td colspan="2"><span class="rich">Merged cell</span></td></tr>' +
  '<tr id="n-row"><td>A</td><td>B</td></tr></tbody>' +
  '<tfoot><tr><td>Total</td><td>0</td></tr></tfoot></table>';

var SPAN_TABLE =
  '<table data-docs-tables-id="span-sort"><caption id="span-cap">Spans</caption>' +
  '<colgroup><col style="width:60%"><col style="width:40%"></colgroup><tbody>' +
  '<tr><td colspan="2"><span class="rich">Wide</span></td></tr>' +
  '<tr><td>Apple</td><td>2</td></tr><tr><td>Pear</td><td>10</td></tr></tbody></table>';

function __docs4208SortTable(rows, attrs) {
  return '<table data-docs-tables-id="sort-table"' + (attrs || "") + '>' +
    '<caption id="sort-cap">Sort</caption>' +
    '<colgroup><col style="width:60%"><col style="width:40%"></colgroup>' +
    '<thead><tr><th id="sort-h1" scope="col">Name</th><th id="sort-h2" scope="col">Value</th></tr></thead>' +
    '<tbody>' + rows + '</tbody>' +
    '<tfoot><tr id="sort-foot"><td>Total</td><td>0</td></tr></tfoot></table>';
}

var SORT_NUMERIC_TABLE = __docs4208SortTable(
  '<tr data-name="Ten"><td><span class="rich">Ten</span></td><td data-formula="10">10</td></tr>' +
  '<tr data-name="Two"><td><span class="rich">Two</span></td><td data-formula="2">2</td></tr>' +
  '<tr data-name="One"><td><span class="rich">One</span></td><td data-formula="1">1</td></tr>');

var SORT_DATE_TABLE = __docs4208SortTable(
  '<tr data-date="2024-12-01"><td>Dec</td><td>2024-12-01</td></tr>' +
  '<tr data-date="2023-01-15"><td>Jan</td><td>2023-01-15</td></tr>' +
  '<tr data-date="2024-02-10"><td>Feb</td><td>2024-02-10</td></tr>');

var SORT_TEXT_TABLE = __docs4208SortTable(
  '<tr data-text="banana"><td>banana</td><td>c</td></tr>' +
  '<tr data-text="Apple"><td>Apple</td><td>a</td></tr>' +
  '<tr data-text="cherry"><td>cherry</td><td>b</td></tr>');

var SCOPED_SORT_TABLE =
  '<table data-docs-tables-id="scoped-sort" style="margin-left:8px;background:#eef">' +
  '<caption id="scope-cap">Scoped</caption>' +
  '<colgroup><col id="scope-c1" style="width:50%"><col id="scope-c2" style="width:50%"></colgroup>' +
  '<thead><tr><th id="scope-h1" scope="col">Key</th><th id="scope-h2" scope="col">Num</th></tr></thead>' +
  '<tbody id="scope-a"><tr data-n="3"><td>A3</td><td>3</td></tr>' +
  '<tr data-n="1"><td>A1</td><td>1</td></tr></tbody>' +
  '<tbody id="scope-b"><tr data-n="4"><td>B4</td><td>4</td></tr>' +
  '<tr data-n="2"><td>B2</td><td>2</td></tr></tbody>' +
  '<tfoot><tr data-foot="1"><td>Total</td><td>0</td></tr></tfoot></table>';

function __docs4208CellOf(table, rowId, index) {
  return table.querySelector("#" + rowId).cells[index];
}

function __docs4208SelectCells(cells) {
  __docs4208Selection.removeAllRanges();
  var range = document.createRange();
  range._contents = cells.length === 1 ? cells[0] : null;
  range._node = cells.length > 1 ? cells[0] : null;
  range._intersects = cells.slice();
  __docs4208Selection._ranges = [range];
  __docs4208Selection.anchorNode = cells[0];
  __docs4208Selection.focusNode = cells[cells.length - 1];
}

function __docs4208Reset() {
  __docs4208Selection._ranges = [];
  __docs4208Selection.anchorNode = null;
  __docs4208Selection.focusNode = null;
  __docs4208Events.saves = [];
  __docs4208Events.formats = [];
  __docs4208Events.styles = [];
  __docs4208Article.dispatchEvent({ type: "input", target: __docs4208Article });
}

function __docs4208Attach(html) {
  var holder = document.createElement("div");
  holder.innerHTML = html;
  var table = holder.querySelector("table");
  __docs4208Article.replaceChildren(table);
  return table;
}

function __docs4208AttrPairs(node) {
  var attrs = node && node.attributes ? node.attributes : {};
  var names = Object.keys(attrs).sort();
  return names.map(function (name) { return [name, String(attrs[name])]; });
}
function __docs4208ClassList(node) {
  return String(node.getAttribute("class") || "").split(/\s+/).filter(Boolean).sort();
}
function __docs4208StylePairs(node) {
  var raw = node.getAttribute("style") || "";
  var pairs = [];
  raw.split(";").forEach(function (decl) {
    var text = decl.trim();
    if (!text) return;
    var at = text.indexOf(":");
    if (at < 0) pairs.push([text.toLowerCase(), ""]);
    else pairs.push([text.slice(0, at).trim().toLowerCase(), text.slice(at + 1).trim()]);
  });
  pairs.sort(function (a, b) { return a[0] < b[0] ? -1 : (a[0] > b[0] ? 1 : 0); });
  return pairs;
}
function __docs4208OwnNodes(table, selector) {
  var NS = window.DocsTables;
  return Array.prototype.filter.call(table.querySelectorAll(selector), function (node) {
    return NS.closestEl(node, "table") === table;
  });
}

function __docs4208Layout(table) {
  var NS = window.DocsTables;
  var model = NS.buildModel(table);
  var occ = NS.layout(model);
  var ownCells = NS.ownCells(table);
  var colgroups = __docs4208OwnNodes(table, "colgroup").map(function (node) {
    return { attrs: __docs4208AttrPairs(node), style: __docs4208StylePairs(node) };
  });
  var cols = __docs4208OwnNodes(table, "col").map(function (node) {
    return { attrs: __docs4208AttrPairs(node), style: __docs4208StylePairs(node) };
  });
  var sections = [];
  var children = table.children || [];
  for (var i = 0; i < children.length; i += 1) {
    var child = children[i];
    if (child.nodeType !== 1) continue;
    var tag = String(child.tagName || "").toLowerCase();
    if (tag !== "thead" && tag !== "tbody" && tag !== "tfoot") continue;
    var rowIds = (child.children || []).filter(function (node) {
      return String(node.tagName || "").toLowerCase() === "tr";
    }).map(function (row) { return row.getAttribute("id") || ""; });
    sections.push({ tag: tag, attrs: __docs4208AttrPairs(child), rowIds: rowIds });
  }
  var grid = [];
  for (var r = 0; r < model.rows; r += 1) {
    for (var c = 0; c < model.cols; c += 1) {
      var entry = occ[r][c];
      if (!entry || !entry.start) continue;
      var cell = ownCells[entry.ref._idx];
      grid.push({
        row: r,
        col: c,
        tag: String(cell ? cell.tagName : entry.ref.tag).toLowerCase(),
        attrs: cell ? __docs4208AttrPairs(cell) : [],
        classes: cell ? __docs4208ClassList(cell) : [],
        style: cell ? __docs4208StylePairs(cell) : [],
        text: cell ? String(cell.textContent || "").trim() : "",
      });
    }
  }
  var caption = table.querySelector("caption");
  return {
    tableAttrs: __docs4208AttrPairs(table),
    tableClasses: __docs4208ClassList(table),
    tableStyle: __docs4208StylePairs(table),
    caption: caption ? { attrs: __docs4208AttrPairs(caption), text: caption.textContent } : null,
    colgroups: colgroups,
    cols: cols,
    sections: sections,
    rows: model.rows,
    colsCount: model.cols,
    grid: grid,
  };
}

function __docs4208FocusSnapshot(table) {
  var NS = window.DocsTables;
  var selection = window.getSelection();
  var current = NS.cellFromSelection();
  var anchor = selection && selection.anchorNode;
  var focus = selection && selection.focusNode;
  var cell = anchor ? NS.ownCell(anchor) : null;
  return {
    row: current ? current.row : -1,
    col: current ? current.col : -1,
    tag: cell ? String(cell.tagName || "").toLowerCase() : "",
    text: cell ? String(cell.textContent || "").trim() : "",
    inTable: !!(cell && table.contains(cell) && NS.closestEl(cell, "table") === table),
    anchorInTable: !!(anchor && table.contains(anchor)),
    focusInTable: !!(focus && table.contains(focus)),
  };
}

function __docs4208CheckA11y(table, label) {
  var NS = window.DocsTables;
  var report = window.DocsTablesA11y.check();
  __docs4208Check(report.results.length === 0, label + ": DocsTablesA11y reports no issues");
  var ids = {};
  var withIds = table.querySelectorAll("[id]");
  if (table.getAttribute("id")) withIds = [table].concat(Array.prototype.slice.call(withIds));
  Array.prototype.forEach.call(withIds, function (node) {
    var id = node.getAttribute("id");
    if (!id) return;
    __docs4208Check(!ids[id], label + ": duplicate id " + id);
    ids[id] = true;
  });
  var refNodes = table.querySelectorAll("[aria-labelledby],[aria-describedby],[headers]");
  if (table.getAttribute("aria-labelledby") || table.getAttribute("aria-describedby") || table.getAttribute("headers")) {
    refNodes = [table].concat(Array.prototype.slice.call(refNodes));
  }
  Array.prototype.forEach.call(refNodes, function (node) {
    ["aria-labelledby", "aria-describedby", "headers"].forEach(function (attr) {
      var raw = node.getAttribute(attr);
      if (!raw) return;
      String(raw).trim().split(/\s+/).forEach(function (token) {
        __docs4208Check(!!document.getElementById(token), label + ": " + attr + " reference " + token + " resolves");
      });
    });
  });
  var named = !!table.querySelector("caption") || !!table.getAttribute("aria-label") || !!table.getAttribute("aria-labelledby");
  __docs4208Check(named, label + ": table keeps its caption or accessible name");
  Array.prototype.forEach.call(table.querySelectorAll("th"), function (cell) {
    if (NS.closestEl(cell, "table") !== table) return;
    var scope = cell.getAttribute("scope");
    __docs4208Check(!!scope && ["col", "row", "colgroup", "rowgroup"].indexOf(scope) >= 0,
      label + ": header cell keeps a valid scope");
  });
}

function __docs4208CheckStrict(table, label, options) {
  var opts = options || {};
  __docs4208Check(!!table.querySelector("caption#cap4208"), label + ": caption preserved");
  __docs4208Check(table.querySelectorAll("colgroup#cols4208").length === 1 &&
    table.querySelectorAll("colgroup#cols4208 col").length === 2, label + ": colgroup preserved");
  if (opts.thead !== false) {
    __docs4208Check(!!table.querySelector("thead th[scope='col']"), label + ": thead scope preserved");
  }
  __docs4208Check(!!table.querySelector("tbody#group-a") && !!table.querySelector("tbody#group-b"),
    label + ": both tbody ids preserved");
  __docs4208Check(!!table.querySelector("tfoot"), label + ": tfoot preserved");
  __docs4208Check(table.getAttribute("data-custom") === "keep", label + ": table metadata preserved");
  __docs4208Check((table.getAttribute("class") || "").indexOf("docs-table") >= 0, label + ": table class preserved");
  var style = table.getAttribute("style") || "";
  __docs4208Check(/margin-left\s*:\s*20px/.test(style) && /background/.test(style),
    label + ": unrelated table style preserved");
  __docs4208Check(!!table.querySelector("table.nested") && !!table.querySelector("span.rich"),
    label + ": nested table and rich span preserved");
  if (opts.siblingRow !== false) {
    __docs4208Check(table.querySelectorAll("tbody#group-b #row-b").length === 1,
      label + ": sibling tbody row identity preserved");
  }
}
function __docs4208CheckToggledHeader(table, label, phase) {
  var undoing = phase === "undo";
  __docs4208CheckStrict(table, label, { thead: undoing });
  if (undoing) {
    __docs4208Check(!!table.querySelector("thead th[scope='col']"), label + ": undo restores thead header scope");
  } else {
    __docs4208Check(!table.querySelector("thead"), label + ": header row moved out of thead");
  }
}
function __docs4208CheckDeletedRow(table, label) {
  __docs4208CheckStrict(table, label, { siblingRow: false });
}
function __docs4208CheckMerged(table, label) {
  __docs4208Check(!!table.querySelector("caption#merge-cap"), label + ": merged table caption preserved");
  __docs4208Check(table.querySelectorAll("colgroup#merge-cols col").length === 2, label + ": merged colgroup preserved");
  __docs4208Check(!!table.querySelector("thead th[scope='col']"), label + ": merged table header scope preserved");
  __docs4208Check(!!table.querySelector("tbody#merge-body"), label + ": merged tbody preserved");
  __docs4208Check(!!table.querySelector("tfoot"), label + ": merged tfoot preserved");
  var style = table.getAttribute("style") || "";
  __docs4208Check(/margin-left\s*:\s*12px/.test(style) && /background/.test(style),
    label + ": merged table unrelated style preserved");
  __docs4208Check(!!table.querySelector("span.rich"), label + ": merged rich content preserved");
}
function __docs4208CheckSort(table, label) {
  __docs4208Check(!!table.querySelector("caption#sort-cap") || !!table.querySelector("caption#scope-cap"),
    label + ": sort caption preserved");
  __docs4208Check(table.querySelectorAll("colgroup col").length === 2, label + ": sort colgroup preserved");
  __docs4208Check(!!table.querySelector("thead th[scope='col']"), label + ": sort header scope preserved");
  __docs4208Check(!!table.querySelector("tfoot"), label + ": sort footer preserved");
}
function __docs4208CheckSpan(table, label) {
  __docs4208Check(!!table.querySelector("caption#span-cap"), label + ": span caption preserved");
  __docs4208Check(table.querySelectorAll("colgroup col").length === 2, label + ": span colgroup preserved");
  __docs4208Check(!!table.querySelector("span.rich"), label + ": span rich content preserved");
}

function __docs4208AttrOrder(table, selector, attr) {
  return Array.prototype.map.call(table.querySelectorAll(selector), function (row) {
    return row.getAttribute(attr);
  }).join(",");
}
function __docs4208CellTextOrder(table, selector, index) {
  return Array.prototype.map.call(table.querySelectorAll(selector), function (row) {
    return row.cells[index].textContent;
  }).join(",");
}
