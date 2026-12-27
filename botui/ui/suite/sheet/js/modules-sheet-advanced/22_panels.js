"use strict";

(function () {
  var CELL_LIMIT = 200;

  function authHeaders(extra) {
    var headers = Object.assign({}, extra || {});
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      return security.buildAuthHeaders(headers);
    }
    var match = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (match && !headers["X-CSRF-Token"]) {
      headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    return headers;
  }

  function liveSheetId() {
    return (
      (window.__LOADED_SHEET && window.__LOADED_SHEET.id) ||
      window.__SHEET_INITIAL_ID ||
      "current"
    );
  }

  // #3788 — bind the pivot to the tab active when the dialog opens, not at Run.
  // An unknown tab is never tab 0: no signal means the dialog must refuse
  // instead of silently reading worksheet 1 (`null` index => no worksheet).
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
      sheetId: (inst && ((inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId)) || liveSheetId(),
    };
  }

  function pivotContextStale(modal) {
    var bound = modal.__pivotSource;
    if (!bound || bound.worksheetIndex === null) return true;
    var live = pivotContext(), ws = live.sheet && live.sheet.worksheets ? live.sheet.worksheets[bound.worksheetIndex] || null : null;
    return live.sheetId !== bound.sheetId || !ws || (!!bound.worksheetName && ws.name !== bound.worksheetName);
  }

  function sourceLabel(source) {
    return [source.worksheetName, source.sheet && source.sheet.name].filter(Boolean).join(" \u00b7 ");
  }

  function stalePivotMessage() {
    var text = "This pivot belongs to another worksheet. Close and reopen the pivot.", t = window.SheetI18n && window.SheetI18n.t ? window.SheetI18n.t : window.gbT;
    return typeof t === "function" ? t("sheet-pivot-stale-sheet", text) : text;
  }

  function label(key, fallback) {
    if (typeof window._t === "function") {
      var text = window._t(key, fallback);
      if (text && text !== key) return text;
    }
    return fallback;
  }

  function notify(message, isError) {
    if (typeof window.sheetNotify === "function") {
      window.sheetNotify(message, isError);
      return;
    }
    console[isError ? "error" : "log"](message);
  }

  function parseJson(response) {
    return response
      .json()
      .catch(function () {
        return {};
      })
      .then(function (data) {
        if (!response.ok) {
          throw new Error((data && (data.error || data.message)) || "HTTP " + response.status);
        }
        return data;
      });
  }

  function postJson(url, body) {
    return fetch(url, {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(body),
    }).then(parseJson);
  }

  function loadFreshSheet() {
    var id = liveSheetId();
    return fetch("/api/sheet/load?id=" + encodeURIComponent(id), {
      headers: authHeaders(),
    })
      .then(parseJson)
      .then(function (sheet) {
        window.__LOADED_SHEET = sheet;
        if (sheet && sheet.id) window.__SHEET_INITIAL_ID = sheet.id;
        return sheet;
      });
  }

  function refreshPanel(name) {
    return loadFreshSheet()
      .then(function (sheet) {
        return fetch("/suite/sheet/fragments/" + name, {
          method: "POST",
          headers: authHeaders({ "Content-Type": "application/json" }),
          body: JSON.stringify(sheet),
        });
      })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.text();
      })
      .then(function (html) {
        var host = window.SheetAdvancedPanel.host();
        if (host) window.SheetAdvancedPanel.mount(host, html);
      });
  }

  function protectSheet(sheetId, worksheetIndex, protect) {
    var url = protect ? "/api/sheet/protect" : "/api/sheet/unprotect";
    var body = protect
      ? {
          sheet_id: sheetId,
          worksheet_index: worksheetIndex,
          protection: { protected: true },
        }
      : { sheet_id: sheetId, worksheet_index: worksheetIndex };
    return postJson(url, body)
      .then(function () {
        notify(label("protection.done", "Sheet protection updated"), false);
        return refreshPanel("protection");
      })
      .catch(function (error) {
        notify(label("protection.failed", "Protection change failed: ") + error.message, true);
      });
  }

  function deleteChart(worksheetIndex, chartId) {
    return postJson("/api/sheet/chart/delete", {
      sheet_id: liveSheetId(),
      worksheet_index: worksheetIndex,
      chart_id: chartId,
    })
      .then(function () {
        notify(label("charts.deleted", "Chart deleted"), false);
        return refreshPanel("charts");
      })
      .catch(function (error) {
        notify(label("charts.delete_failed", "Could not delete the chart: ") + error.message, true);
      });
  }

  function importFile(input) {
    var file = input && typeof File !== "undefined" && input instanceof File
      ? input
      : (input && input.files && input.files[0]);
    if (!file) return Promise.resolve(false);
    var form = new FormData();
    form.append("file", file, file.name || "workbook.xlsx");
    var stopPreview = window.GBSheetPreviewLocalImport && window.GBSheetPreviewLocalImport(file);
    return fetch("/api/sheet/import", {
      method: "POST",
      headers: authHeaders(),
      body: form,
    })
      .then(parseJson)
      .then(function (sheet) {
        window.__LOADED_SHEET = sheet;
        if (sheet && sheet.id) window.__SHEET_INITIAL_ID = sheet.id;
        var nameInput = document.getElementById("sheetName");
        if (nameInput && sheet && sheet.name) nameInput.value = sheet.name;
        notify(label("import.done", "Workbook imported"), false);
        if (sheet && sheet.id && typeof window.loadSheet === "function") {
          return window.loadSheet(sheet.id);
        }
        return sheet;
      })
      .catch(function (error) {
        notify(label("import.failed", "Import failed: ") + error.message, true);
        return false;
      })
      .then(function (result) {
        if (stopPreview) stopPreview();
        if (input && typeof input.value === "string") input.value = "";
        return result;
      });
  }

  function escapeHtml(value) {
    return String(value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function colName(index) {
    var n = index + 1;
    var name = "";
    while (n > 0) {
      var remainder = (n - 1) % 26;
      name = String.fromCharCode(65 + remainder) + name;
      n = Math.floor((n - 1) / 26);
    }
    return name;
  }

  function defaultRange() {
    var selection =
      window.SheetAdvanced && window.SheetAdvanced.getSelection
        ? window.SheetAdvanced.getSelection()
        : null;
    if (!selection) return "A1:C10";
    var single =
      selection.startRow === selection.endRow && selection.startCol === selection.endCol;
    if (single) return "A1:C10";
    return (
      colName(selection.startCol) +
      (selection.startRow + 1) +
      ":" +
      colName(selection.endCol) +
      (selection.endRow + 1)
    );
  }

  function fieldRow(key, fallback, name, placeholder, required) {
    return (
      '<label style="color:var(--sheet-fg, var(--id-ink));font-size: var(--id-text-xs);display:flex;flex-direction:column;gap:4px;">' +
      escapeHtml(label(key, fallback)) +
      '<input type="text" name="' +
      name +
      '" placeholder="' +
      escapeHtml(placeholder) +
      '"' +
      (required ? " required" : "") +
      ' style="padding:8px;background:var(--sheet-bg, var(--id-surface-solid));border:1px solid var(--sheet-border, var(--id-line));border-radius: var(--id-radius-sm);color:var(--sheet-fg, var(--id-ink));" />' +
      "</label>"
    );
  }

  function openPivot() {
    var source = pivotContext();
    if (!source.sheet || !source.worksheet) {
      notify(label("sidebar-load-first", "Load a spreadsheet first."), true);
      return;
    }
    // Snapshot the workbook and the active tab; Run() reuses it, never the live tab.
    var host = document.getElementById("sheet-modal-container") || document.body;
    var existing = document.getElementById("pivot-modal");
    if (existing) existing.remove();
    var modal = document.createElement("div");
    modal.className = "ss-modal";
    modal.id = "pivot-modal";
    modal.__pivotSource = source;
    modal.style.cssText =
      "position:fixed;inset:0;background:var(--id-overlay-heavy);z-index:var(--z-dropdown);display:flex;align-items:center;justify-content:center;";
    modal.innerHTML =
      '<div class="ss-modal-content" style="background:var(--sheet-bg-elevated, var(--id-surface-solid));border:1px solid var(--sheet-border, var(--id-line));border-radius: var(--id-radius-sm);max-width:640px;width:92%;max-height:86vh;overflow:auto;">' +
      '<div class="ss-modal-header" style="padding:16px;border-bottom:1px solid var(--sheet-border, var(--id-line));display:flex;justify-content:space-between;align-items:center;">' +
      '<h3 style="margin:0;color:var(--sheet-fg, var(--id-ink));font-size: var(--id-text-base);">' +
      escapeHtml(label("pivot-title", "Pivot Table")) +
      "</h3>" +
      '<button type="button" data-pivot-close="1" style="background:none;border:none;color:var(--sheet-muted, var(--id-muted));cursor:pointer;font-size: var(--id-text-2xl);">×</button>' +
      "</div>" +
      '<form id="pivot-form" style="padding:16px;display:flex;flex-direction:column;gap:10px;">' +
      fieldRow("pivot-source-range", "Source range", "source_range", "A1:C10", true) +
      '<div id="pivot-source" data-pivot-source="1" style="color:var(--sheet-muted, var(--id-muted));font-size: var(--id-text-xs);overflow-wrap:anywhere;"></div>' +
      fieldRow("pivot-rows", "Rows (comma-separated headers)", "rows", "Category", false) +
      fieldRow("pivot-cols", "Columns (optional)", "cols", "Region", false) +
      fieldRow("pivot-values", "Values (header)", "value_field", "Amount", true) +
      '<label style="color:var(--sheet-fg, var(--id-ink));font-size: var(--id-text-xs);display:flex;flex-direction:column;gap:4px;">' +
      escapeHtml(label("pivot-agg", "Aggregation")) +
      '<select name="agg" style="padding:8px;background:var(--sheet-bg, var(--id-surface-solid));border:1px solid var(--sheet-border, var(--id-line));border-radius: var(--id-radius-sm);color:var(--sheet-fg, var(--id-ink));">' +
      '<option value="SUM">SUM</option><option value="COUNT">COUNT</option>' +
      '<option value="COUNT_NUMBERS">COUNT NUMBERS</option>' +
      '<option value="AVG">AVG</option><option value="MIN">MIN</option><option value="MAX">MAX</option>' +
      "</select></label>" +
      '<button type="submit" style="background:var(--id-accent);color:var(--id-on-accent);border:none;padding:10px;border-radius: var(--id-radius-sm);cursor:pointer;font-weight:600;">' +
      escapeHtml(label("pivot-run", "Run pivot")) +
      "</button>" +
      '<div id="pivot-result" style="min-height:48px;color:var(--id-text);font-size: var(--id-text-xs);"></div>' +
      "</form>" +
      "</div>";
    host.appendChild(modal);
    var form = modal.querySelector("#pivot-form"), sourceBox = modal.querySelector("#pivot-source");
    if (form && form.elements.source_range) form.elements.source_range.value = defaultRange();
    if (sourceBox) sourceBox.textContent = sourceLabel(source);
    modal.querySelectorAll("[data-pivot-close]").forEach(function (button) {
      button.addEventListener("click", function () { modal.remove(); });
    });
    if (form) {
      form.addEventListener("submit", function (event) {
        event.preventDefault();
        runPivot(modal);
      });
    }
  }

  function csvList(value) {
    return String(value || "")
      .split(",")
      .map(function (part) {
        return part.trim();
      })
      .filter(Boolean);
  }

  function formatValue(value) {
    if (typeof value === "number") {
      if (window.i18n && typeof window.i18n.formatNumber === "function") {
        return window.i18n.formatNumber(value);
      }
      try {
        return new Intl.NumberFormat((window.i18n && typeof window.i18n.getLocale === "function" && window.i18n.getLocale()) || undefined).format(value);
      } catch (_) {
        return String(value);
      }
    }
    if (value === null || value === undefined) return "";
    return escapeHtml(value);
  }

  function displayKey(value) {
    var parts = String(value == null ? "" : value).split("\u0000");
    var allBlank = parts.every(function (part) { return part === ""; });
    var text = allBlank ? "" : parts.join(" / ");
    return escapeHtml(text) || "(blank)";
  }

  function measureSpecs(result, valueLabel) {
    if (Array.isArray(result.values) && result.values.length) {
      return result.values.map(function (entry) {
        return { field: entry.field || "", agg: entry.agg || "" };
      });
    }
    return [{ field: valueLabel || "", agg: "" }];
  }

  function measureLabel(spec) {
    return spec.agg ? spec.field + " (" + spec.agg + ")" : spec.field;
  }

  function measureAt(value, index) {
    if (Array.isArray(value)) return value[index];
    return index === 0 ? value : null;
  }

  function renderPivot(container, result, valueLabel) {
    if (!result) {
      container.textContent = label("pivot-empty", "No result.");
      return;
    }
    var rowKeys = result.rowKeys || [], colKeys = result.colKeys || [];
    var cells = result.cells || {}, rowTotals = result.rowTotals || {}, colTotals = result.colTotals || {};
    var shownRows = rowKeys.slice(0, CELL_LIMIT);
    var shownCols = colKeys.slice(0, CELL_LIMIT);
    var specs = measureSpecs(result, valueLabel);
    var measureCount = specs.length;
    var rowFields = Array.isArray(result.rowFields) ? result.rowFields : null;
    var colFields = Array.isArray(result.colFields) ? result.colFields : null;
    var hasRowAxis = rowFields ? rowFields.length > 0 : true;
    var hasColAxis = colFields ? colFields.length > 0 : colKeys.length > 0;
    var rowHeader = result.rowLabel || (rowFields && rowFields.length ? rowFields.join(" / ") : (valueLabel || label("pivot-row", "Row")));
    var cellValue = function (rowKey, colKey, measureIndex) {
      return formatValue(cells[rowKey + "\u0000" + colKey + "\u0000" + measureIndex]);
    };
    var th = 'padding:6px 8px;border-bottom:1px solid var(--sheet-border, var(--id-ink));text-align:left;color:var(--sheet-fg, var(--id-gray-100));';
    var td = "padding:6px 8px;border-bottom:1px solid var(--sheet-border, var(--id-line));color:var(--id-text);";
    var html = '<div style="overflow:auto;max-height:50vh;"><table style="border-collapse:collapse;width:100%;font-size: var(--id-text-xs);">';
    html += "<tr><th style=\"" + th + "\">" + escapeHtml(rowHeader) + "</th>";
    if (!hasColAxis) {
      specs.forEach(function (spec) {
        html += '<th style="' + th + '">' + escapeHtml(measureLabel(spec)) + "</th>";
      });
    } else {
      shownCols.forEach(function (colKey) {
        if (measureCount === 1) {
          html += '<th style="' + th + '">' + displayKey(colKey) + "</th>";
        } else {
          specs.forEach(function (spec) {
            html += '<th style="' + th + '">' + displayKey(colKey) + " (" + escapeHtml(spec.agg) + ")</th>";
          });
        }
      });
      if (measureCount === 1) {
        html += '<th style="' + th + '">' + escapeHtml(label("pivot-total", "Total")) + "</th>";
      } else {
        specs.forEach(function (spec) {
          html += '<th style="' + th + '">' + escapeHtml(label("pivot-total", "Total")) + " (" + escapeHtml(spec.agg) + ")</th>";
        });
      }
    }
    html += "</tr>";
    if (hasRowAxis) {
      shownRows.forEach(function (rowKey) {
        html += "<tr><th style=\"" + th + '">' + displayKey(rowKey) + "</th>";
        if (!hasColAxis) {
          for (var measure = 0; measure < measureCount; measure += 1) {
            html += '<td style="' + td + '">' + cellValue(rowKey, "", measure) + "</td>";
          }
        } else {
          shownCols.forEach(function (colKey) {
            for (var cellMeasure = 0; cellMeasure < measureCount; cellMeasure += 1) {
              html += '<td style="' + td + '">' + cellValue(rowKey, colKey, cellMeasure) + "</td>";
            }
          });
          for (var totalMeasure = 0; totalMeasure < measureCount; totalMeasure += 1) {
            html += '<td style="' + td + '">' + formatValue(measureAt(rowTotals[rowKey], totalMeasure)) + "</td>";
          }
        }
        html += "</tr>";
      });
      html += '<tr><th style="' + th + '">' + escapeHtml(label("pivot-total", "Total")) + "</th>";
      if (!hasColAxis) {
        for (var grandMeasure = 0; grandMeasure < measureCount; grandMeasure += 1) {
          html += '<td style="' + td + '">' + formatValue(measureAt(result.grandTotal, grandMeasure)) + "</td>";
        }
      } else {
        shownCols.forEach(function (colKey) {
          for (var colMeasure = 0; colMeasure < measureCount; colMeasure += 1) {
            html += '<td style="' + td + '">' + formatValue(measureAt(colTotals[colKey], colMeasure)) + "</td>";
          }
        });
        for (var totalGrand = 0; totalGrand < measureCount; totalGrand += 1) {
          html += '<td style="' + td + '">' + formatValue(measureAt(result.grandTotal, totalGrand)) + "</td>";
        }
      }
      html += "</tr>";
    } else {
      html += '<tr><th style="' + th + '">' + escapeHtml(label("pivot-total", "Total")) + "</th>";
      if (!hasColAxis) {
        for (var onlyGrand = 0; onlyGrand < measureCount; onlyGrand += 1) {
          html += '<td style="' + td + '">' + formatValue(measureAt(result.grandTotal, onlyGrand)) + "</td>";
        }
      } else {
        shownCols.forEach(function (colKey) {
          for (var colOnlyMeasure = 0; colOnlyMeasure < measureCount; colOnlyMeasure += 1) {
            html += '<td style="' + td + '">' + formatValue(measureAt(colTotals[colKey], colOnlyMeasure)) + "</td>";
          }
        });
        for (var colOnlyGrand = 0; colOnlyGrand < measureCount; colOnlyGrand += 1) {
          html += '<td style="' + td + '">' + formatValue(measureAt(result.grandTotal, colOnlyGrand)) + "</td>";
        }
      }
      html += "</tr>";
    }
    html += "</table></div>";
    if (rowKeys.length > CELL_LIMIT || colKeys.length > CELL_LIMIT) {
      html +=
        '<div style="margin-top:8px;color:var(--id-warn);font-size: var(--id-text-xs);">' +
        escapeHtml(label("pivot-truncated", "Showing the first 200 rows/columns.")) +
        "</div>";
    }
    container.innerHTML = html;
  }

  function runPivot(modal) {
    var form = modal.querySelector("#pivot-form");
    var resultBox = modal.querySelector("#pivot-result");
    var submit = form.querySelector('button[type="submit"]');
    // Use the source captured when the dialog opened. Never re-resolve the
    // active tab here: that is how a pivot started on "Actual" read "Plan".
    var source = modal.__pivotSource;
    if (!source || pivotContextStale(modal)) {
      resultBox.textContent = stalePivotMessage();
      return;
    }
    var body = {
      sheet_id: source.sheetId,
      worksheet_index: source.worksheetIndex,
      worksheet_name: source.worksheetName,
      source_range: form.elements.source_range.value.trim(),
      rows: csvList(form.elements.rows.value),
      cols: csvList(form.elements.cols.value),
      values: [
        {
          field: form.elements.value_field.value.trim(),
          agg: form.elements.agg.value,
        },
      ],
    };
    if (!body.values[0].field) {
      resultBox.textContent = label("pivot-need-value", "Enter the header of the values column.");
      return;
    }
    submit.disabled = true;
    resultBox.textContent = label("pivot-running", "Calculating…");
    postJson("/api/sheet/pivot", body)
      .then(function (data) {
        renderPivot(resultBox, data && data.result, body.values[0].field);
      })
      .catch(function (error) {
        resultBox.textContent = label("pivot-failed", "Pivot failed: ") + error.message;
      })
      .then(function () {
        submit.disabled = false;
      });
  }

  window.GBSheetRefreshPanel = refreshPanel;
  window.GBSheetRefreshProtection = function () {
    return refreshPanel("protection");
  };
  window.GBSheetRefreshCharts = function () {
    return refreshPanel("charts");
  };
  window.GBSheetProtectSheet = protectSheet;
  window.GBSheetDeleteChart = deleteChart;
  window.GBSheetImportFile = importFile;
  window.GBSheetPivotOpen = openPivot;
})();
