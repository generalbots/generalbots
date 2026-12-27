"use strict";
/*
 * #4215 — pivot dialog shell, field list and layout renderers. Kept as the
 * shared UI helper for the controller and preview renderer.
 */
(function () {
  var F = window.SheetPivotFields;
  var M = window.SheetPivotModel;
  function label(key, fallback, params) {
    var text = fallback;
    if (typeof window._t === "function") {
      var t = window._t(key, fallback);
      if (t && t !== key) text = t;
    }
    if (text === fallback && typeof window.gbT === "function") {
      var gbt = window.gbT(key, fallback);
      if (gbt && gbt !== key) text = gbt;
    }
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }
  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function notify(message, isError) {
    if (typeof window.sheetNotify === "function") window.sheetNotify(message, isError);
    else console[isError ? "error" : "log"](message);
  }
  function activeSheetId() {
    return (window.__LOADED_SHEET && window.__LOADED_SHEET.id) ||
      window.__SHEET_INITIAL_ID || "current";
  }
  function liveWorksheet(sheet, index, inst) {
    var ws = sheet && sheet.worksheets && index !== null ? sheet.worksheets[index] || null : null;
    if (!ws) return null;
    var activeIndex = inst && typeof inst.worksheetIndex === "number" ? Math.floor(inst.worksheetIndex) : null;
    if (activeIndex === null && window.SheetCore && typeof window.SheetCore.wsIndex === "function") {
      activeIndex = Math.floor(Number(window.SheetCore.wsIndex()) || 0);
    }
    var grid = (inst && inst.grid) ||
      (window.SheetCore && typeof window.SheetCore.getGrid === "function" ? window.SheetCore.getGrid() : null) ||
      (window.SheetDefaults && window.SheetDefaults.virtualGrid) || window.SheetVirtualGrid || null;
    if (index !== activeIndex || !grid || !grid.cells) return ws;
    var data = Object.assign({}, ws.data || {});
    function overlay(cell, key) {
      if (!key || !cell || typeof cell !== "object") return;
      data[key] = Object.assign({}, data[key] || {}, cell);
    }
    if (typeof grid.cells.forEach === "function") grid.cells.forEach(overlay);
    else Object.keys(grid.cells).forEach(function (key) { overlay(grid.cells[key], key); });
    return Object.assign({}, ws, { data: data });
  }

  function pivotContext() {
    var defaults = window.SheetDefaults, inst = null;
    try {
      inst = defaults && defaults.getActiveSheetInstance ? defaults.getActiveSheetInstance() : null;
    } catch (error) {
      window.gbLogError ? gbLogError(error, "pivotContext") : console.error("pivotContext", error);
    }
    var sheet = (inst && inst.loadedSheet) || window.__LOADED_SHEET || null;
    var index = inst && typeof inst.worksheetIndex === "number" ? Math.floor(inst.worksheetIndex) : null;
    if (index === null && window.SheetCore && typeof window.SheetCore.wsIndex === "function") {
      index = Math.floor(window.SheetCore.wsIndex());
    }
    if (!(index >= 0)) index = null;
    var worksheet = liveWorksheet(sheet, index, inst);
    return {
      sheet: sheet, worksheet: worksheet,
      worksheetIndex: worksheet ? index : null, worksheetName: worksheet ? worksheet.name : "",
      sheetId: (inst && ((inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId)) || activeSheetId(),
      version: sheet && sheet.version ? sheet.version : null,
    };
  }
  function isStale(modal) {
    var bound = modal.__pivotSource;
    if (!bound || bound.worksheetIndex === null) return true;
    var live = pivotContext();
    var current = live.sheet && live.sheet.worksheets ? live.sheet.worksheets[bound.worksheetIndex] : null;
    return live.sheetId !== bound.sheetId || !current ||
      (!!bound.worksheetName && current.name !== bound.worksheetName);
  }
  function staleMessage() {
    return label("sheet-pivot-stale-sheet",
      "This pivot belongs to another worksheet. Close and reopen the pivot.");
  }
  function sourceLabel(source) {
    return [source.worksheetName, source.sheet && source.sheet.name].filter(Boolean).join(" \u00b7 ");
  }
  function typeBadge(type) {
    if (type === "number") return "#";
    if (type === "date") return "DATE";
    if (type === "boolean") return "TRUE/FALSE";
    if (type === "text") return "ABC";
    return "EMPTY";
  }
  function fieldLabel(field) {
    return field ? (field.displayName || field.name) : "";
  }
  function optionList(pairs, current) {
    return pairs.map(function (pair) {
      return '<option value="' + escapeHtml(pair[0]) + '"' +
        (String(pair[0]) === String(current) ? " selected" : "") + ">" + escapeHtml(pair[1]) + "</option>";
    }).join("");
  }
  function buildHtml(modal, state) {
    var def = state.definition;
    var dest = state.destination;
    var sheet = state.source.sheet;
    var sheetOptions = (sheet.worksheets || []).map(function (ws, i) {
      return '<option value="' + i + '"' +
        (i === dest.worksheetIndex ? " selected" : "") + ">" +
        escapeHtml(ws.name || ("Sheet " + (i + 1))) + "</option>";
    }).join("");
    var sourceOptions = (sheet.worksheets || []).map(function (ws, i) {
      return '<option value="' + i + '"' +
        (i === state.source.worksheetIndex ? " selected" : "") + ">" +
        escapeHtml(ws.name || ("Sheet " + (i + 1))) + "</option>";
    }).join("");
    return (
      '<div class="ss-modal-content ss-pivot-dialog" role="document">' +
      '<div class="ss-modal-header ss-pivot-header">' +
      '<h3 id="pivot-title" class="ss-pivot-title">' +
      escapeHtml(label("pivot-title", "Pivot Table")) +
      (state.editingEntry ? " \u00b7 " + escapeHtml(label("pivot-editing", "Edit")) : "") +
      "</h3>" +
      '<button type="button" class="ss-pivot-close" data-pivot-close="1" aria-label="' +
      escapeHtml(label("action-close", "Close")) + '">\u00d7</button>' +
      "</div>" +
      '<form id="pivot-form" class="ss-pivot-form" novalidate>' +
      '<div class="ss-pivot-sourcebar">' +
      '<label class="ss-pivot-field-label" for="pivot-source-range">' +
      escapeHtml(label("pivot-source-range", "Source range")) +
      '<input id="pivot-source-range" name="source_range" type="text" autocomplete="off" spellcheck="false" value="' +
      escapeHtml(state.rangeText) + '" placeholder="A1:D4" /></label>' +
      '<label class="ss-pivot-field-label">' + escapeHtml(label("pivot-source-sheet", "Source sheet")) +
      '<select data-pivot-source-sheet="1">' + sourceOptions + "</select></label>" +
      '<div id="pivot-source" data-pivot-source="1" class="ss-pivot-source-label">' +
      escapeHtml(sourceLabel(state.source)) + "</div>" +
      "</div>" +
      '<div class="ss-pivot-layout">' +
      '<section class="ss-pivot-fields" aria-label="' + escapeHtml(label("pivot-fields", "Fields")) + '">' +
      '<div class="ss-pivot-section-head"><h4>' + escapeHtml(label("pivot-fields", "Fields")) + "</h4>" +
      '<button type="button" class="ss-pivot-link" data-pivot-fields-toggle="1" aria-expanded="' +
      (state.fieldsCollapsed ? "false" : "true") + '">' +
      escapeHtml(state.fieldsCollapsed ? label("pivot-show-fields", "Show fields") :
        label("pivot-hide-fields", "Hide fields")) + "</button></div>" +
      '<label class="ss-pivot-search"><span class="sr-only">' +
      escapeHtml(label("pivot-search-fields", "Search fields")) + "</span>" +
      '<input type="search" data-pivot-search="1" placeholder="' +
      escapeHtml(label("pivot-search-fields", "Search fields")) + '" value="' + escapeHtml(state.search) + '" /></label>' +
      '<ul id="pivot-field-list" class="ss-pivot-field-list" data-pivot-field-list="1"></ul>' +
      '<div class="ss-pivot-source-preview" data-pivot-source-preview="1"></div>' +
      "</section>" +
      '<section class="ss-pivot-config" aria-label="' + escapeHtml(label("pivot-layout", "Pivot layout")) + '">' +
      '<div class="ss-pivot-zones">' +
      ["rows", "cols", "values", "filters"].map(function (area) {
        var fallback = area === "rows" ? "Rows" : area === "cols" ? "Columns" :
          (area === "values" ? "Values" : "Filters");
        return '<div class="ss-pivot-zone-wrap"><h4 class="ss-pivot-zone-title">' +
          escapeHtml(label("pivot." + area, fallback)) +
          '</h4><div class="ss-pivot-zone" data-pivot-zone="' + area +
          '" tabindex="0" role="list"></div></div>';
      }).join("") +
      "</div>" +
      '<div id="pivot-applied-filters" class="ss-pivot-applied" data-pivot-applied-filters="1"></div>' +
      '<div class="ss-pivot-options">' +
      '<label>' + escapeHtml(label("pivot-sort", "Sort")) +
      '<select data-pivot-option="sort">' + optionList([
        ["key-asc", label("pivot-sort-key-asc", "Label A\u2013Z")],
        ["key-desc", label("pivot-sort-key-desc", "Label Z\u2013A")],
        ["value-desc", label("pivot-sort-value-desc", "Value high to low")],
        ["value-asc", label("pivot-sort-value-asc", "Value low to high")],
      ], def.sort) + "</select></label>" +
      '<label>' + escapeHtml(label("pivot-top-n", "Top N")) +
      '<input type="number" min="0" step="1" data-pivot-option="topN" value="' +
      escapeHtml(def.topN || "") + '" placeholder="0" /></label>' +
      '<label class="ss-pivot-check"><input type="checkbox" data-pivot-option="showSubtotals"' +
      (def.showSubtotals ? " checked" : "") + " />" + escapeHtml(label("pivot-subtotals", "Subtotals")) + "</label>" +
      '<label class="ss-pivot-check"><input type="checkbox" data-pivot-option="showRowTotals"' +
      (def.showRowTotals ? " checked" : "") + " />" + escapeHtml(label("pivot-row-totals", "Row totals")) + "</label>" +
      '<label class="ss-pivot-check"><input type="checkbox" data-pivot-option="showColTotals"' +
      (def.showColTotals ? " checked" : "") + " />" + escapeHtml(label("pivot-col-totals", "Column totals")) + "</label>" +
      '<label class="ss-pivot-check"><input type="checkbox" data-pivot-option="showGrandTotal"' +
      (def.showGrandTotal ? " checked" : "") + " />" + escapeHtml(label("pivot-grand-total", "Grand total")) + "</label>" +
      "</div>" +
      '<div id="pivot-invalidated" class="ss-pivot-invalidated" data-pivot-invalidated="1" role="status" aria-live="polite"></div>' +
      '<div id="pivot-estimate" class="ss-pivot-estimate" data-pivot-estimate="1" role="status" aria-live="polite"></div>' +
      '<div id="pivot-progress" class="ss-pivot-progress" data-pivot-progress="1" role="progressbar" ' +
      'aria-valuemin="0" aria-valuemax="100" aria-valuenow="0" hidden>' +
      '<span class="ss-pivot-progress-label">' + escapeHtml(label("pivot-calculating", "Calculating preview\u2026")) + "</span>" +
      '<button type="button" class="ss-pivot-link" data-pivot-cancel="1">' +
      escapeHtml(label("action-cancel", "Cancel")) + "</button></div>" +
      '<div id="pivot-result" class="ss-pivot-result" data-pivot-result="1" aria-live="polite"></div>' +
      '<div class="ss-pivot-destination">' +
      '<label>' + escapeHtml(label("pivot-name", "Pivot name")) +
      '<input type="text" data-pivot-name="1" value="' + escapeHtml(state.name || "") + '" /></label>' +
      '<label>' + escapeHtml(label("pivot-destination", "Insert into")) +
      '<select data-pivot-destination="1">' + optionList([
        ["new", label("pivot-dest-new", "New sheet")],
        ["existing", label("pivot-dest-existing", "Existing sheet")],
      ], dest.type === "existing" ? "existing" : "new") + "</select></label>" +
      '<label class="ss-pivot-dest-sheet">' + escapeHtml(label("pivot-dest-sheet", "Sheet")) +
      '<select data-pivot-dest-sheet="1"' + (dest.type === "existing" ? "" : " disabled") + ">" +
      sheetOptions + "</select></label>" +
      '<label>' + escapeHtml(label("pivot-dest-location", "Location")) +
      '<input type="text" data-pivot-start-cell="1" value="' + escapeHtml(dest.startCell || "A1") +
      '" placeholder="A1" /></label>' +
      '<label class="ss-pivot-check"><input type="checkbox" data-pivot-overwrite="1"' +
      (dest.overwrite ? " checked" : "") + " />" +
      escapeHtml(label("pivot-overwrite", "Overwrite cells at location")) + "</label>" +
      '<div id="pivot-destination-summary" class="ss-pivot-dest-summary" data-pivot-destination-summary="1" ' +
      'role="status" aria-live="polite"></div>' +
      "</div>" +
      '<div class="ss-pivot-actions">' +
      '<button type="submit" class="ss-pivot-secondary" data-pivot-preview="1">' +
      escapeHtml(label("pivot-preview", "Refresh preview")) + "</button>" +
      '<button type="button" class="ss-pivot-insert" data-pivot-insert="1">' +
      escapeHtml(state.editingEntry ? label("pivot-update", "Update pivot") : label("pivot-insert", "Insert pivot")) +
      "</button>" +
      (state.editingEntry ? '<button type="button" class="ss-pivot-link" data-pivot-cancel-edit="1">' +
        escapeHtml(label("pivot-new-pivot", "New pivot")) + "</button>" : "") +
      "</div>" +
      '<div id="pivot-status" class="ss-pivot-status" data-pivot-status="1" role="status" aria-live="polite"></div>' +
      '<div id="pivot-saved-wrap" class="ss-pivot-saved-wrap"><h4>' +
      escapeHtml(label("pivot-saved", "Saved pivots")) + "</h4>" +
      '<div id="pivot-saved" data-pivot-saved="1"></div></div>' +
      '<div id="pivot-undo" data-pivot-undo-wrap="1"></div>' +
      "</section></div></form></div>"
    );
  }
  function setStatus(modal, message, isError) {
    var box = modal.querySelector("#pivot-status");
    if (!box) return;
    box.textContent = message || "";
    box.setAttribute("data-state", isError ? "error" : "ok");
  }
  function chipHtml(area, index, item) {
    var text = escapeHtml(item.label || item.field || item.fieldId || "");
    var remove = '<button type="button" class="ss-pivot-chip-remove" data-pivot-remove="' + area +
      '" data-pivot-index="' + index + '" aria-label="' +
      escapeHtml(label("action-remove", "Remove")) + '">\u00d7</button>';
    if (area === "rows" || area === "cols") {
      var group = item.dateGroup || "none";
      return '<span class="ss-pivot-chip" role="listitem" data-pivot-chip="' + area + '">' + text +
        '<select data-pivot-dategroup="' + area + '" data-pivot-index="' + index + '" aria-label="' +
        escapeHtml(label("pivot-date-group", "Date grouping")) + '">' +
        optionList([["none", label("pivot-date-none", "No grouping")], ["year", label("pivot-date-year", "Year")],
          ["quarter", label("pivot-date-quarter", "Quarter")], ["month", label("pivot-date-month", "Month")],
          ["day", label("pivot-date-day", "Day")]], group) + "</select>" + remove + "</span>";
    }
    if (area === "filters") {
      return '<span class="ss-pivot-chip ss-pivot-filter-chip" role="listitem" data-pivot-chip="filters">' +
        text + '<select data-pivot-filter-op="' + index + '" aria-label="' +
        escapeHtml(label("pivot-filter-operator", "Filter operator")) + '">' +
        optionList([["include", label("pivot-op-include", "Include")], ["exclude", label("pivot-op-exclude", "Exclude")],
          ["contains", label("pivot-op-contains", "Contains")],
          ["not_contains", label("pivot-op-not-contains", "Does not contain")],
          ["gt", label("pivot-op-gt", "Greater than")], ["lt", label("pivot-op-lt", "Less than")],
          ["blank", label("pivot-op-blank", "Is blank")], ["not_blank", label("pivot-op-not-blank", "Is not blank")]],
          item.operator || "include") + "</select>" +
        '<input type="text" data-pivot-filter-values="' + index + '" value="' +
        escapeHtml((item.values || []).join(", ")) + '" placeholder="' +
        escapeHtml(label("pivot-filter-values", "Values, comma-separated")) + '" aria-label="' +
        escapeHtml(label("pivot-filter-values", "Values, comma-separated")) + '" />' + remove + "</span>";
    }
    return "";
  }
  function valueRowHtml(index, item) {
    var text = escapeHtml(item.label || item.field || item.fieldId || "");
    return '<div class="ss-pivot-value-row" role="listitem" data-pivot-value-row="' + index + '">' +
      '<span class="ss-pivot-chip-label">' + text + "</span>" +
      '<select data-pivot-value-agg="' + index + '" aria-label="' +
      escapeHtml(label("pivot-agg", "Aggregation")) + '">' +
      optionList(F.AGGS.map(function (a) { return [a, a]; }), item.agg || "SUM") + "</select>" +
      '<select data-pivot-value-format="' + index + '" aria-label="' +
      escapeHtml(label("pivot-number-format", "Number format")) + '">' +
      optionList([["general", label("pivot-fmt-general", "General")],
        ["integer", label("pivot-fmt-integer", "Integer")], ["number", label("pivot-fmt-number", "Number 0.00")],
        ["currency", label("pivot-fmt-currency", "Currency")], ["percent", label("pivot-fmt-percent", "Percent")]],
        item.format || "general") + "</select>" +
      '<select data-pivot-value-showas="' + index + '" aria-label="' +
      escapeHtml(label("pivot-show-as", "Show as")) + '">' +
      optionList([["none", label("pivot-show-none", "Value")],
        ["percentOfGrand", label("pivot-show-grand", "% of grand total")],
        ["percentOfRow", label("pivot-show-row", "% of row total")],
        ["percentOfCol", label("pivot-show-col", "% of column total")]], item.showAs || "none") + "</select>" +
      '<button type="button" class="ss-pivot-chip-remove" data-pivot-remove="values" data-pivot-index="' +
      index + '" aria-label="' + escapeHtml(label("action-remove", "Remove")) + '">\u00d7</button></div>';
  }
  function syncSelects(root) {
    if (!root || !root.querySelectorAll) return;
    root.querySelectorAll("select").forEach(function (select) {
      var options = [], children = select.children || [];
      for (var i = 0; i < children.length; i += 1) {
        if (children[i].nodeType === 1 && children[i].tagName === "OPTION") options.push(children[i]);
      }
      var chosen = null;
      options.forEach(function (option) {
        if (!chosen && option.hasAttribute("selected")) chosen = option;
      });
      if (chosen) select.value = chosen.getAttribute("value") || "";
      else if (!select.value && options.length) select.value = options[0].getAttribute("value") || "";
    });
  }
  function renderSourcePreview(modal) {
    var state = modal.__pivotState;
    var box = modal.querySelector("[data-pivot-source-preview]");
    if (!box) return;
    var preview = F.sourcePreview(state.source.worksheet, state.bounds, 4);
    if (!preview.rows.length) { box.textContent = ""; return; }
    var html = '<table class="ss-pivot-source-table"><caption>' +
      escapeHtml(label("pivot-source-preview", "Source preview")) + "</caption><thead><tr>";
    preview.fields.slice(0, 8).forEach(function (field) {
      html += "<th>" + escapeHtml(fieldLabel(field)) + "</th>";
    });
    html += "</tr></thead><tbody>";
    preview.rows.slice(1).forEach(function (row) {
      html += "<tr>";
      row.slice(0, 8).forEach(function (value) { html += "<td>" + escapeHtml(value) + "</td>"; });
      html += "</tr>";
    });
    html += "</tbody></table>";
    if (state.fields.length > 8 || state.rangeSource === "table" || state.rangeName) {
      html += '<div class="ss-pivot-hint">' + escapeHtml(state.rangeName ?
        label("pivot-table-source", "Table: ") + state.rangeName :
        label("pivot-preview-limited", "Preview shows the first fields and rows.")) + "</div>";
    }
    box.innerHTML = html;
  }
  function renderFieldList(modal) {
    var state = modal.__pivotState;
    var list = modal.querySelector("#pivot-field-list");
    if (!list) return;
    renderSourcePreview(modal);
    if (state.fieldsCollapsed) {
      list.innerHTML = "";
      list.setAttribute("hidden", "hidden");
      return;
    }
    list.removeAttribute("hidden");
    var q = String(state.search || "").toLowerCase();
    var html = state.fields.filter(function (field) {
      return !q || fieldLabel(field).toLowerCase().indexOf(q) >= 0 ||
        field.name.toLowerCase().indexOf(q) >= 0 || field.address.toLowerCase().indexOf(q) >= 0;
    }).map(function (field) {
      return '<li class="ss-pivot-field" role="listitem" draggable="true" data-pivot-field-id="' +
        escapeHtml(field.id) + '" data-pivot-field-type="' + escapeHtml(field.type) + '">' +
        '<span class="ss-pivot-type ss-pivot-type-' + escapeHtml(field.type) + '" title="' +
        escapeHtml(label("pivot.type_" + field.type, field.type)) + '">' +
        escapeHtml(typeBadge(field.type)) + "</span>" +
        '<span class="ss-pivot-field-name">' + escapeHtml(fieldLabel(field)) + "</span>" +
        '<span class="ss-pivot-field-address">' + escapeHtml(field.address) + "</span>" +
        '<select class="ss-pivot-move" data-pivot-move-field="' + escapeHtml(field.id) + '" aria-label="' +
        escapeHtml(label("pivot-move-field", "Move field")) + '">' +
        optionList([["", label("pivot-move-to", "Move to\u2026")], ["rows", label("pivot-rows", "Rows")],
          ["cols", label("pivot-cols", "Columns")], ["values", label("pivot-values", "Values")],
          ["filters", label("pivot-filters", "Filters")]], "") + "</select></li>";
    }).join("");
    if (!html) html = '<li class="ss-pivot-empty">' +
      escapeHtml(label("pivot-no-fields", "No matching fields.")) + "</li>";
    list.innerHTML = html;
    syncSelects(list);
  }
  function renderAppliedFilters(modal) {
    var state = modal.__pivotState;
    var applied = modal.querySelector("[data-pivot-applied-filters]");
    if (!applied) return;
    var filters = state.definition.filters || [];
    applied.textContent = filters.length ? label("pivot-applied-filters", "Applied filters: ") +
      filters.map(function (f) {
        var vals = (f.values || []).join(", ") || label("pivot-no-value", "no value");
        return (f.label || f.field) + " " + (f.operator || "include") + " " + vals;
      }).join("; ") : "";
  }
  function renderZones(modal) {
    var state = modal.__pivotState;
    ["rows", "cols", "values", "filters"].forEach(function (area) {
      var zone = modal.querySelector('[data-pivot-zone="' + area + '"]');
      if (!zone) return;
      var items = state.definition[area] || [];
      if (area === "values") {
        zone.innerHTML = items.map(function (item, index) { return valueRowHtml(index, item); }).join("") ||
          '<span class="ss-pivot-empty">' +
          escapeHtml(label("pivot.drop_" + area, "Drop a field here")) + "</span>";
      } else {
        zone.innerHTML = items.map(function (item, index) { return chipHtml(area, index, item); }).join("") ||
          '<span class="ss-pivot-empty">' +
          escapeHtml(label("pivot.drop_" + area, "Drop a field here")) + "</span>";
      }
      syncSelects(zone);
    });
    renderAppliedFilters(modal);
  }
  function renderInvalidated(modal) {
    var state = modal.__pivotState;
    var box = modal.querySelector("[data-pivot-invalidated]");
    if (!box) return;
    var list = state.invalidated || [];
    box.textContent = list.length ? list.map(function (item) {
      return (item.label || item.fieldId || "") + ": " + item.reason;
    }).join(" ") : "";
  }
  function renderEstimate(modal, result) {
    var state = modal.__pivotState;
    var box = modal.querySelector("#pivot-estimate");
    if (!box) return;
    var est = (result && result.estimate) || state.lastEstimate;
    if (!est) { box.textContent = ""; return; }
    var text = label("pivot-estimate",
      "Source rows: {rows} \u00b7 Matrix: {r} rows \u00d7 {c} columns \u00d7 {m} values = {cells} cells", {
        rows: est.sourceRows, r: est.rowCount, c: est.colCount, m: est.measures || 1,
        cells: est.possibleCells,
      });
    if (est.filteredOut) text += " \u00b7 " + label("pivot-filtered-out", "Filtered out: ") + est.filteredOut;
    box.textContent = text + (est.message ? " \u2014 " + est.message : "");
    box.setAttribute("data-level", est.level || "ok");
  }
  window.SheetPivotDialogUI = {
    label: label,
    escapeHtml: escapeHtml,
    notify: notify,
    activeSheetId: activeSheetId,
    pivotContext: pivotContext,
    isStale: isStale,
    staleMessage: staleMessage,
    sourceLabel: sourceLabel,
    typeBadge: typeBadge,
    fieldLabel: fieldLabel,
    optionList: optionList,
    buildHtml: buildHtml,
    setStatus: setStatus,
    chipHtml: chipHtml,
    valueRowHtml: valueRowHtml,
    renderFieldList: renderFieldList,
    renderSourcePreview: renderSourcePreview,
    renderZones: renderZones,
    renderAppliedFilters: renderAppliedFilters,
    renderInvalidated: renderInvalidated,
    renderEstimate: renderEstimate,
    syncSelects: syncSelects,
  };
})();
