"use strict";

// Bind the assistant to the workbook, worksheet and range captured at open.
// Recheck the visible cells on submit and review changes before sending.
(function () {
  var MAX_CELLS = 500;
  var MODAL_PATH = "/suite/sheet/modals/ai";
  var REQUEST_PATH = "/api/sheet/ai";
  var pending = Object.create(null);

  function label(key, fallback) {
    var translated = "";
    try {
      if (typeof window._t === "function") translated = window._t(key, fallback);
      else if (typeof window.gbT === "function") translated = window.gbT(key, fallback);
    } catch (error) {
      window.gbLogError ? window.gbLogError(error, "sheet ai i18n") : console.error(error);
    }
    return translated && translated !== key ? translated : fallback;
  }

  function staleMessage() {
    return label(
      "sheet-ai-stale-workbook",
      "This AI request belongs to another workbook. Close and reopen the assistant."
    );
  }

  function colName(index) {
    var n = Number(index);
    var name = "";
    if (!isFinite(n) || n < 0) return "A";
    n += 1;
    while (n > 0) {
      var remainder = (n - 1) % 26;
      name = String.fromCharCode(65 + remainder) + name;
      n = Math.floor((n - 1) / 26);
    }
    return name;
  }

  function ownerBody(node) {
    var current = node;
    while (current && current.nodeType === 1) {
      if (current.matches && current.matches("[data-window-id]")) return current;
      if (current.id && String(current.id).indexOf("window-body-") === 0) return current;
      current = current.parentNode;
    }
    return null;
  }

  function windowIdFor(node) {
    var body = ownerBody(node);
    if (!body) return "";
    if (body.dataset && body.dataset.windowId) return String(body.dataset.windowId);
    return String(body.id || "").replace("window-body-", "");
  }

  function instanceFor(node) {
    var winId = windowIdFor(node);
    var instances = window.__SHEET_INSTANCES__;
    if (winId && instances && instances[winId]) return instances[winId];
    var defaults = window.SheetDefaults || {};
    try {
      if (typeof defaults.getActiveSheetInstance === "function") {
        return defaults.getActiveSheetInstance();
      }
    } catch (error) {
      window.gbLogError ? window.gbLogError(error, "sheet ai instance") : console.error(error);
    }
    return null;
  }

  function workbook(inst) {
    return (inst && inst.loadedSheet) || window.__LOADED_SHEET || null;
  }

  function workbookId(inst) {
    var sheet = workbook(inst);
    var id = (inst && ((inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId)) ||
      (sheet && sheet.id) || window.__SHEET_INITIAL_ID || "";
    id = String(id).trim();
    return id === "loading" ? "" : id;
  }

  function worksheetIndex(inst, node) {
    if (inst && typeof inst.worksheetIndex === "number" && isFinite(inst.worksheetIndex)) {
      return Math.max(0, Math.floor(inst.worksheetIndex));
    }
    var defaults = window.SheetDefaults || {};
    if (typeof defaults.WORKSHEET_INDEX === "number" && isFinite(defaults.WORKSHEET_INDEX)) {
      return Math.max(0, Math.floor(defaults.WORKSHEET_INDEX));
    }
    if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") {
      var coreIndex = Number(window.SheetCore.wsIndex());
      if (isFinite(coreIndex) && coreIndex >= 0) return Math.floor(coreIndex);
    }
    var body = ownerBody(node);
    var tabs = body && body.querySelector ? body.querySelector("#worksheet-tabs") : null;
    if (tabs && tabs.dataset && tabs.dataset.activeIndex !== undefined) {
      var tabIndex = parseInt(tabs.dataset.activeIndex, 10);
      if (isFinite(tabIndex) && tabIndex >= 0) return tabIndex;
    }
    return 0;
  }

  function worksheetAt(sheet, index) {
    return sheet && sheet.worksheets ? sheet.worksheets[index] || null : null;
  }

  function worksheetIdentity(worksheet, index) {
    if (worksheet) {
      var id = worksheet.id != null ? worksheet.id
        : (worksheet.sheet_id != null ? worksheet.sheet_id : worksheet.worksheet_id);
      if (id != null && String(id).trim() !== "") return String(id);
    }
    return String(index);
  }

  function coord(value) {
    if (value == null || value === "") return null;
    var n = Number(value);
    return Number.isSafeInteger(n) && n >= 0 ? n : null;
  }

  function sensibleSelection(value) {
    if (!value) return null;
    var startRow = coord(value.startRow);
    var startCol = coord(value.startCol);
    var endRow = coord(value.endRow);
    var endCol = coord(value.endCol);
    if (startRow === null || startCol === null || endRow === null || endCol === null) return null;
    return {
      startRow: Math.min(startRow, endRow),
      startCol: Math.min(startCol, endCol),
      endRow: Math.max(startRow, endRow),
      endCol: Math.max(startCol, endCol),
    };
  }

  function selectionBounds(inst) {
    var grid = (inst && inst.grid) || window.SheetVirtualGrid;
    var core = window.SheetCore;
    var selection = null;
    try {
      if ((!core || !core.getGrid || core.getGrid() === grid) &&
          window.SheetAdvanced && typeof window.SheetAdvanced.getSelection === "function") {
        selection = window.SheetAdvanced.getSelection();
      }
    } catch (error) {
      window.gbLogError ? window.gbLogError(error, "sheet ai selection") : console.error(error);
    }
    var bounds = sensibleSelection(selection);
    if (bounds) return bounds;
    var row = grid ? coord(grid.selectedRow) : null;
    var col = grid ? coord(grid.selectedCol) : null;
    if (row === null || col === null) return null;
    return { startRow: row, startCol: col, endRow: row, endCol: col };
  }

  function rangeText(bounds) {
    var first = colName(bounds.startCol) + (bounds.startRow + 1);
    var last = colName(bounds.endCol) + (bounds.endRow + 1);
    return first === last ? first : first + ":" + last;
  }

  function cellData(grid, sheet, row, col) {
    var key = row + "," + col;
    var data = null;
    if (grid && grid.cells && typeof grid.cells.get === "function") {
      data = grid.cells.get(key) || null;
    }
    if (!data && sheet && sheet.data) data = sheet.data[key] || sheet.data[colName(col) + (row + 1)] || null;
    if (!data) return null;
    var value = data.value != null ? data.value : (data.v != null ? data.v : "");
    var formula = data.formula != null ? data.formula : (data.f != null ? data.f : "");
    return { value: String(value), formula: String(formula) };
  }

  function cellEntry(inst, sheet, row, col) {
    var grid = (inst && inst.grid) || window.SheetVirtualGrid;
    var data = cellData(grid, sheet, row, col) || { value: "", formula: "" };
    var entry = {
      address: colName(col) + (row + 1),
      row: row,
      col: col,
      value: data.value,
    };
    if (data.formula) entry.formula = data.formula;
    return entry;
  }

  function buildSelection(inst, sheetId, index, worksheet, bounds) {
    if (!worksheet || !bounds) return null;
    var hiddenRows = new Set(worksheet.hidden_rows || []);
    var hiddenCols = new Set(worksheet.hidden_columns || []);
    var filters = Object.keys(worksheet.filters || {}).map(Number);
    var match = window.SheetFilter && window.SheetFilter.matchesFilter;
    var grid = (inst && inst.grid) || window.SheetVirtualGrid;
    var cells = [];
    var scanned = 0;
    var total = (bounds.endRow - bounds.startRow + 1) * (bounds.endCol - bounds.startCol + 1);
    for (var row = bounds.startRow; row <= bounds.endRow && scanned < MAX_CELLS; row += 1) {
      var visible = !hiddenRows.has(row) && filters.every(function (col) {
        var filterCell = cellData(grid, worksheet, row, col);
        // A filter with unavailable input cannot establish that the row is visible.
        return match && filterCell && match(filterCell.value, worksheet.filters[col]);
      });
      for (var col = bounds.startCol; col <= bounds.endCol && scanned < MAX_CELLS; col += 1) {
        scanned += 1;
        if (visible && !hiddenCols.has(col)) cells.push(cellEntry(inst, worksheet, row, col));
      }
    }
    var active = cells.find(function (entry) {
      return grid && entry.row === grid.selectedRow && entry.col === grid.selectedCol;
    });
    return {
      sheet_id: sheetId,
      worksheet_index: index,
      worksheet_id: worksheetIdentity(worksheet, index),
      worksheet_name: worksheet.name || "",
      range: rangeText(bounds),
      startRow: bounds.startRow,
      startCol: bounds.startCol,
      endRow: bounds.endRow,
      endCol: bounds.endCol,
      addresses: cells.map(function (entry) { return entry.address; }),
      cells: cells,
      active_cell: active ? { address: active.address } : null,
      truncated: total > MAX_CELLS,
    };
  }

  function capture(node) {
    var inst = instanceFor(node);
    var sheet = workbook(inst);
    var index = worksheetIndex(inst, node);
    var worksheet = worksheetAt(sheet, index);
    var sheetId = workbookId(inst);
    var bounds = selectionBounds(inst);
    return {
      sheetId: sheetId,
      worksheetIndex: index,
      worksheetId: worksheetIdentity(worksheet, index),
      worksheetName: worksheet ? worksheet.name : "",
      selection: buildSelection(inst, sheetId, index, worksheet, bounds),
    };
  }

  function refresh(snapshot, node) {
    var inst = instanceFor(node);
    var sheet = workbook(inst);
    var index = worksheetIndex(inst, node);
    var worksheet = worksheetAt(sheet, index);
    return buildSelection(inst, snapshot.sheetId, index, worksheet, sensibleSelection(snapshot.selection));
  }

  function staleReason(snapshot, node) {
    if (!snapshot) return "";
    var inst = instanceFor(node);
    var sheet = workbook(inst);
    var liveId = workbookId(inst);
    if (String(liveId) !== String(snapshot.sheetId)) return staleMessage();
    // #3841 — switching tabs in the same workbook invalidates the snapshot
    // too: the captured range and formula belong to the worksheet that was
    // active when the dialog opened, not the one showing now.
    if (snapshot.worksheetIndex != null &&
        worksheetIndex(inst, node) !== Number(snapshot.worksheetIndex)) {
      return staleMessage();
    }
    var worksheet = worksheetAt(sheet, snapshot.worksheetIndex);
    if (!worksheet) return staleMessage();
    if (snapshot.worksheetId && worksheetIdentity(worksheet, snapshot.worksheetIndex) !== snapshot.worksheetId) {
      return staleMessage();
    }
    if (snapshot.worksheetName && worksheet.name && worksheet.name !== snapshot.worksheetName) {
      return staleMessage();
    }
    return "";
  }

  function rangeLine(panel, snapshot) {
    if (!panel || !panel.querySelector || !snapshot.selection) return;
    var line = panel.querySelector("[data-sheet-ai-range]");
    if (!line) {
      line = document.createElement("div");
      line.className = "ss-ai-range";
      line.style.cssText = "color:var(--id-muted);font-size:var(--id-text-xs);margin-block-end:var(--id-space-2);overflow-wrap:anywhere;";
      var form = panel.querySelector("form");
      var first = form && form.parentNode === panel ? form : null;
      if (first) panel.insertBefore(line, first);
      else panel.appendChild(line);
    }
    var text = [snapshot.worksheetName, snapshot.selection.range].filter(Boolean).join(" \u00b7 ");
    line.textContent = text;
    line.setAttribute("data-sheet-ai-range", snapshot.selection.range);
  }

  function review(form, selection) {
    var details = form.querySelector("[data-sheet-ai-review]");
    if (!details) {
      details = document.createElement("details");
      details.setAttribute("data-sheet-ai-review", "");
      details.open = true;
      var title = document.createElement("summary");
      title.textContent = label("sheet-ai-reviewed-cells", "Cell data included in this request");
      details.appendChild(title);
      var contents = document.createElement("pre");
      contents.style.cssText = "white-space:pre-wrap;overflow-wrap:anywhere;max-block-size:12rem;overflow:auto;";
      details.appendChild(contents);
      form.insertBefore(details, form.firstChild);
    }
    details.querySelector("pre").textContent = (selection ? selection.cells : []).map(function (entry) {
      return entry.address + ": " + JSON.stringify(entry.value) +
        (entry.formula ? " (" + JSON.stringify(entry.formula) + ")" : "");
    }).join("\n") || label("sheet-ai-no-cells", "No cell data is included.");
    return details;
  }

  function bind(form, snapshot) {
    if (!form || !snapshot) return;
    form.__sheetAiSnapshot = snapshot;
    form.setAttribute("data-sheet-ai-sheet-id", snapshot.sheetId);
    var panel = form.closest ? form.closest("#ai-panel") : null;
    rangeLine(panel || form.parentNode, snapshot);
    review(form, snapshot.selection);
  }

  function remember(node, snapshot) {
    pending[windowIdFor(node) || "active"] = snapshot;
  }

  function formFrom(node) {
    return node && (node.tagName === "FORM" ? node : node.closest && node.closest("form"));
  }

  function pathOf(detail) {
    if (!detail) return "";
    if (typeof detail.path === "string" && detail.path) return detail.path;
    if (detail.pathInfo && detail.pathInfo.requestPath) return detail.pathInfo.requestPath;
    return "";
  }

  function showStale(form, message) {
    var panel = form.closest && form.closest("#ai-panel");
    var target = panel && panel.querySelector ? panel.querySelector("#ai-response") : null;
    if (!target && panel && panel.querySelector) {
      target = panel.querySelector("[role='status']");
    }
    if (!target) return;
    target.setAttribute("role", "alert");
    target.setAttribute("aria-live", "assertive");
    target.setAttribute("data-state", "error");
    target.textContent = message;
  }

  function onBeforeRequest(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== MODAL_PATH) return;
    var elt = detail.elt || detail.target;
    var snapshot = capture(elt);
    remember(elt, snapshot);
  }

  function findAiForm(node) {
    if (!node) return null;
    if (node.tagName === "FORM") return node;
    if (node.querySelector) {
      var form = node.querySelector("#ai-panel form") || node.querySelector("form[hx-post='/api/sheet/ai']");
      if (form) return form;
    }
    return node.closest ? node.closest("#ai-panel form") : null;
  }

  function onAfterSwap(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== MODAL_PATH) return;
    var target = detail.target || detail.elt;
    var form = findAiForm(target);
    if (!form || form.__sheetAiSnapshot) return;
    var winId = windowIdFor(form) || "active";
    var snapshot = pending[winId] || capture(form);
    bind(form, snapshot);
  }

  function onModalClick(event) {
    var target = event && event.target;
    if (!target || !target.closest) return;
    var card = target.closest("[data-sheet-action='ai']");
    if (!card) return;
    remember(card, capture(card));
  }

  function onConfigRequest(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== REQUEST_PATH) return;
    var form = formFrom(detail.elt);
    if (!form) return;
    var winId = windowIdFor(form) || "active";
    var snapshot = form.__sheetAiSnapshot || pending[winId];
    if (!form.__sheetAiSnapshot) {
      event.preventDefault();
      if (!snapshot || staleReason(snapshot, form)) {
        showStale(form, staleMessage());
        return;
      }
      bind(form, snapshot);
      showStale(form, label("sheet-ai-review-cells", "Review the cell data and submit again."));
      return;
    }
    var stale = staleReason(snapshot, form);
    if (stale) {
      event.preventDefault();
      showStale(form, stale);
      return;
    }
    var selection = refresh(snapshot, form);
    if (JSON.stringify(selection) !== JSON.stringify(snapshot.selection)) {
      event.preventDefault();
      snapshot.selection = selection;
      review(form, selection).open = true;
      showStale(form, label("sheet-ai-review-cells", "Review the cell data and submit again."));
      return;
    }
    var parameters = detail.parameters || {};
    parameters.id = snapshot.sheetId;
    parameters.sheet_id = snapshot.sheetId;
    parameters.worksheet_id = snapshot.worksheetId || String(snapshot.worksheetIndex);
    parameters.worksheet_index = snapshot.worksheetIndex;
    parameters.worksheet_name = snapshot.worksheetName;
    parameters.selection = selection;
    parameters.active_cell = selection && selection.active_cell;
    delete pending[winId];
  }

  document.addEventListener("click", onModalClick, true);
  document.addEventListener("htmx:beforeRequest", onBeforeRequest);
  document.addEventListener("htmx:afterSwap", onAfterSwap);
  document.addEventListener("htmx:configRequest", onConfigRequest);

  window.SheetAI = {
    capture: capture,
    bind: bind,
    refresh: refresh,
    staleReason: staleReason,
    pending: pending,
    maxCells: MAX_CELLS,
  };
})();
