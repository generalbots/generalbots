/* #3998 — table review grid and selected-row actions. */
(function (global) {
  "use strict";

  var C = global.GBVisionTableReviewCore;
  var host = null;
  var callbacks = {};

  function updateButtons() {
    if (!host) return;
    var count = C.selectedCount();
    var state = C.state();
    var undo = host.querySelector("[data-action='undo']");
    if (undo) undo.disabled = !state.history.length;
    host.querySelectorAll("[data-action='copy'], [data-action='export']").forEach(function (button) {
      button.disabled = count === 0;
    });
    var counter = host.querySelector("[data-selected-count]");
    if (counter) counter.textContent = C.t("vision-table-selected-count", "{count} data row(s) selected", { count: count });
  }

  function focusCell(table, row, column, key) {
    C.selectCell(table.id, row, column, key);
    if (callbacks.focus) callbacks.focus(table, row, column);
    if (!host) return;
    host.querySelectorAll(".vision-table-cell.is-focused").forEach(function (node) {
      node.classList.remove("is-focused");
    });
    host.querySelectorAll(".vision-table-cell").forEach(function (node) {
      if (node.dataset.cellKey === key) node.classList.add("is-focused");
    });
  }

  function cellNode(table, cell) {
    var state = C.state();
    var tag = cell.row === Number(state.headerRows[table.id] || 0) ? "th" : "td";
    var node = document.createElement(tag);
    node.className = "vision-table-cell" + (cell.inferred ? " is-inferred" : "");
    if (cell.rowSpan > 1) node.rowSpan = cell.rowSpan;
    if (cell.columnSpan > 1) node.colSpan = cell.columnSpan;
    node.dataset.cellKey = cell.key;
    node.setAttribute("data-source-state", cell.bbox ? "measured" : "inferred");
    var input = document.createElement("textarea");
    input.value = C.valueFor(cell);
    input.rows = 1;
    input.className = "vision-table-input";
    input.setAttribute("aria-rowindex", String(cell.row + 1));
    input.setAttribute("aria-colindex", String(cell.column + 1));
    input.setAttribute("aria-label", C.t("vision-table-cell-label", "Row {row}, column {column}", {
      row: cell.row + 1, column: cell.column + 1,
    }));
    input.addEventListener("focus", function () { focusCell(table, cell.row, cell.column, cell.key); });
    input.addEventListener("change", function () { C.edit(cell, input.value); updateButtons(); });
    node.appendChild(input);
    return node;
  }

  function tableNode(table) {
    var state = C.state();
    var section = document.createElement("section");
    section.className = "vision-reviewed-table";
    var heading = document.createElement("h4");
    heading.textContent = C.t("vision-table-title", "Page {page}, table {table}", {
      page: table.page, table: table.block + 1,
    });
    section.appendChild(heading);
    var wrap = document.createElement("div");
    wrap.className = "vision-table-scroll";
    var matrix = C.grid(table);
    var html = ["<table class=\"vision-reviewed-grid\"><tbody>"];
    for (var row = 0; row < table.rows; row++) {
      var rowKey = C.rowKey(table.id, row);
      var isHeader = row === Number(state.headerRows[table.id] || 0);
      html.push("<tr data-row-key=\"" + C.esc(rowKey) + "\" class=\"" +
        (isHeader ? "is-header-row " : "") + (state.selectedRows[rowKey] ? "is-row-selected" : "") + "\">");
      html.push("<th class=\"vision-row-select\"><input type=\"checkbox\" data-row-select=\"" + C.esc(rowKey) +
        "\" aria-label=\"" + C.esc(C.t("vision-table-select-row", "Select row {row}", { row: row + 1 })) +
        "\"" + (isHeader ? " disabled" : (state.selectedRows[rowKey] ? " checked" : "")) + "></th>");
      for (var column = 0; column < table.columns; column++) {
        var slot = matrix[row] && matrix[row][column];
        if (slot && slot.origin) {
          html.push("<td class=\"vision-table-mount\" data-mount-key=\"" + C.esc(slot.cell.key) + "\"></td>");
        } else if (!slot) {
          html.push("<td class=\"vision-table-cell is-inferred\"><textarea rows=\"1\" class=\"vision-table-input\" aria-rowindex=\"" +
            (row + 1) + "\" aria-colindex=\"" + (column + 1) + "\" data-empty-cell=\"" + C.esc([table.id, row, column].join("/")) +
            "\" aria-label=\"" + C.esc(C.t("vision-table-cell-label", "Row {row}, column {column}", {
              row: row + 1, column: column + 1,
            })) + "\"></textarea></td>");
        }
      }
      html.push("</tr>");
    }
    html.push("</tbody></table>");
    wrap.innerHTML = html.join("");
    var tableElement = wrap.firstElementChild;
    tableElement.querySelectorAll("[data-mount-key]").forEach(function (mount) {
      var cell = table.cells.filter(function (item) { return item.key === mount.dataset.mountKey; })[0];
      if (cell) mount.replaceWith(cellNode(table, cell));
    });
    tableElement.querySelectorAll("[data-row-select]").forEach(function (checkbox) {
      checkbox.addEventListener("change", function () {
        var parts = checkbox.dataset.rowSelect.split(":");
        C.selectRow(parts.slice(0, -1).join(":"), Number(parts[parts.length - 1]), checkbox.checked);
        checkbox.closest("tr").classList.toggle("is-row-selected", checkbox.checked);
        updateButtons();
      });
    });
    tableElement.querySelectorAll("[data-empty-cell]").forEach(function (input) {
      input.addEventListener("focus", function () {
        var parts = input.dataset.emptyCell.split("/");
        focusCell(table, Number(parts[parts.length - 2]), Number(parts[parts.length - 1]), input.dataset.emptyCell);
      });
      input.addEventListener("change", function () {
        var state = C.state();
        var cell = { key: input.dataset.emptyCell, text: hasOwn(state.edits, input.dataset.emptyCell) ? state.edits[input.dataset.emptyCell] : "" };
        C.edit(cell, input.value);
        updateButtons();
      });
    });
    section.appendChild(wrap);
    if (table.cells.some(function (cell) { return cell.inferred; })) {
      var note = document.createElement("p");
      note.className = "vision-table-inferred-note";
      note.textContent = C.t("vision-table-inferred", "Some cell boundaries were inferred; review them before export.");
      section.appendChild(note);
    }
    return section;
  }

  function hasOwn(object, key) { return Object.prototype.hasOwnProperty.call(object || {}, key); }

  function render() {
    if (!host || !C.state()) return;
    var state = C.state();
    host.textContent = "";
    var toolbar = document.createElement("div");
    toolbar.className = "vision-table-toolbar";
    toolbar.innerHTML = '<div class="vision-table-toolbar-main"><span class="vision-table-local-note" role="status" aria-live="polite">' +
      C.esc(C.t("vision-table-local-note", "Edits and selections stay in this browser until you export.")) +
      '</span><span data-selected-count></span></div><div class="vision-table-actions">' +
      '<button type="button" class="btn btn-sm" data-action="undo">' + C.esc(C.t("vision-table-undo", "Undo")) + "</button>" +
      '<button type="button" class="btn btn-sm" data-action="split">' + C.esc(C.t("vision-table-split", "Split cell")) + "</button>" +
      '<button type="button" class="btn btn-sm" data-action="merge">' + C.esc(C.t("vision-table-merge", "Merge right")) + "</button>" +
      '<button type="button" class="btn btn-sm" data-action="header">' + C.esc(C.t("vision-table-header", "Use row as header")) + "</button>" +
      '<button type="button" class="btn btn-sm" data-action="copy" disabled>' + C.esc(C.t("vision-table-copy", "Copy selected")) + "</button>" +
      '<button type="button" class="btn btn-sm btn-primary" data-action="export" disabled>' + C.esc(C.t("vision-table-export", "Export selected rows")) + "</button></div>";
    host.appendChild(toolbar);
    var views = document.createElement("div");
    views.className = "vision-table-mobile-views";
    views.innerHTML = '<button type="button" class="btn btn-sm" data-review-view="grid" aria-pressed="true">' +
      C.esc(C.t("vision-table-view-grid", "Grid")) + '</button><button type="button" class="btn btn-sm" data-review-view="source" aria-pressed="false">' +
      C.esc(C.t("vision-table-view-source", "Source")) + "</button>";
    host.appendChild(views);
    state.tables.forEach(function (table) { host.appendChild(tableNode(table)); });
    if (state.originalText) {
      var details = document.createElement("details");
      details.className = "vision-table-original";
      details.innerHTML = "<summary>" + C.esc(C.t("vision-table-original", "Original extraction")) + "</summary><pre>" +
        C.esc(state.originalText) + "</pre>";
      host.appendChild(details);
    }
    host.querySelectorAll("[data-action]").forEach(function (button) {
      button.addEventListener("click", function () {
        var action = button.dataset.action;
        if (action === "undo") { C.undo(); render(); return; }
        if (action === "copy") {
          C.copy().then(function () { if (callbacks.status) callbacks.status(C.t("vision-table-copied", "Selected rows copied.")); })
            .catch(function () { if (callbacks.status) callbacks.status(C.t("vision-table-copy-failed", "Could not copy selected rows.")); });
          return;
        }
        if (action === "export") {
          if (!C.selectedCount()) return;
          C.download();
          if (callbacks.status) callbacks.status(C.t("vision-table-exported", "Selected rows exported as UTF-8 CSV."));
          return;
        }
        if (C.operate(action)) {
          render();
          if (callbacks.status) callbacks.status(C.t("vision-table-updated", "Table review updated."));
        }
      });
    });
    host.querySelectorAll("[data-review-view]").forEach(function (button) {
      button.addEventListener("click", function () {
        host.querySelectorAll("[data-review-view]").forEach(function (item) {
          item.setAttribute("aria-pressed", item === button ? "true" : "false");
        });
        if (callbacks.view) callbacks.view(button.dataset.reviewView);
      });
    });
    updateButtons();
  }

  function fallback(target, value) {
    target.textContent = "";
    var box = document.createElement("div");
    box.className = "vision-table-fallback";
    box.setAttribute("role", "status");
    box.innerHTML = "<h4>" + C.esc(C.t("vision-table-no-table", "No structured table was returned")) + "</h4><p>" +
      C.esc(C.t("vision-table-text-fallback", "The original text is preserved below; export is unavailable until a table is detected.")) +
      "</p><pre>" + C.esc(C.originalText(value) || value && (value.text || value.searchable_text) || "") + "</pre>";
    target.appendChild(box);
  }

  function mount(target, options) {
    if (!C.state()) return false;
    host = target;
    callbacks = options || {};
    render();
    return true;
  }

  global.GBVisionTableReview = {
    open: C.open, close: function () { C.close(); host = null; }, mount: mount,
    renderFallback: fallback, originalText: C.originalText,
    hasReview: function () { return Boolean(C.state()); }, selectedCount: C.selectedCount,
  };
})(window);
