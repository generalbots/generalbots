/* #3998 — browser-local table review state and export helpers. */
(function (global) {
  "use strict";

  var PREFIX = "gb-vision-table-review:v1:";
  var LIMIT = 30;
  var current = null;

  function t(key, fallback, params) {
    var text = global.gbT ? global.gbT(key, fallback, params) : fallback;
    if (text == null || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = String(text).split("{" + name + "}").join(String(params[name]));
      text = String(text).split("{ $" + name + " }").join(String(params[name]));
    });
    return text;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function clone(value) {
    try { return JSON.parse(JSON.stringify(value)); } catch (error) { return null; }
  }

  function has(object, key) {
    return Object.prototype.hasOwnProperty.call(object || {}, key);
  }

  function number(value, fallback) {
    var parsed = Number(value);
    return Number.isFinite(parsed) ? parsed : fallback;
  }

  function sourceKey(pageIndex, blockIndex, row, column) {
    return [pageIndex, blockIndex, row, column].join("/");
  }

  function layoutFrom(value) {
    var data = value || {};
    if (data.layout && typeof data.layout === "object") return data.layout;
    if (data.outputs && data.outputs.json && typeof data.outputs.json === "object") return data.outputs.json;
    if (data.document && typeof data.document === "object") return data.document;
    return data.pages ? data : null;
  }

  function tablesFrom(value) {
    var layout = layoutFrom(value);
    if (!layout || !Array.isArray(layout.pages)) return [];
    var tables = [];
    layout.pages.forEach(function (page, pageIndex) {
      (Array.isArray(page.blocks) ? page.blocks : []).forEach(function (block, blockIndex) {
        if (String(block && block.kind || "").toLowerCase() !== "table") return;
        var raw = Array.isArray(block.cells) ? block.cells : [];
        if (!raw.length) return;
        var id = "p" + String(page.page || pageIndex + 1) + "-b" + String(blockIndex);
        var cells = raw.map(function (item) {
          var row = Math.max(0, Math.floor(number(item.row, 0)));
          var column = Math.max(0, Math.floor(number(item.column, 0)));
          return {
            key: sourceKey(pageIndex, blockIndex, row, column), row: row, column: column,
            rowSpan: Math.max(1, Math.floor(number(item.row_span, item.rowSpan || 1))),
            columnSpan: Math.max(1, Math.floor(number(item.column_span, item.columnSpan || 1))),
            text: item.text == null ? "" : String(item.text),
            bbox: item.bbox && typeof item.bbox === "object" ? item.bbox : null,
            inferred: !item.bbox || number(item.bbox.width, 0) <= 0 || number(item.bbox.height, 0) <= 0,
            hidden: false,
          };
        });
        var rows = 0;
        var columns = 0;
        cells.forEach(function (cell) {
          rows = Math.max(rows, cell.row + cell.rowSpan);
          columns = Math.max(columns, cell.column + cell.columnSpan);
        });
        tables.push({
          id: id, page: number(page.page, pageIndex + 1), block: blockIndex,
          text: block.text == null ? "" : String(block.text), rows: rows, columns: columns, cells: cells,
        });
      });
    });
    return tables;
  }

  function keyFor(digest) {
    return PREFIX + String(digest || "offline").replace(/[^a-z0-9_-]/gi, "").slice(0, 128);
  }

  function save() {
    if (!current) return;
    try {
      localStorage.setItem(keyFor(current.digest), JSON.stringify({
        version: 1, digest: current.digest, sourceName: current.sourceName,
        originalTables: current.originalTables, tables: current.tables, edits: current.edits,
        selectedRows: current.selectedRows, selectedCell: current.selectedCell,
        headerRows: current.headerRows, originalText: current.originalText,
      }));
    } catch (error) { /* Local persistence is best effort. */ }
  }

  function load(digest) {
    try {
      var raw = localStorage.getItem(keyFor(digest));
      var value = raw ? JSON.parse(raw) : null;
      if (!value || !Array.isArray(value.tables) || !Array.isArray(value.originalTables)) return null;
      value.digest = String(digest || value.digest || "offline");
      value.edits = value.edits && typeof value.edits === "object" ? value.edits : {};
      value.selectedRows = value.selectedRows && typeof value.selectedRows === "object" ? value.selectedRows : {};
      value.headerRows = value.headerRows && typeof value.headerRows === "object" ? value.headerRows : {};
      value.history = [];
      return value;
    } catch (error) { return null; }
  }

  function open(value, meta) {
    var tables = tablesFrom(value);
    if (!tables.length) return false;
    var details = meta || {};
    var digest = String(details.digest || details.sourceName || "offline");
    current = load(digest) || {
      version: 1, digest: digest, sourceName: String(details.sourceName || "table.csv"),
      originalTables: clone(tables) || [], tables: clone(tables) || [], edits: {}, selectedRows: {},
      selectedCell: null, headerRows: {}, history: [], originalText: String(details.originalText || ""),
    };
    current.digest = digest;
    current.sourceName = String(details.sourceName || current.sourceName || "table.csv");
    current.originalText = String(details.originalText || current.originalText || "");
    save();
    return true;
  }

  function close() { current = null; }

  function originalText(value) {
    var layout = layoutFrom(value) || {};
    var data = value || {};
    return String(layout.markdown || layout.searchable_text || data.text || data.searchable_text || data.ocr_text || "");
  }

  function state() { return current; }

  function grid(table) {
    var result = [];
    for (var row = 0; row < table.rows; row++) result[row] = [];
    table.cells.forEach(function (cell) {
      if (cell.hidden) return;
      for (var row = cell.row; row < Math.min(table.rows, cell.row + cell.rowSpan); row++) {
        for (var column = cell.column; column < Math.min(table.columns, cell.column + cell.columnSpan); column++) {
          if (!result[row][column]) result[row][column] = { cell: cell, origin: row === cell.row && column === cell.column };
        }
      }
    });
    return result;
  }

  function valueFor(cell) {
    if (!cell) return "";
    return has(current.edits, cell.key) ? String(current.edits[cell.key]) : String(cell.text || "");
  }

  function rowKey(tableId, row) { return tableId + ":" + row; }

  function selectedCount() {
    return current ? current.tables.reduce(function (count, table) {
      return count + selectedRows(table).length;
    }, 0) : 0;
  }

  function selectedRows(table) {
    var header = Number(current.headerRows[table.id] || 0);
    return Object.keys(current.selectedRows).filter(function (key) {
      return current.selectedRows[key] && key.indexOf(table.id + ":") === 0;
    }).map(function (key) { return Number(key.slice(table.id.length + 1)); })
      .filter(function (row) { return row >= 0 && row < table.rows && row !== header; })
      .sort(function (a, b) { return a - b; });
  }

  function rowValues(table, row) {
    var cells = grid(table)[row] || [];
    var values = [];
    for (var column = 0; column < table.columns; column++) {
      var slot = cells[column];
      values.push(slot && slot.origin ? valueFor(slot.cell) : "");
    }
    return values;
  }

  function sections() {
    if (!current) return [];
    var output = [];
    current.tables.forEach(function (table) {
      var rows = selectedRows(table);
      if (!rows.length) return;
      output.push([rowValues(table, Number(current.headerRows[table.id] || 0))].concat(rows.map(function (row) {
        return rowValues(table, row);
      })));
    });
    return output;
  }

  function csv() {
    function field(value) { return '"' + String(value == null ? "" : value).replace(/"/g, '""') + '"'; }
    return "\uFEFF" + sections().map(function (section) {
      return section.map(function (row) { return row.map(field).join(","); }).join("\r\n");
    }).join("\r\n\r\n");
  }

  function tabs() {
    return sections().map(function (section) {
      return section.map(function (row) {
        return row.map(function (value) { return String(value == null ? "" : value).replace(/\t/g, " "); }).join("\t");
      }).join("\n");
    }).join("\n\n");
  }

  function download() {
    var url = URL.createObjectURL(new Blob([csv()], { type: "text/csv;charset=utf-8" }));
    var link = document.createElement("a");
    link.href = url;
    link.download = (current.sourceName || "vision-table").replace(/\.[^.]+$/, "") + "-reviewed.csv";
    link.click();
    setTimeout(function () { URL.revokeObjectURL(url); }, 0);
  }

  function copy() {
    var text = tabs();
    if (!text) return Promise.reject(new Error("empty"));
    if (navigator.clipboard && navigator.clipboard.writeText) return navigator.clipboard.writeText(text);
    var area = document.createElement("textarea");
    area.value = text; area.setAttribute("readonly", "true"); area.style.position = "fixed"; area.style.opacity = "0";
    document.body.appendChild(area); area.select(); document.execCommand("copy"); area.remove();
    return Promise.resolve();
  }

  function snapshot() {
    return clone({ tables: current.tables, edits: current.edits, selectedRows: current.selectedRows,
      selectedCell: current.selectedCell, headerRows: current.headerRows });
  }

  function remember() {
    current.history.push(snapshot());
    if (current.history.length > LIMIT) current.history.shift();
  }

  function restore(value) {
    current.tables = value.tables || current.tables; current.edits = value.edits || {};
    current.selectedRows = value.selectedRows || {}; current.selectedCell = value.selectedCell || null;
    current.headerRows = value.headerRows || {}; save();
  }

  function undo() {
    if (!current || !current.history.length) return false;
    restore(current.history.pop());
    return true;
  }

  function selectedCell() {
    if (!current || !current.selectedCell) return null;
    var table = current.tables.filter(function (item) { return item.id === current.selectedCell.tableId; })[0];
    var cell = table && table.cells.filter(function (item) { return item.key === current.selectedCell.key; })[0];
    return table && cell ? { table: table, cell: cell } : null;
  }

  function selectCell(tableId, row, column, key) {
    if (current) current.selectedCell = { tableId: tableId, row: row, column: column, key: key };
  }

  function edit(cell, value) {
    if (!current || !cell || (value === cell.text && !has(current.edits, cell.key))) return false;
    remember(); current.edits[cell.key] = String(value); save(); return true;
  }

  function operate(action) {
    var chosen = selectedCell();
    if (!chosen) return false;
    var table = chosen.table;
    var cell = chosen.cell;
    if (action === "header") {
      remember(); current.headerRows[table.id] = cell.row;
    } else if (action === "merge") {
      var right = table.cells.filter(function (item) {
        return !item.hidden && item.row === cell.row && item.column === cell.column + cell.columnSpan;
      })[0];
      if (!right) return false;
      remember();
      var leftValue = valueFor(cell); var rightValue = valueFor(right);
      current.edits[cell.key] = leftValue && rightValue ? leftValue + " " + rightValue : leftValue || rightValue;
      cell.columnSpan += right.columnSpan; right.hidden = true;
    } else if (action === "split") {
      if (cell.columnSpan === 1 && cell.rowSpan === 1) return false;
      remember();
      var rowSpan = cell.rowSpan; var columnSpan = cell.columnSpan;
      cell.rowSpan = 1; cell.columnSpan = 1;
      for (var row = cell.row; row < cell.row + rowSpan; row++) {
        for (var column = cell.column; column < cell.column + columnSpan; column++) {
          if (row === cell.row && column === cell.column) continue;
          if (!table.cells.some(function (item) { return !item.hidden && item.row === row && item.column === column; })) {
            table.cells.push({ key: [table.id, row, column].join("/"), row: row, column: column,
              rowSpan: 1, columnSpan: 1, text: "", bbox: null, inferred: true, hidden: false });
          }
        }
      }
      table.rows = Math.max(table.rows, cell.row + rowSpan); table.columns = Math.max(table.columns, cell.column + columnSpan);
    } else return false;
    save(); return true;
  }

  function selectRow(tableId, row, checked) {
    if (!current) return;
    remember(); current.selectedRows[rowKey(tableId, row)] = Boolean(checked); save();
  }

  global.GBVisionTableReviewCore = {
    t: t, esc: esc, open: open, close: close, state: state, layoutFrom: layoutFrom,
    originalText: originalText, tablesFrom: tablesFrom, grid: grid, valueFor: valueFor,
    rowKey: rowKey, selectedCount: selectedCount, selectedRows: selectedRows, download: download,
    copy: copy, undo: undo, selectCell: selectCell, edit: edit, operate: operate, selectRow: selectRow,
  };
})(window);
