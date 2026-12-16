#!/usr/bin/env node
"use strict";

/*
 * #4208 — ordinary Docs table edits must patch the live table instead of
 * rebuilding it from the model. Captions, colgroups, thead/tbody/tfoot
 * groups, scope, ids, custom styles, nested tables and rich spans survive,
 * AutoFit only changes the width policy, sorting is typed/stable/scoped and
 * every operation is one undo step.
 *
 * Offline only: real Docs table modules on the shared mini DOM.
 * Run: node botui/ui/suite/tests/issue_4208_docs_table_preservation_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
  "botui/ui/suite/docs/modules/33_tables_model.js",
  "botui/ui/suite/docs/modules/33b_tables_commit.js",
  "botui/ui/suite/docs/modules/34_tables_ops.js",
  "botui/ui/suite/docs/modules/34b_tables_format.js",
];
let passed = 0;
let failed = 0;
function check(condition, label, detail) {
  if (condition) { passed += 1; return; }
  failed += 1;
  console.log("FAIL " + label + (detail === undefined ? "" : " :: " + detail));
}
function read(relative) { return fs.readFileSync(path.join(ROOT, relative), "utf8"); }

function createRange(cell) {
  return {
    _contents: null,
    _node: null,
    _collapsed: false,
    commonAncestorContainer: null,
    intersectsNode(node) { return this._contents === node || this._node === node; },
    selectNode(node) { this._node = node; this.commonAncestorContainer = node.parentNode || node; },
    selectNodeContents(node) { this._contents = node; this.commonAncestorContainer = node; },
    collapse() { this._collapsed = true; },
  };
}

function createEnv() {
  const document = createDocument();
  const article = document.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "doc-4208";
  document.body.appendChild(article);
  const selection = {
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
  document.createRange = function () { return createRange(null); };
  const events = { saves: 0, refreshes: 0, formats: [] };
  const windowStub = {
    getSelection() { return selection; },
    DocsTablesUI: {
      refresh() { events.refreshes += 1; },
      setStatus() {},
      rememberStyle() {},
    },
    gbFormat(command) { events.formats.push(command); return false; },
  };
  const sandbox = {
    window: windowStub,
    document,
    console,
    scheduleSave() { events.saves += 1; },
    updatePageCount() {},
    gbFormat: windowStub.gbFormat,
  };
  vm.createContext(sandbox);
  MODULES.forEach(function (relative) {
    vm.runInContext(read(relative), sandbox, { filename: relative });
  });
  return { NS: windowStub.DocsTables, window: windowStub, document, article, selection, events };
}

function attachTable(env, html) {
  const holder = env.document.createElement("div");
  holder.innerHTML = html;
  const table = holder.querySelector("table");
  env.article.appendChild(table);
  return table;
}

function selectCells(env, cells) {
  env.selection.removeAllRanges();
  const range = createRange(cells[0]);
  range._contents = cells.length === 1 ? cells[0] : null;
  range._node = cells.length > 1 ? cells[0] : null;
  range._intersects = cells.slice();
  range.intersectsNode = function (node) {
    return (cells.indexOf(node) >= 0) || this._contents === node || this._node === node;
  };
  env.selection._ranges = [range];
  env.selection.anchorNode = cells[0];
  env.selection.focusNode = cells[cells.length - 1];
}

function cellOf(table, rowId, index) {
  return table.querySelector("#" + rowId).cells[index];
}

const STRICT_TABLE =
  '<table data-docs-tables-id="tbl4208" class="docs-table docs-tbl-style-grid" data-custom="keep" ' +
  'style="margin-left:20px;width:82%;background:#0f766e">' +
  '<caption id="cap4208">Fruit table</caption>' +
  '<colgroup id="cols4208"><col id="col-a" style="width:80%"><col id="col-b" style="width:20%"></colgroup>' +
  '<thead><tr><th scope="col">Item</th><th scope="col">Qty</th></tr></thead>' +
  '<tbody id="group-a"><tr id="row-a" data-row="a"><td><span class="rich">Apple</span>' +
  '<table class="nested"><colgroup><col class="inner-col" style="width:33%"></colgroup>' +
  '<tbody><tr><td>inner</td></tr></tbody></table></td><td>2</td></tr></tbody>' +
  '<tbody id="group-b"><tr id="row-b" data-row="b"><td><span class="rich">Pear</span></td><td>10</td></tr></tbody>' +
  '<tfoot><tr id="row-foot"><td>Total</td><td>12</td></tr></tfoot>' +
  '</table>';

function checkStructure(table, label) {
  const style = table.getAttribute("style") || "";
  check(!!table.querySelector("caption#cap4208"), label + ": caption preserved");
  check(table.querySelectorAll("colgroup#cols4208").length === 1 &&
    table.querySelectorAll("colgroup#cols4208 col").length === 2, label + ": colgroup preserved");
  check(!!table.querySelector("thead th[scope='col']"), label + ": thead scope preserved");
  check(!!table.querySelector("tbody#group-a") && !!table.querySelector("tbody#group-b"),
    label + ": both tbody ids preserved");
  check(!!table.querySelector("tfoot"), label + ": tfoot preserved");
  check(table.getAttribute("data-custom") === "keep", label + ": table metadata preserved");
  check(table.getAttribute("class").indexOf("docs-table") >= 0, label + ": table class preserved");
  check(/margin-left\s*:\s*20px/.test(style) && /background/.test(style), label + ": unrelated table style preserved");
  check(!!table.querySelector("table.nested") && !!table.querySelector("span.rich"),
    label + ": nested table and rich span preserved");
}

function freshStrict() {
  const env = createEnv();
  const table = attachTable(env, STRICT_TABLE);
  return { env: env, table: table };
}

check("table model preserves caption, colgroup and row groups", (function () {
  const f = freshStrict();
  const model = f.env.NS.buildModel(f.table);
  const copy = f.env.NS.modelToTable(model);
  check(!!copy.querySelector("caption#cap4208"), "modelToTable: caption");
  check(!!copy.querySelector("colgroup#cols4208"), "modelToTable: colgroup");
  check(!!copy.querySelector("tbody#group-a") && !!copy.querySelector("tbody#group-b"), "modelToTable: both tbody groups");
  check(!!copy.querySelector("thead th[scope='col']"), "modelToTable: header scope");
  check(!!copy.querySelector("table.nested"), "modelToTable: nested table");
  return true;
})());

check("formatting operations patch in place and preserve layout metadata", (function () {
  const f = freshStrict();
  const env = f.env, table = f.table;
  const cell = cellOf(table, "row-a", 1);
  const nested = table.querySelector("table.nested");
  const rich = table.querySelector("span.rich");
  const caption = table.querySelector("caption#cap4208");
  selectCells(env, [cell]);
  check(env.NS.ops.toggleShading() === true, "toggleShading returns true");
  check(table === env.article.querySelector("table"), "toggleShading keeps table node");
  check(cell.classList.contains("docs-cell-shade"), "shading applied to target cell");
  check(env.selection.anchorNode === cell, "toggleShading keeps selection");
  checkStructure(table, "toggleShading");
  check(table.querySelector("table.nested") === nested && table.querySelector("span.rich") === rich &&
    table.querySelector("caption#cap4208") === caption, "shading keeps untouched nodes intact");
  selectCells(env, [cell]);
  check(env.NS.ops.vAlign("middle") === true, "vAlign returns true");
  check(cell.classList.contains("docs-cell-valign-middle") && cell.classList.contains("docs-cell-shade"),
    "vAlign keeps unrelated cell classes");
  check(env.selection.anchorNode === cell, "vAlign keeps selection");
  checkStructure(table, "vAlign");
  selectCells(env, [cell]);
  check(env.NS.ops.setColumnWidth(217) === true, "setColumnWidth returns true");
  check(table.querySelector("#col-b").getAttribute("style").indexOf("217px") >= 0,
    "setColumnWidth updates matching col definition");
  check(cell.getAttribute("style").indexOf("217px") >= 0, "setColumnWidth updates cells in column");
  check(table.querySelector("#col-a").getAttribute("style").indexOf("80%") >= 0,
    "setColumnWidth keeps other col definition");
  check(env.selection.anchorNode === cell, "setColumnWidth keeps selection");
  checkStructure(table, "setColumnWidth");
  return true;
})());

check("AutoFit modes change only width policy and handle merges", (function () {
  ["contents", "page", "fixed", "distribute"].forEach(function (mode) {
    const f = freshStrict();
    const env = f.env, table = f.table;
    const cell = cellOf(table, "row-a", 1);
    const colgroup = table.querySelector("colgroup#cols4208");
    selectCells(env, [cell]);
    const ok = mode === "fixed" ? env.NS.ops.autofit("fixed", 300) : env.NS.ops.autofit(mode);
    check(ok === true, "autofit " + mode + " returns true");
    check(table.getAttribute("data-docs-tbl-fit") === mode, "autofit " + mode + " marks policy");
    check(table.classList.contains("docs-tbl-fit-" + mode), "autofit " + mode + " class set");
    check(table.querySelector("colgroup#cols4208") === colgroup, "autofit " + mode + " keeps colgroup node");
    checkStructure(table, "autofit " + mode);
    check(env.selection.anchorNode === cell, "autofit " + mode + " keeps selection");
    const style = table.getAttribute("style") || "";
    if (mode === "contents") check(!/(?:^|;)\s*width\s*:/i.test(style), "autofit contents clears table width");
    if (mode === "page") check(/width\s*:\s*100%/.test(style), "autofit page sets 100% width");
    if (mode === "fixed") check(/width\s*:\s*300px/.test(style) && /table-layout\s*:\s*fixed/.test(style),
      "autofit fixed sets requested width and fixed layout");
    if (mode === "distribute") {
      check(/table-layout\s*:\s*fixed/.test(style), "autofit distribute uses fixed layout");
      check(table.querySelector("#col-a").getAttribute("style").indexOf("50%") >= 0 &&
        table.querySelector("#col-b").getAttribute("style").indexOf("50%") >= 0,
        "autofit distribute equalizes col definitions");
      check(table.querySelector(".inner-col").getAttribute("style").indexOf("33%") >= 0,
        "autofit distribute leaves nested table colgroup alone");
    }
  });
  const f = createEnv();
  const merged = attachTable(f.env,
    '<table data-docs-tables-id="tbl-merge-fit" style="margin-left:12px;background:#eee">' +
    '<caption>Merged</caption><colgroup><col style="width:10%"><col style="width:90%"></colgroup>' +
    '<tbody><tr id="m-row"><td colspan="2"><span class="rich">Merged cell</span></td></tr>' +
    '<tr id="n-row"><td>A</td><td>B</td></tr></tbody></table>');
  const mergedCell = cellOf(merged, "m-row", 0);
  selectCells(f.env, [mergedCell]);
  check(f.env.NS.ops.autofit("distribute") === true, "distribute handles merged cells");
  check(mergedCell.getAttribute("colspan") === "2", "distribute keeps merged colspan");
  check(!!merged.querySelector("caption") && merged.querySelectorAll("col").length === 2 &&
    !!merged.querySelector("span.rich"), "distribute keeps caption/colgroup/rich content on merged table");
  check(merged.getAttribute("style").indexOf("margin-left") >= 0 &&
    merged.getAttribute("style").indexOf("background") >= 0, "distribute keeps unrelated table style");
  return true;
})());

check("row and column insert/delete preserve groups, caption and colgroup", (function () {
  const f = freshStrict();
  const env = f.env, table = f.table;
  const cell = cellOf(table, "row-a", 1);
  selectCells(env, [cell]);
  check(env.NS.ops.insertRow("below") === true, "insertRow returns true");
  check(table === env.article.querySelector("table"), "insertRow keeps table node");
  check(table.querySelectorAll("tbody#group-a tr").length === 2 &&
    table.querySelectorAll("tbody#group-b tr").length === 1, "insertRow stays inside current tbody");
  check(table.querySelector("tbody#group-b").querySelector("tr").id === "row-b", "insertRow keeps sibling tbody id");
  checkStructure(table, "insertRow");
  check(env.selection.anchorNode && env.selection.anchorNode.tagName === "TD", "insertRow focuses a cell");
  check(env.NS.ops.deleteRow() === true, "deleteRow returns true");
  check(table.querySelectorAll("tbody#group-a tr").length === 1 &&
    table.querySelectorAll("tbody#group-b tr").length === 1, "deleteRow restores row groups");
  checkStructure(table, "deleteRow");
  const qty = cellOf(table, "row-a", 1);
  selectCells(env, [qty]);
  check(env.NS.ops.insertCol("right") === true, "insertCol returns true");
  check(table.querySelector("#row-a").cells.length === 3 && table.querySelector("#row-b").cells.length === 3 &&
    table.querySelector("#row-foot").cells.length === 3, "insertCol adds cells to every row");
  checkStructure(table, "insertCol");
  check(env.NS.ops.deleteCol() === true, "deleteCol returns true");
  check(table.querySelector("#row-a").cells.length === 2 && table.querySelector("#row-b").cells.length === 2,
    "deleteCol restores column counts");
  checkStructure(table, "deleteCol");
  return true;
})());

check("merge and split preserve table metadata and rich content", (function () {
  const f = freshStrict();
  const env = f.env, table = f.table;
  const first = cellOf(table, "row-a", 0), second = cellOf(table, "row-a", 1);
  selectCells(env, [first, second]);
  check(env.NS.ops.merge() === true, "merge returns true");
  const row = table.querySelector("#row-a");
  check(row.cells.length === 1 && row.cells[0].getAttribute("colspan") === "2", "merge sets colspan");
  checkStructure(table, "merge");
  check(!!table.querySelector("tbody#group-b #row-b"), "merge leaves other tbody untouched");
  selectCells(env, [row.cells[0]]);
  check(env.NS.ops.split() === true, "split returns true");
  check(row.cells.length === 2 && row.cells[0].getAttribute("colspan") === null, "split restores two cells");
  checkStructure(table, "split");
  check(!!table.querySelector("table.nested") && !!table.querySelector("span.rich"), "split keeps nested rich content");
  return true;
})());

function sortTable(rows, attrs) {
  return '<table data-docs-tables-id="sort-table"' + (attrs || "") + '>' +
    '<caption id="sort-cap">Sort</caption>' +
    '<colgroup><col style="width:60%"><col style="width:40%"></colgroup>' +
    '<thead><tr><th scope="col">Name</th><th scope="col">Value</th></tr></thead>' +
    '<tbody>' + rows + '</tbody>' +
    '<tfoot><tr id="sort-foot"><td>Total</td><td>0</td></tr></tfoot></table>';
}

check("sorting is typed, stable, complete-row and rejects spans before editing", (function () {
  const f = freshStrict();
  const env = f.env, table = f.table;
  selectCells(env, [cellOf(table, "row-a", 1)]);
  check(env.NS.ops.sort(false) === true, "numeric auto sort on reproduction table returns true");
  check(table.querySelector("tbody#group-a #row-a") && table.querySelector("tbody#group-b #row-b"),
    "numeric sort keeps complete records and groups");
  check(env.events.saves >= 1, "sort commits");
  checkStructure(table, "sort reproduction");

  const numeric = createEnv();
  const numericTable = attachTable(numeric,
    sortTable('<tr data-name="Ten"><td><span class="rich">Ten</span></td><td data-formula="10">10</td></tr>' +
      '<tr data-name="Two"><td><span class="rich">Two</span></td><td data-formula="2">2</td></tr>' +
      '<tr data-name="One"><td><span class="rich">One</span></td><td data-formula="1">1</td></tr>'));
  selectCells(numeric, [numericTable.querySelectorAll("tbody tr")[0].cells[1]]);
  check(numeric.NS.ops.sort(false, { type: "numeric" }) === true, "explicit numeric sort returns true");
  const numericOrder = Array.prototype.map.call(numericTable.querySelectorAll("tbody tr"), function (row) {
    return row.getAttribute("data-name");
  }).join(",");
  check(numericOrder === "One,Two,Ten", "numeric sort orders 1,2,10", numericOrder);
  check(numericTable.querySelector("tbody tr td[data-formula='1']") &&
    numericTable.querySelectorAll("tbody span.rich").length === 3, "numeric sort keeps rich cells and attributes");
  check(!!numericTable.querySelector("caption#sort-cap") && numericTable.querySelectorAll("col").length === 2,
    "numeric sort keeps caption/colgroup");

  const dates = createEnv();
  const dateTable = attachTable(dates,
    sortTable('<tr data-date="2024-12-01"><td>Dec</td><td>2024-12-01</td></tr>' +
      '<tr data-date="2023-01-15"><td>Jan</td><td>2023-01-15</td></tr>' +
      '<tr data-date="2024-02-10"><td>Feb</td><td>2024-02-10</td></tr>'));
  selectCells(dates, [dateTable.querySelectorAll("tbody tr")[0].cells[1]]);
  check(dates.NS.ops.sort(false, { type: "date" }) === true, "date sort returns true");
  const dateOrder = Array.prototype.map.call(dateTable.querySelectorAll("tbody tr"), function (row) {
    return row.getAttribute("data-date");
  }).join(",");
  check(dateOrder === "2023-01-15,2024-02-10,2024-12-01", "date sort orders chronological", dateOrder);

  const texts = createEnv();
  const textTable = attachTable(texts,
    sortTable('<tr data-text="banana"><td>banana</td><td>c</td></tr>' +
      '<tr data-text="Apple"><td>Apple</td><td>a</td></tr>' +
      '<tr data-text="cherry"><td>cherry</td><td>b</td></tr>'));
  selectCells(texts, [textTable.querySelectorAll("tbody tr")[0].cells[0]]);
  check(texts.NS.ops.sort(false, { type: "text", locale: "en" }) === true, "locale text sort returns true");
  const textOrder = Array.prototype.map.call(textTable.querySelectorAll("tbody tr"), function (row) {
    return row.getAttribute("data-text");
  }).join(",");
  check(textOrder === "Apple,banana,cherry", "locale-aware text sort orders case-insensitively", textOrder);

  const scoped = createEnv();
  const scopedTable = attachTable(scoped,
    '<table data-docs-tables-id="scoped"><caption id="cap-scope">Scoped</caption>' +
    '<colgroup><col id="c1"><col id="c2"></colgroup>' +
    '<thead><tr><th scope="col">Key</th><th scope="col">Num</th></tr></thead>' +
    '<tbody id="scope-a"><tr data-n="3"><td>A3</td><td>3</td></tr><tr data-n="1"><td>A1</td><td>1</td></tr></tbody>' +
    '<tbody id="scope-b"><tr data-n="4"><td>B4</td><td>4</td></tr><tr data-n="2"><td>B2</td><td>2</td></tr></tbody></table>');
  selectCells(scoped, [scopedTable.querySelector("#scope-a tr").cells[1]]);
  check(scoped.NS.ops.sort(false, { type: "numeric", scope: "group" }) === true, "group scope sort returns true");
  check(Array.prototype.map.call(scopedTable.querySelectorAll("#scope-a tr"), function (row) {
    return row.cells[1].textContent;
  }).join(",") === "1,3", "group scope sorts each tbody independently");
  check(Array.prototype.map.call(scopedTable.querySelectorAll("#scope-b tr"), function (row) {
    return row.cells[1].textContent;
  }).join(",") === "2,4", "group scope leaves other tbody sorted inside its own id");
  selectCells(scoped, [scopedTable.querySelector("#scope-a tr").cells[1]]);
  check(scoped.NS.ops.sort(false, { type: "numeric", scope: "table" }) === true, "table scope sort returns true");
  const tableScopeValues = Array.prototype.map.call(scopedTable.querySelectorAll("tbody tr"), function (row) {
    return row.cells[1].textContent;
  }).join(",");
  check(tableScopeValues === "1,2,3,4", "table scope sorts complete records across groups", tableScopeValues);
  check(scopedTable.querySelectorAll("#scope-a tr").length === 2 &&
    scopedTable.querySelectorAll("#scope-b tr").length === 2 &&
    !!scopedTable.querySelector("caption#cap-scope") && scopedTable.querySelectorAll("col").length === 2,
    "table scope preserves group ids and counts");

  const spanEnv = createEnv();
  const spanTable = attachTable(spanEnv,
    '<table data-docs-tables-id="span-sort"><caption id="span-cap">Spans</caption>' +
    '<colgroup><col><col></colgroup><tbody>' +
    '<tr><td colspan="2"><span class="rich">Wide</span></td></tr>' +
    '<tr><td>Apple</td><td>2</td></tr><tr><td>Pear</td><td>10</td></tr></tbody></table>');
  const before = spanEnv.article.innerHTML;
  selectCells(spanEnv, [spanTable.querySelector("tbody tr").cells[0]]);
  check(spanEnv.NS.ops.sort(false, { type: "numeric" }) === false, "sort rejects spans");
  check(spanEnv.article.innerHTML === before, "rejected sort leaves table unchanged");
  check(spanEnv.events.saves === 0, "rejected sort does not save");
  return true;
})());

check("each operation is one undo step with stable selection and restored structure", (function () {
  const f = freshStrict();
  const env = f.env, table = f.table;
  const cell = cellOf(table, "row-a", 1);
  selectCells(env, [cell]);
  const before = env.article.innerHTML;
  const savesBefore = env.events.saves;
  check(env.NS.ops.toggleShading() === true, "undo fixture shading applied");
  const after = env.article.innerHTML;
  check(after !== before && cell.classList.contains("docs-cell-shade"), "shading changed the live table");
  check(env.events.saves === savesBefore + 1, "operation saves once");
  check(env.selection.anchorNode === cell, "selection stays in the same cell");
  check(env.window.gbFormat("undo") === true, "one undo reverts the whole operation");
  check(env.article.innerHTML === before, "undo restores serialized structure exactly");
  checkStructure(env.article.querySelector("table"), "undo");
  const undoneCell = env.article.querySelector("table").querySelector("#row-a").cells[1];
  check(!undoneCell.classList.contains("docs-cell-shade"), "undo removes the cell class");
  check(env.selection.anchorNode === undoneCell, "undo focuses the same table cell");
  check(env.window.gbFormat("redo") === true, "redo reapplies the operation");
  check(env.article.innerHTML === after, "redo restores post-edit structure");
  checkStructure(env.article.querySelector("table"), "redo");
  check(env.article.querySelector("table").querySelector("#row-a").cells[1].classList.contains("docs-cell-shade"),
    "redo reapplies the cell class");
  return true;
})());

console.log("issue #4208 docs table preservation: " + passed + " passed, " + failed + " failed");
process.exit(failed ? 1 : 0);
