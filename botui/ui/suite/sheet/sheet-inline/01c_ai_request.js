"use strict";

/*
 * #3841 — the Sheets AI dialog was rendered server-side with only the live
 * `id`, so the request lost the workbook identity and never carried the cells
 * the user selected. Bind the assistant to the workbook, worksheet and range
 * that were open when the dialog appeared, refresh the cell values at submit
 * (unsaved edits included) and refuse the dialog after a workbook switch.
 */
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
    var n = Number(value);
    return isFinite(n) ? Math.max(0, Math.floor(n)) : null;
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
    var selection = null;
    try {
      if (window.SheetAdvanced && typeof window.SheetAdvanced.getSelection === "function") {
        selection = window.SheetAdvanced.getSelection();
      }
    } catch (error) {
      window.gbLogError ? window.gbLogError(error, "sheet ai selection") : console.error(error);
    }
    var bounds = sensibleSelection(selection);
    if (bounds) return bounds;
    var grid = (inst && inst.grid) || window.SheetVirtualGrid;
    var row = grid ? coord(grid.selectedRow) : null;
    var col = grid ? coord(grid.selectedCol) : null;
    if (row === null || col === null) return { startRow: 0, startCol: 0, endRow: 0, endCol: 0 };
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
    if (!data && sheet && sheet.data) data = sheet.data[key] || null;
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

  function activePosition(inst, bounds) {
    var grid = (inst && inst.grid) || window.SheetVirtualGrid;
    var row = grid ? coord(grid.selectedRow) : null;
    var col = grid ? coord(grid.selectedCol) : null;
    if (row === null || col === null || row < bounds.startRow || row > bounds.endRow ||
        col < bounds.startCol || col > bounds.endCol) {
      return { row: bounds.startRow, col: bounds.startCol };
    }
    return { row: row, col: col };
  }

  function buildSelection(inst, sheet, bounds, sheetId, index, worksheet) {
    var worksheetName = worksheet && worksheet.name ? worksheet.name : "";
    var worksheetId = worksheetIdentity(worksheet, index);
    var cells = [];
    var addresses = [];
    var total = (bounds.endRow - bounds.startRow + 1) * (bounds.endCol - bounds.startCol + 1);
    var emitted = 0;
    for (var row = bounds.startRow; row <= bounds.endRow && emitted < MAX_CELLS; row += 1) {
      for (var col = bounds.startCol; col <= bounds.endCol && emitted < MAX_CELLS; col += 1) {
        var entry = cellEntry(inst, sheet, row, col);
        cells.push(entry);
        addresses.push(entry.address);
        emitted += 1;
      }
    }
    var active = activePosition(inst, bounds);
    var activeEntry = cellEntry(inst, sheet, active.row, active.col);
    return {
      sheet_id: sheetId,
      worksheet_index: index,
      worksheet_id: worksheetId,
      worksheet_name: worksheetName,
      range: rangeText(bounds),
      start_row: bounds.startRow,
      start_col: bounds.startCol,
      end_row: bounds.endRow,
      end_col: bounds.endCol,
      startRow: bounds.startRow,
      startCol: bounds.startCol,
      endRow: bounds.endRow,
      endCol: bounds.endCol,
      addresses: addresses,
      cells: cells,
      active_cell: activeEntry,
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
      selection: buildSelection(inst, worksheet, bounds, sheetId, index, worksheet),
    };
  }

  function refresh(snapshot, node) {
    var inst = instanceFor(node);
    var sheet = workbook(inst);
    var index = worksheetIndex(inst, node);
    var worksheet = worksheetAt(sheet, index);
    var bounds = sensibleSelection(snapshot.selection);
    if (!bounds) return null;
    return buildSelection(inst, worksheet, bounds, snapshot.sheetId, index, worksheet);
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
    if (!panel || !panel.querySelector) return;
    var line = panel.querySelector("[data-sheet-ai-range]");
    if (!line) {
      line = document.createElement("div");
      line.setAttribute("data-sheet-ai-range", snapshot.selection.range);
      line.className = "ss-ai-range";
      line.style.cssText = "color:var(--sheet-muted, #94a3b8);font-size:var(--id-text-xs);margin-bottom:8px;overflow-wrap:anywhere;";
      var form = panel.querySelector("form");
      var first = form && form.parentNode === panel ? form : null;
      if (first) panel.insertBefore(line, first);
      else panel.appendChild(line);
    }
    var text = [snapshot.worksheetName, snapshot.selection.range].filter(Boolean).join(" \u00b7 ");
    line.textContent = text;
    line.setAttribute("data-sheet-ai-range", snapshot.selection.range);
  }

  function bind(form, snapshot) {
    if (!form || !snapshot) return;
    form.__sheetAiSnapshot = snapshot;
    form.setAttribute("data-sheet-ai-sheet-id", snapshot.sheetId);
    var panel = form.closest ? form.closest("#ai-panel") : null;
    rangeLine(panel || form.parentNode, snapshot);
  }

  function remember(node, snapshot) {
    var winId = windowIdFor(node) || "active";
    if (snapshot) pending[winId] = snapshot;
    return winId;
  }

  function formFrom(node) {
    if (!node) return null;
    if (node.tagName === "FORM") return node;
    return node.closest ? node.closest("form") : null;
  }

  function pathOf(detail) {
    if (!detail) return "";
    if (typeof detail.path === "string" && detail.path) return detail.path;
    if (detail.pathInfo && detail.pathInfo.requestPath) return detail.pathInfo.requestPath;
    return "";
  }

  function showStale(form, message) {
    var panel = form && form.closest ? form.closest("#ai-panel") : null;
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
    if (!snapshot.sheetId && !snapshot.worksheetName) return;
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
    if (!form) form = findAiForm(document.getElementById("ai-panel"));
    if (!form) return;
    var winId = windowIdFor(form) || "active";
    var snapshot = pending[winId] || capture(form);
    if (snapshot) bind(form, snapshot);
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
    var snapshot = form.__sheetAiSnapshot || pending[winId] || capture(form);
    if (!snapshot) return;
    var stale = staleReason(snapshot, form);
    if (stale) {
      if (event.preventDefault) event.preventDefault();
      showStale(form, stale);
      return;
    }
    var selection = refresh(snapshot, form) || snapshot.selection;
    // Keep the dialog bound to the range actually submitted: the answer may
    // arrive after the user moves the selection again.
    snapshot.selection = selection;
    form.__sheetAiSnapshot = snapshot;
    var parameters = detail.parameters || {};
    parameters.id = snapshot.sheetId;
    parameters.sheet_id = snapshot.sheetId;
    parameters.worksheet_id = snapshot.worksheetId || String(snapshot.worksheetIndex);
    parameters.worksheet_index = snapshot.worksheetIndex;
    parameters.worksheet_name = snapshot.worksheetName;
    parameters.selection = selection;
    parameters.active_cell = selection.active_cell;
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
    /* #3841 — the range picker (01f_ai_range.js) reuses the same bounds,
       A1 label and window resolution instead of growing a second copy. */
    sensible: sensibleSelection,
    rangeText: rangeText,
    windowIdFor: windowIdFor,
  };
})();
