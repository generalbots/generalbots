"use strict";

(function () {
  function defaults() {
    return window.SheetDefaults || {};
  }

  function activeInstance() {
    try {
      var D = defaults();
      return D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
    } catch (_) {
      return null;
    }
  }

  function isRealId(value) {
    var text = String(value == null ? "" : value).trim();
    return text !== "" && text !== "current" && text !== "loading";
  }

  function isRealId(value) {
    var text = String(value == null ? "" : value).trim();
    return text !== "" && text !== "current" && text !== "loading";
  }

  function sheetId() {
    var inst = activeInstance();
    if (inst && inst.loadedSheet && isRealId(inst.loadedSheet.id)) return String(inst.loadedSheet.id);
    if (inst && isRealId(inst.sheetId)) return String(inst.sheetId);
    if (window.SheetCore && typeof window.SheetCore.currentSheetId === "function") {
      var fromCore = window.SheetCore.currentSheetId();
      if (isRealId(fromCore)) return String(fromCore);
    }
    if (window.__LOADED_SHEET && isRealId(window.__LOADED_SHEET.id)) return String(window.__LOADED_SHEET.id);
    try {
      var stored = sessionStorage.getItem("sheet_active_id");
      if (isRealId(stored)) return String(stored);
    } catch (_) {}
    if (isRealId(window.__SHEET_INITIAL_ID)) return String(window.__SHEET_INITIAL_ID);
    return "current";
  }

  function wsIndex() {
    var inst = activeInstance();
    if (inst && typeof inst.worksheetIndex === "number" && isFinite(inst.worksheetIndex)) {
      return Math.max(0, Math.floor(inst.worksheetIndex));
    }
    if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") {
      var fromCore = Number(window.SheetCore.wsIndex());
      if (isFinite(fromCore) && fromCore >= 0) return Math.floor(fromCore);
    }
    try {
      var v = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
      return isNaN(v) || v < 0 ? 0 : v;
    } catch (_) {
      return 0;
    }
  }

  function currentSelection() {
    var adv = window.SheetAdvanced;
    if (adv && adv.getSelection) return adv.getSelection();
    return null;
  }

  function colName(idx) {
    var n = idx + 1;
    var s = "";
    while (n > 0) {
      var r = (n - 1) % 26;
      s = String.fromCharCode(65 + r) + s;
      n = Math.floor((n - 1) / 26);
    }
    return s;
  }

  function rangeRef(sel) {
    if (!sel) return null;
    return colName(sel.startCol) + (sel.startRow + 1) + ":" + colName(sel.endCol) + (sel.endRow + 1);
  }

  function insertChart(opts) {
    var sel = currentSelection();
    var dataRange = (opts && opts.data_range) || rangeRef(sel);
    if (!dataRange) return Promise.resolve(null);
    var payload = {
      sheet_id: (opts && opts.sheet_id) || sheetId(),
      worksheet_index: wsIndex(),
      chart_type: (opts && opts.chart_type) || "bar",
      data_range: dataRange,
      label_range: (opts && opts.label_range) || null,
      title: (opts && opts.title) || null,
    };
    if (opts && opts.anchor) payload.anchor = opts.anchor;
    return fetch("/api/sheet/chart", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(payload),
    })
      .then(function (r) {
        return r.json().catch(function () { return {}; }).then(function (j) {
          if (!r.ok) throw new Error((j && (j.error || j.message)) || ("HTTP " + r.status));
          return j && j.chart ? j.chart : j;
        });
      })
      .catch(function (error) {
        if (opts && typeof opts.onError === "function") opts.onError(error);
        else if (window.sheetNotify) window.sheetNotify(tr("sheet-charting-error-create", "Could not create the chart: {error}", { error: error && error.message ? error.message : "error" }), true);
        return null;
      });
  }

  function insertBar(title) {
    return insertChart({ chart_type: "bar", title: title || null });
  }

  function insertLine(title) {
    return insertChart({ chart_type: "line", title: title || null });
  }

  function insertPie(title) {
    return insertChart({ chart_type: "pie", title: title || null });
  }

  function insertColumn(title) {
    return insertChart({ chart_type: "column", title: title || null });
  }

  function shortText(value) {
    var text = value == null ? "" : String(value);
    return text.length > 40 ? text.slice(0, 37) + "..." : text;
  }

  function updateChartFormPreview(form) {
    if (!form) return;
    var rangeInput = form.querySelector('input[name="data_range"]');
    var labelInput = form.querySelector('input[name="label_range"]');
    var preview = form.querySelector("[data-chart-preview]");
    if (!rangeInput || !preview) return;
    var range = rangeInput.value.trim();
    var hint = form.querySelector("[data-chart-preview-hint]");
    while (preview.firstChild) preview.removeChild(preview.firstChild);
    var Data = window.SheetChartingData;
    if (!range || !Data || typeof Data.bindRange !== "function") {
      if (hint) preview.appendChild(hint);
      return;
    }
    var bound = Data.bindRange(range);
    if (bound.tooLarge) {
      var tooLarge = document.createElement("p");
      tooLarge.className = "gb-chart-preview-hint";
      tooLarge.textContent = form.dataset.chartTooLarge || tr("sheet-charting-status-too-large",
        "This range is too large to chart. Select at most {max} cells.",
        { max: bound.limit || Data.MAX_RANGE_CELLS || 100000 });
      preview.appendChild(tooLarge);
      return;
    }
    var labels = bound.labels;
    if (labelInput && labelInput.value.trim()) {
      var explicitLabels = typeof Data.rangeLabels === "function"
        ? Data.rangeLabels(labelInput.value.trim())
        : (Data.bindRange(labelInput.value.trim()).labels || []);
      if (explicitLabels && explicitLabels.length) labels = explicitLabels;
    }
    var series = (bound.series || []).filter(function (item) {
      return (item.data || []).some(function (value) { return value != null; });
    });
    if (!series.length) {
      var empty = document.createElement("p");
      empty.className = "gb-chart-preview-hint";
      empty.textContent = form.dataset.chartEmpty || "No numeric series found in this range.";
      preview.appendChild(empty);
      return;
    }
    var titleInput = form.querySelector('input[name="title"]');
    var typeInput = form.querySelector('select[name="chart_type"]');
    var def = {
      chart_type: typeInput ? typeInput.value : "bar",
      title: titleInput ? titleInput.value : "",
      data_range: range,
      labels: labels,
      datasets: series.map(function (item) {
        return { label: item.label || "", data: item.data };
      }),
    };
    if (window.SheetCharting && typeof window.SheetCharting.renderSvg === "function") {
      var svgHost = document.createElement("div");
      svgHost.className = "gb-chart-preview-svg";
      svgHost.innerHTML = window.SheetCharting.renderSvg(def, 300, 170);
      preview.appendChild(svgHost);
    }
    var list = document.createElement("ul");
    list.className = "gb-chart-series-list";
    series.forEach(function (item, index) {
      var row = document.createElement("li");
      var label = item.label || tr("sheet-charting-series-number", "Series {n}", { n: index + 1 });
      var values = (item.data || []).map(function (value) {
        return value == null ? "-" : String(value);
      }).join(", ");
      row.textContent = shortText(label) + ": " + shortText(values);
      list.appendChild(row);
    });
    preview.appendChild(list);
  }

  function formStatus(form, message) {
    var status = form.querySelector("[data-chart-status]");
    if (!status) return;
    status.textContent = message || "";
    status.setAttribute("data-state", message ? "error" : "");
  }

  function setFormBusy(form, busy) {
    form.dataset.chartSubmitting = busy ? "true" : "false";
    var submit = form.querySelector("[data-chart-submit]");
    if (submit) {
      submit.disabled = !!busy;
      submit.setAttribute("aria-busy", busy ? "true" : "false");
    }
  }

  function formLiveContext(form) {
    var liveSheet = sheetId();
    var liveWorksheet = wsIndex();
    var boundSheet = form.dataset.boundSheetId || "";
    var boundWorksheet = form.dataset.boundWorksheet;
    if (!isRealId(boundSheet)) {
      boundSheet = isRealId(liveSheet) ? liveSheet : "";
      form.dataset.boundSheetId = boundSheet;
    }
    if (boundWorksheet === undefined || boundWorksheet === "") {
      boundWorksheet = String(liveWorksheet);
      form.dataset.boundWorksheet = boundWorksheet;
    }
    return {
      sheetId: liveSheet,
      worksheetIndex: liveWorksheet,
      boundSheetId: boundSheet,
      boundWorksheet: boundWorksheet,
    };
  }

  function formIsStale(form) {
    var live = formLiveContext(form);
    if (!isRealId(live.sheetId)) return true;
    if (live.boundSheetId !== String(live.sheetId)) return true;
    return Number(live.boundWorksheet) !== Number(live.worksheetIndex);
  }

  function rebindChartForm(form) {
    form.dataset.boundSheetId = isRealId(sheetId()) ? sheetId() : "";
    form.dataset.boundWorksheet = String(wsIndex());
    var rangeInput = form.querySelector('input[name="data_range"]');
    var range = rangeRef(currentSelection());
    if (rangeInput && !rangeInput.value.trim() && range) rangeInput.value = range;
  }

  function showFormRetry(form, message) {
    formStatus(form, message);
    var retry = form.querySelector("[data-chart-retry]");
    if (retry) retry.hidden = false;
  }

  function hideFormRetry(form) {
    var retry = form.querySelector("[data-chart-retry]");
    if (retry) retry.hidden = true;
    formStatus(form, "");
  }

  function submitChartForm(form) {
    if (!form || form.dataset.chartSubmitting === "true") return;
    hideFormRetry(form);
    var rangeInput = form.querySelector('input[name="data_range"]');
    var Data = window.SheetChartingData;
    if (Data && typeof Data.parseRange === "function" && rangeInput && !Data.parseRange(rangeInput.value.trim())) {
      showFormRetry(form, form.dataset.chartInvalid || "Enter a range such as A1:D10.");
      if (rangeInput && rangeInput.focus) rangeInput.focus();
      return;
    }
    if (formIsStale(form)) {
      showFormRetry(form, form.dataset.chartStale || "The active workbook or worksheet changed.");
      return;
    }
    if (typeof form.requestSubmit === "function") form.requestSubmit();
    else if (typeof form.dispatchEvent === "function") form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    else if (window.htmx && typeof window.htmx.trigger === "function") window.htmx.trigger(form, "submit");
  }

  function reloadChartSheet(form) {
    var liveId = form.dataset.boundSheetId || sheetId();
    if (!isRealId(liveId)) return;
    fetch("/api/sheet/load?id=" + encodeURIComponent(liveId), { credentials: "same-origin" })
      .then(function (response) { return response.ok ? response.json() : null; })
      .then(function (sheet) {
        if (!sheet || sheet.error) return;
        window.__LOADED_SHEET = sheet;
        if (window.SheetChartsRender && typeof window.SheetChartsRender.renderAll === "function") {
          window.SheetChartsRender.renderAll();
        } else if (window.SheetCharting && typeof window.SheetCharting.renderAll === "function") {
          window.SheetCharting.renderAll();
        }
        if (window.SheetTabs && typeof window.SheetTabs.render === "function") window.SheetTabs.render();
        else if (window.SheetCore && typeof window.SheetCore.renderTabBar === "function") window.SheetCore.renderTabBar();
      })
      .catch(function () { /* the form is already closed; the next load reconciles */ });
  }

  function tr(key, fallback, params) {
    var text = fallback;
    if (typeof window.gbT === "function") text = window.gbT(key, fallback, params);
    else if (window.SheetI18n && typeof window.SheetI18n.t === "function") text = window.SheetI18n.t(key, fallback, params);
    if (params && typeof params === "object" && text === fallback) {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function chartFormAfterRequest(event, form) {
    if (!form) return;
    setFormBusy(form, false);
    var detail = (event && event.detail) || {};
    if (detail.successful) {
      form.__gbChartSucceeded = true;
      hideFormRetry(form);
      var modal = form.closest ? form.closest(".ss-modal") : null;
      if (modal && modal.parentNode) modal.parentNode.removeChild(modal);
      reloadChartSheet(form);
      return;
    }
    var status = detail.xhr && detail.xhr.status ? Number(detail.xhr.status) : 0;
    var message = form.dataset.chartError || "Could not create the chart. Your entries were kept.";
    if (status === 403) message = form.dataset.chartForbidden || message;
    else if (status === 404 || status === 409) message = form.dataset.chartStale || message;
    else if (status === 400) message = form.dataset.chartInvalid || message;
    showFormRetry(form, message);
  }

  function initChartForm(form) {
    if (!form || form.__gbChartBound) return;
    form.__gbChartBound = true;
    var rangeInput = form.querySelector('input[name="data_range"]');
    if (rangeInput && !rangeInput.value.trim()) {
      var range = rangeRef(currentSelection());
      if (range) rangeInput.value = range;
    }
    rebindChartForm(form);
    form.addEventListener("input", function () { updateChartFormPreview(form); });
    form.addEventListener("change", function () { updateChartFormPreview(form); });
    var retry = form.querySelector("[data-chart-retry]");
    if (retry) {
      retry.addEventListener("click", function () {
        hideFormRetry(form);
        rebindChartForm(form);
        submitChartForm(form);
      });
    }
    form.addEventListener("submit", function (event) {
      if (form.dataset.chartSubmitting === "true") {
        event.preventDefault();
        event.stopPropagation();
      }
    }, true);
    updateChartFormPreview(form);
  }

  document.addEventListener("htmx:configRequest", function (event) {
    var detail = event.detail || {};
    var elt = detail.elt;
    if (!elt || elt.id !== "chart-form") return;
    var form = elt;
    initChartForm(form);
    var parameters = detail.parameters || {};
    var rangeInput = form.querySelector('input[name="data_range"]');
    if (window.SheetChartingData && rangeInput && !window.SheetChartingData.parseRange(rangeInput.value.trim())) {
      if (event.preventDefault) event.preventDefault();
      showFormRetry(form, form.dataset.chartInvalid || "Enter a range such as A1:D10.");
      if (rangeInput.focus) rangeInput.focus();
      return;
    }
    if (formIsStale(form)) {
      if (event.preventDefault) event.preventDefault();
      showFormRetry(form, form.dataset.chartStale || "The active workbook or worksheet changed.");
      return;
    }
    var live = formLiveContext(form);
    if (isRealId(live.sheetId)) {
      parameters.id = live.sheetId;
      form.dataset.boundSheetId = live.sheetId;
    }
    parameters.worksheet_index = live.worksheetIndex;
    hideFormRetry(form);
  });

  document.addEventListener("htmx:beforeRequest", function (event) {
    var elt = event.detail && event.detail.elt;
    if (!elt || elt.id !== "chart-form") return;
    if (elt.dataset.chartSubmitting === "true") {
      if (event.preventDefault) event.preventDefault();
      return;
    }
    setFormBusy(elt, true);
  });

  document.addEventListener("htmx:afterRequest", function (event) {
    var elt = event.detail && event.detail.elt;
    if (elt && elt.id === "chart-form") chartFormAfterRequest(event, elt);
  });

  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    var form = target && target.querySelector ? target.querySelector("#chart-form") : null;
    if (!form) form = document.getElementById("chart-form");
    if (form) initChartForm(form);
  });

  function scanChartForm() {
    var form = document.getElementById("chart-form");
    if (form) initChartForm(form);
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", scanChartForm);
  else scanChartForm();

  window.gbSheetChartFormAfterRequest = chartFormAfterRequest;
  window.SheetCharts = {
    currentRange: function () { return rangeRef(currentSelection()); },
    currentSheetId: sheetId,
    currentWorksheetIndex: wsIndex,
    insertChart: insertChart,
    insertBar: insertBar,
    insertLine: insertLine,
    insertPie: insertPie,
    insertColumn: insertColumn,
    rangeRef: rangeRef,
  };
})();
