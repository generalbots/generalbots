"use strict";

/*
 * #4215 — bounded, paged preview renderer with complete totals and explicit
 * paging/no-silent-truncation notes.
 */
(function () {
  var F = window.SheetPivotFields;
  var M = window.SheetPivotModel;
  var UI = window.SheetPivotDialogUI;
  var label = UI.label, esc = UI.escapeHtml;

  function measureValueAt(result, entry, colKey, m) {
    if (entry.subtotal) {
      var rowCells = result.subtotalCells && result.subtotalCells[entry.key];
      var values = rowCells ? rowCells[colKey] : null;
      return !values || values[m] === undefined ? null : values[m];
    }
    var val = result.cells[entry.key + "\u0000" + colKey + "\u0000" + m];
    return val === undefined ? null : val;
  }

  function displayNumber(result, value, m, context) {
    var measure = result.measures[m];
    if (value === null || value === undefined) return "";
    var ratio = value;
    var pct = measure.showAs === "percentOfGrand" || measure.showAs === "percentOfRow" ||
      measure.showAs === "percentOfCol";
    if (pct) {
      var denom = null;
      if (measure.showAs === "percentOfGrand") denom = result.grandValues[m];
      else if (measure.showAs === "percentOfRow") denom = context.rowValues ?
        context.rowValues[m] : result.grandValues[m];
      else if (measure.showAs === "percentOfCol") {
        denom = context.colKey !== undefined ? (result.colTotalValues[context.colKey] || [])[m] : result.grandValues[m];
      }
      if (denom !== null && denom !== undefined) ratio = denom ? (value / denom) * 100 : 0;
    }
    return M.formatValue(ratio, measure.format, pct ? measure.showAs : "");
  }

  function pagerHtml(state, result) {
    var rowPages = Math.max(1, Math.ceil(result.entries.length / F.PAGE_ROWS));
    var colPages = Math.max(1, Math.ceil(result.colKeys.length / F.PAGE_COLS));
    var rowStart = result.entries.length ? state.pageRow * F.PAGE_ROWS + 1 : 0;
    var rowEnd = Math.min(result.entries.length, (state.pageRow + 1) * F.PAGE_ROWS);
    var colStart = result.colKeys.length ? state.pageCol * F.PAGE_COLS + 1 : 0;
    var colEnd = Math.min(result.colKeys.length, (state.pageCol + 1) * F.PAGE_COLS);
    var info = label("pivot.page_info",
      "Rows page {rp}/{rt} (showing {rs}\u2013{re} of {rows}) \u00b7 Columns page {cp}/{ct} (showing {cs}\u2013{ce} of {cols})", {
        rp: state.pageRow + 1, rt: rowPages, rs: rowStart, re: rowEnd, rows: result.entries.length,
        cp: state.pageCol + 1, ct: colPages, cs: colStart, ce: colEnd, cols: result.colKeys.length,
      });
    return '<div class="ss-pivot-pager">' +
      '<button type="button" data-pivot-page="row-prev" aria-label="' + esc(label("pivot.page_prev_rows", "Previous rows page")) +
      '"' + (state.pageRow <= 0 ? " disabled" : "") + ">\u2039</button>" +
      '<button type="button" data-pivot-page="row-next" aria-label="' + esc(label("pivot.page_next_rows", "Next rows page")) +
      '"' + (state.pageRow >= rowPages - 1 ? " disabled" : "") + ">\u203a</button>" +
      '<button type="button" data-pivot-page="col-prev" aria-label="' + esc(label("pivot.page_prev_cols", "Previous columns page")) +
      '"' + (state.pageCol <= 0 ? " disabled" : "") + ">\u2190</button>" +
      '<button type="button" data-pivot-page="col-next" aria-label="' + esc(label("pivot.page_next_cols", "Next columns page")) +
      '"' + (state.pageCol >= colPages - 1 ? " disabled" : "") + ">\u2192</button>" +
      '<span class="ss-pivot-page-info" data-pivot-page-info="1">' + esc(info) + "</span></div>";
  }

  function renderPreview(modal) {
    var state = modal.__pivotState;
    var box = modal.querySelector("#pivot-result");
    if (!box) return;
    var result = state.result;
    if (state.previewRunning) {
      box.innerHTML = '<div class="ss-pivot-empty">' +
        esc(label("pivot.running", "Calculating\u2026")) + "</div>";
      return;
    }
    if (!result) { box.textContent = ""; return; }
    if (!result.ok) {
      box.innerHTML = '<div class="ss-pivot-blocked" role="alert">' +
        esc(result.error || label("pivot.failed", "Pivot failed.")) + "</div>";
      return;
    }
    var measures = result.measures || [];
    if (!measures.length) { box.textContent = ""; return; }
    var entries = result.entries || [];
    var colKeys = result.colKeys || [];
    var hasRowAxis = result.hasRowAxis !== undefined ? !!result.hasRowAxis : true;
    var hasColAxis = result.hasColAxis !== undefined ? !!result.hasColAxis : colKeys.length > 0;
    var rowPages = Math.max(1, Math.ceil(entries.length / F.PAGE_ROWS));
    var colPages = Math.max(1, Math.ceil(colKeys.length / F.PAGE_COLS));
    state.pageRow = Math.max(0, Math.min(state.pageRow || 0, rowPages - 1));
    state.pageCol = Math.max(0, Math.min(state.pageCol || 0, colPages - 1));
    var rowStart = state.pageRow * F.PAGE_ROWS;
    var visibleEntries = entries.slice(rowStart, rowStart + F.PAGE_ROWS);
    var colStart = state.pageCol * F.PAGE_COLS;
    var visibleCols = colKeys.slice(colStart, colStart + F.PAGE_COLS);
    var rowHeader = result.rowFieldNames && result.rowFieldNames.length
      ? result.rowFieldNames.join(" / ")
      : label("pivot.row_header", "Row");
    var html = pagerHtml(state, result);
    html += '<div class="ss-pivot-table-wrap"><table class="ss-pivot-table"><caption>' +
      esc(label("pivot.preview_title", "Pivot preview")) + "</caption><thead><tr><th>" +
      esc(rowHeader) + "</th>";
    if (!hasColAxis) {
      measures.forEach(function (measure) {
        html += "<th>" + esc(measure.agg + "(" + measure.field + ")") + "</th>";
      });
    } else {
      visibleCols.forEach(function (colKey) {
        measures.forEach(function (measure) {
          var head = F.displayKey(colKey);
          if (measures.length > 1) head += " \u00b7 " + measure.agg + "(" + measure.field + ")";
          html += "<th>" + esc(head) + "</th>";
        });
      });
      if (state.definition.showRowTotals) {
        measures.forEach(function (measure) {
          html += "<th>" + esc(label("pivot.total", "Total") +
            (measures.length > 1 ? " " + measure.agg + "(" + measure.field + ")" : "")) + "</th>";
        });
      }
    }
    html += "</tr></thead><tbody>";
    visibleEntries.forEach(function (entry) {
      var rowValues = result.rowTotalValues[entry.key] || (entry.subtotal ? result.subtotals[entry.key] : null);
      html += '<tr class="' + (entry.subtotal ? "ss-pivot-subtotal" : "") + '"><th>' +
        esc(F.displayKey(entry.subtotal ? entry.label : entry.key)) + "</th>";
      if (!hasColAxis) {
        measures.forEach(function (measure, m) {
          var val = measureValueAt(result, entry, "", m);
          html += "<td>" + esc(displayNumber(result, val, m, { rowValues: rowValues })) + "</td>";
        });
      } else {
        visibleCols.forEach(function (colKey) {
          measures.forEach(function (measure, m) {
            var val = measureValueAt(result, entry, colKey, m);
            html += "<td>" + esc(displayNumber(result, val, m, { rowValues: rowValues, colKey: colKey })) + "</td>";
          });
        });
        if (state.definition.showRowTotals) {
          measures.forEach(function (measure, m) {
            var rv = rowValues ? rowValues[m] : null;
            html += "<td>" + esc(displayNumber(result, rv, m, { rowValues: rowValues })) + "</td>";
          });
        }
      }
      html += "</tr>";
    });
    if (!visibleEntries.length && hasRowAxis) {
      var rowTotalSpan = (state.definition.showRowTotals ? measures.length : 0);
      var span = 1 + (hasColAxis ? visibleCols.length : 1) * measures.length +
        (hasColAxis ? rowTotalSpan : 0);
      html += '<tr><td colspan="' + span + '">' +
        esc(label("pivot.empty", "No result.")) + "</td></tr>";
    }
    var showTotalRow = hasColAxis
      ? (state.definition.showColTotals || state.definition.showGrandTotal)
      : state.definition.showGrandTotal;
    if (showTotalRow) {
      html += '<tr class="ss-pivot-total"><th>' + esc(label("pivot.total", "Total")) + "</th>";
      if (!hasColAxis) {
        measures.forEach(function (measure, m) {
          var gv = state.definition.showGrandTotal ? result.grandValues[m] : null;
          html += "<td>" + esc(displayNumber(result, gv, m, {})) + "</td>";
        });
      } else {
        visibleCols.forEach(function (colKey) {
          var colValues = result.colTotalValues[colKey] || [];
          measures.forEach(function (measure, m) {
            var cv = state.definition.showColTotals ? colValues[m] : null;
            html += "<td>" + esc(displayNumber(result, cv, m, { colKey: colKey })) + "</td>";
          });
        });
        if (state.definition.showRowTotals) {
          measures.forEach(function (measure, m) {
            var gv = state.definition.showGrandTotal ? result.grandValues[m] : null;
            html += "<td>" + esc(displayNumber(result, gv, m, {})) + "</td>";
          });
        }
      }
      html += "</tr>";
    }
    html += "</tbody></table></div>";
    if (result.rows.length < result.allRowCount || result.colKeys.length > F.PAGE_COLS ||
        result.entries.length > F.PAGE_ROWS || result.allColCount > F.PAGE_COLS) {
      html += '<div class="ss-pivot-hint" data-pivot-paged="1">' +
        esc(label("pivot.paged_totals",
          "Preview is paged; totals cover the complete result. No rows or columns were dropped silently.")) +
        (result.rows.length < result.allRowCount ? " " +
          esc(label("pivot.top_n_applied", "Top N applied: ")) + result.rows.length + "/" + result.allRowCount : "") +
        "</div>";
    }
    box.innerHTML = html;
  }

  function renderDestination(modal) {
    var state = modal.__pivotState;
    var savedUI = window.SheetPivotSavedUI;
    if (savedUI && typeof savedUI.renderDestination === "function") savedUI.renderDestination(modal);
    var sheetSelect = modal.querySelector("[data-pivot-dest-sheet]");
    if (sheetSelect) sheetSelect.disabled = state.destination.type !== "existing";
  }

  function renderAll(modal) {
    var state = modal.__pivotState;
    UI.syncSelects(modal);
    UI.renderFieldList(modal);
    UI.renderZones(modal);
    UI.renderInvalidated(modal);
    UI.renderEstimate(modal, state.result);
    renderPreview(modal);
    renderDestination(modal);
    var savedUI = window.SheetPivotSavedUI;
    if (savedUI && typeof savedUI.renderSaved === "function") savedUI.renderSaved(modal);
  }

  UI.measureValueAt = measureValueAt;
  UI.displayNumber = displayNumber;
  UI.pagerHtml = pagerHtml;
  UI.renderPreview = renderPreview;
  UI.renderDestination = renderDestination;
  UI.renderAll = renderAll;
})();
