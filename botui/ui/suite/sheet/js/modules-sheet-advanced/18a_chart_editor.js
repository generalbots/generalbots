"use strict";
window.SheetChartEditor = (function () {
  function t(key, fallback, params) {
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

  function field(labelText, control) {
    const row = document.createElement("label");
    row.className = "ss-charting-field";
    row.style.cssText = "display:block;margin-bottom:8px;";
    const span = document.createElement("span");
    span.textContent = labelText;
    span.style.cssText = "display:block;font-size: var(--id-text-xs);color:var(--sheet-fg,var(--id-ink));margin-bottom:3px;";
    control.style.cssText =
      "width:100%;box-sizing:border-box;padding:5px 7px;border-radius: var(--id-radius-sm);" +
      "border:1px solid var(--sheet-border,var(--id-line));background:var(--sheet-bg,var(--id-paper));" +
      "color:var(--sheet-fg,var(--id-ink));font:var(--id-text-sm)/1.3 var(--id-font-sans,system-ui,sans-serif);";
    row.appendChild(span);
    row.appendChild(control);
    return row;
  }

  function input(type, id, value) {
    const control = document.createElement("input");
    control.type = type;
    control.id = id;
    if (value != null) control.value = value;
    return control;
  }

  function select(id, options, selected) {
    const control = document.createElement("select");
    control.id = id;
    options.forEach(function (pair) {
      const option = document.createElement("option");
      option.value = pair[0];
      option.textContent = t(pair[1], pair[2]);
      if (pair[0] === selected) option.selected = true;
      control.appendChild(option);
    });
    return control;
  }

  function initialSeries(chart) {
    const datasets = Array.isArray(chart.datasets) ? chart.datasets : [];
    const definitions = chart.definition && Array.isArray(chart.definition.series) ? chart.definition.series : [];
    const count = Math.max(datasets.length, definitions.length);
    const out = [];
    for (let i = 0; i < count; i += 1) {
      const dataset = datasets[i] || {};
      const definition = definitions[i] || {};
      out.push({
        label: dataset.label != null ? String(dataset.label) : String(definition.name || ""),
        values: String(definition.values_ref || ""),
        color: String(dataset.color || "#2563eb"),
        type: String(dataset.type || "auto"),
        axis: String(dataset.axis || "primary"),
        format: String(dataset.format || ""),
      });
    }
    return out;
  }

  function open(chart, anchorEl, onApply) {
    const existing = document.getElementById("ss-chart-editor");
    if (existing) {
      if (typeof existing.__close === "function") existing.__close(false);
      else existing.remove();
    }
    const restoreFocus = document.activeElement;
    const original = {
      chart_type: chart.chart_type || "bar",
      title: chart.title || "",
      data_range: chart.data_range || "",
      label_range: chart.label_range || "",
    };
    const originalOptions = chart.options || {};

    const box = document.createElement("div");
    box.id = "ss-chart-editor";
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-modal", "true");
    box.setAttribute("aria-label", t("sheet-charting-edit-title", "Edit chart"));
    box.tabIndex = -1;
    box.style.cssText =
      "position:fixed;z-index:var(--z-overlay);width:min(520px,92vw);max-height:84vh;overflow:auto;padding:14px;border-radius: var(--id-radius-sm);" +
      "background:var(--sheet-bg-elevated,var(--id-ink));color:var(--sheet-fg,var(--id-gray-100));" +
      "border:1px solid var(--sheet-border,var(--id-ink));box-shadow:0 10px 30px color-mix(in srgb, var(--id-ink) 45%, transparent);" +
      "font:13px system-ui,sans-serif;";

    const titleInput = input("text", "ssChartTitle", chart.title || "");
    const typeOptions = [["bar", "sheet-charting-type-bar", "Bar"], ["column", "sheet-charting-type-column", "Column"], ["line", "sheet-charting-type-line", "Line"], ["area", "sheet-charting-type-area", "Area"], ["pie", "sheet-charting-type-pie", "Pie"], ["scatter", "sheet-charting-type-scatter", "Scatter"]];
    const typeSelect = select("ssChartType", typeOptions, original.chart_type);
    if (!typeOptions.some(function (pair) { return pair[0] === original.chart_type; })) {
      const option = document.createElement("option");
      option.value = original.chart_type;
      option.textContent = t("sheet-charting-type-" + original.chart_type, original.chart_type);
      option.selected = true;
      typeSelect.appendChild(option);
    }
    const rangeInput = input("text", "ssChartRange", chart.data_range || "");
    rangeInput.placeholder = "A1:B11";
    const labelInput = input("text", "ssChartLabelRange", chart.label_range || "");
    labelInput.placeholder = "A2:A11";

    const pane = document.createElement("div");
    pane.className = "ss-charting-data-pane";
    const paneTitle = document.createElement("h3");
    paneTitle.className = "ss-charting-pane-title";
    paneTitle.textContent = t("sheet-charting-data-pane", "Chart data");
    pane.appendChild(paneTitle);
    const backing = document.createElement("p");
    backing.className = "ss-charting-backing";
    backing.textContent = chart.id
      ? t("sheet-charting-backing-workbook", "Workbook-backed chart — unsupported edits are disclosed before saving.")
      : t("sheet-charting-backing-local", "Local only — this chart is not stored in the workbook package yet.");
    pane.appendChild(backing);

    const seriesList = document.createElement("div");
    seriesList.id = "ssChartSeriesList";
    seriesList.className = "ss-charting-series-list";
    const series = initialSeries(chart);
    series.forEach(function (item, index) {
      const row = document.createElement("div");
      row.className = "ss-charting-series-row ss-chart-series-row";
      row.setAttribute("data-series-index", String(index));
      const name = input("text", "ssChartSeriesLabel" + index, item.label);
      name.className = "ss-charting-series-label";
      name.setAttribute("aria-label", t("sheet-charting-series-name", "Series name"));
      const values = input("text", "ssChartSeriesRange" + index, item.values);
      values.className = "ss-charting-series-values";
      values.placeholder = "B2:B3";
      values.setAttribute("aria-label", t("sheet-charting-series-range", "Y values range"));
      const color = input("color", "ssChartSeriesColor" + index, item.color);
      color.className = "ss-charting-series-color";
      color.setAttribute("aria-label", t("sheet-charting-series-color", "Series color"));
      const type = select("ssChartSeriesType" + index, [
        ["auto", "sheet-charting-series-type-auto", "Series type: auto"],
        ["bar", "sheet-charting-type-bar", "Bar"],
        ["column", "sheet-charting-type-column", "Column"],
        ["line", "sheet-charting-type-line", "Line"],
        ["area", "sheet-charting-type-area", "Area"],
        ["scatter", "sheet-charting-type-scatter", "Scatter"],
      ], item.type);
      type.className = "ss-charting-series-type";
      type.setAttribute("aria-label", t("sheet-charting-series-type", "Series type"));
      const axis = select("ssChartSeriesAxis" + index, [
        ["primary", "sheet-charting-axis-primary", "Primary axis"],
        ["secondary", "sheet-charting-secondary-axis", "Secondary axis"],
      ], item.axis);
      axis.className = "ss-charting-series-axis";
      axis.setAttribute("aria-label", t("sheet-charting-series-axis", "Series axis"));
      const format = input("text", "ssChartSeriesFormat" + index, item.format);
      format.className = "ss-charting-series-format";
      format.placeholder = "#,##0.0";
      format.setAttribute("aria-label", t("sheet-charting-series-format", "Series number format"));
      row.appendChild(name);
      row.appendChild(values);
      row.appendChild(color);
      row.appendChild(type);
      row.appendChild(axis);
      row.appendChild(format);
      seriesList.appendChild(row);
    });
    pane.appendChild(field(t("sheet-charting-data-pane", "Series"), seriesList));

    const styleRow = document.createElement("div");
    styleRow.className = "ss-charting-style-row";
    const legendSelect = select("ssChartLegend", [
      ["auto", "sheet-charting-legend-auto", "Legend: auto"],
      ["top", "sheet-charting-legend-top", "Legend: top"],
      ["right", "sheet-charting-legend-right", "Legend: right"],
      ["bottom", "sheet-charting-legend-bottom", "Legend: bottom"],
      ["left", "sheet-charting-legend-left", "Legend: left"],
      ["none", "sheet-charting-legend-none", "Legend: hidden"],
    ], originalOptions.legend || originalOptions.legend_position || "auto");
    const dataLabelsToggle = input("checkbox", "ssChartDataLabels");
    dataLabelsToggle.checked = !!originalOptions.dataLabels;
    const dataLabelsWrap = document.createElement("label");
    dataLabelsWrap.appendChild(dataLabelsToggle);
    dataLabelsWrap.appendChild(document.createTextNode(" " + t("sheet-charting-data-labels", "Data labels")));
    const xTitleInput = input("text", "ssChartXTitle", originalOptions.xTitle || originalOptions.x_axis_title || "");
    const yTitleInput = input("text", "ssChartYTitle", originalOptions.yTitle || originalOptions.y_axis_title || "");
    const axisUnitInput = input("text", "ssChartAxisUnit", originalOptions.axisUnit || "");
    axisUnitInput.className = "ss-charting-axis-unit";
    axisUnitInput.setAttribute("aria-label", t("sheet-charting-axis-unit", "Axis units"));
    const formatInput = input("text", "ssChartNumberFormat", originalOptions.numberFormat || "");
    const missingSelect = select("ssChartMissing", [
      ["gap", "sheet-charting-missing-gap", "Missing values: gap"],
      ["zero", "sheet-charting-missing-zero", "Missing values: zero"],
      ["connect", "sheet-charting-missing-connect", "Missing values: connect"],
    ], originalOptions.missing || "gap");
    const minInput = input("number", "ssChartMin", originalOptions.min != null ? originalOptions.min : "");
    const maxInput = input("number", "ssChartMax", originalOptions.max != null ? originalOptions.max : "");
    styleRow.appendChild(legendSelect);
    styleRow.appendChild(dataLabelsWrap);
    styleRow.appendChild(xTitleInput);
    styleRow.appendChild(yTitleInput);
    styleRow.appendChild(formatInput);
    styleRow.appendChild(missingSelect);
    pane.appendChild(styleRow);
    pane.appendChild(field(t("sheet-charting-axis-unit", "Axis units"), axisUnitInput));
    const bounds = document.createElement("div");
    bounds.className = "ss-charting-bounds";
    bounds.appendChild(field(t("sheet-charting-min", "Minimum bound"), minInput));
    bounds.appendChild(field(t("sheet-charting-max", "Maximum bound"), maxInput));
    pane.appendChild(bounds);

    const status = document.createElement("p");
    status.id = "ssChartStatus";
    status.className = "ss-charting-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");

    const actions = document.createElement("div");
    actions.style.cssText = "display:flex;gap:8px;justify-content:flex-end;margin-top:10px;";
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.textContent = t("sheet-charting-cancel", "Cancel");
    cancel.setAttribute("data-i18n", "sheet-charting-cancel");
    cancel.style.cssText =
      "padding:5px 12px;border-radius: var(--id-radius-sm);border:1px solid var(--sheet-border,var(--id-ink));" +
      "background:transparent;color:var(--sheet-fg,var(--id-gray-100));cursor:pointer;";
    const save = document.createElement("button");
    save.type = "button";
    save.textContent = t("sheet-charting-apply", "Apply");
    save.setAttribute("data-i18n", "sheet-charting-apply");
    save.id = "ssChartApply";
    save.style.cssText =
      "padding:5px 12px;border-radius: var(--id-radius-sm);border:1px solid var(--id-success);background:var(--id-success);" +
      "color:var(--id-surface-solid);cursor:pointer;";

    actions.appendChild(cancel);
    actions.appendChild(save);
    box.appendChild(field(t("sheet-charting-editor-title", "Title"), titleInput));
    box.appendChild(field(t("sheet-charting-editor-type", "Type"), typeSelect));
    box.appendChild(field(t("sheet-charting-editor-data-range", "Data range"), rangeInput));
    box.appendChild(field(t("sheet-charting-editor-category-range", "Category range"), labelInput));
    box.appendChild(pane);
    box.appendChild(status);
    box.appendChild(actions);
    document.body.appendChild(box);

    function unsupportedState() {
      const rows = Array.prototype.map.call(seriesList.querySelectorAll(".ss-charting-series-row"), function (row) {
        const value = function (selector) {
          const element = row.querySelector(selector);
          return element ? element.value : "";
        };
        return {
          label: value(".ss-charting-series-label"),
          values: value(".ss-charting-series-values"),
          color: value(".ss-charting-series-color"),
          type: value(".ss-charting-series-type"),
          axis: value(".ss-charting-series-axis"),
          format: value(".ss-charting-series-format"),
        };
      });
      return JSON.stringify({
        options: {
          legend: legendSelect.value,
          dataLabels: dataLabelsToggle.checked,
          xTitle: xTitleInput.value,
          yTitle: yTitleInput.value,
          axisUnit: axisUnitInput.value,
          numberFormat: formatInput.value,
          missing: missingSelect.value,
          min: minInput.value,
          max: maxInput.value,
        },
        series: rows,
      });
    }

    const initialUnsupported = unsupportedState();
    const clearRefusal = function () {
      box.removeAttribute("data-unsupported-edits");
      status.removeAttribute("data-state");
      status.textContent = "";
    };
    box.addEventListener("input", clearRefusal);
    box.addEventListener("change", clearRefusal);

    const rect = anchorEl && anchorEl.getBoundingClientRect
      ? anchorEl.getBoundingClientRect()
      : { left: 40, top: 40, bottom: 40 };
    const top = Math.min(window.innerHeight - box.offsetHeight - 10, rect.bottom + 6);
    const left = Math.min(window.innerWidth - box.offsetWidth - 10, Math.max(10, rect.left));
    box.style.top = Math.max(10, top) + "px";
    box.style.left = Math.max(10, left) + "px";

    const focusables = function () {
      return Array.prototype.slice.call(box.querySelectorAll("button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled])"))
        .filter(function (element) { return element.offsetParent !== null; });
    };
    const close = function (restore) {
      box.remove();
      document.removeEventListener("pointerdown", dismiss, true);
      document.removeEventListener("keydown", onKey, true);
      const target = restore === false ? null : (anchorEl && (anchorEl.isConnected === undefined || anchorEl.isConnected) ? anchorEl : restoreFocus);
      if (target && typeof target.focus === "function") target.focus();
    };
    const dismiss = function (event) {
      if (!box.contains(event.target)) close();
    };
    const onKey = function (event) {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        close();
        return;
      }
      if (event.key !== "Tab") return;
      const list = focusables();
      if (!list.length) return;
      const first = list[0], last = list[list.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    };
    cancel.addEventListener("click", function () { close(); });
    save.addEventListener("click", function () {
      if (unsupportedState() !== initialUnsupported) {
        const refusal = t("sheet-charting-unsupported-edits",
          "This workbook-backed chart cannot save series, style, axis units, bounds or analysis changes yet. Supported edits are title, type, data range and category range. No changes were saved.");
        status.textContent = refusal;
        status.setAttribute("data-state", "error");
        box.setAttribute("data-unsupported-edits", "true");
        if (window.sheetNotify) window.sheetNotify(refusal, true);
        return;
      }
      const changes = {};
      const nextTitle = titleInput.value;
      const nextType = typeSelect.value;
      const nextRange = rangeInput.value.trim();
      const nextLabel = labelInput.value.trim();
      if (nextRange && nextRange !== original.data_range.trim()) {
        const Data = window.SheetChartingData;
        if (!Data || typeof Data.parseRange !== "function" || !Data.parseRange(nextRange)) {
          const invalid = t("sheet-charting-status-invalid-range", "Enter a range such as A1:D10.");
          status.textContent = invalid;
          status.setAttribute("data-state", "error");
          box.setAttribute("data-invalid-range", "true");
          if (window.sheetNotify) window.sheetNotify(invalid, true);
          return;
        }
      }
      if (nextTitle !== original.title) changes.title = nextTitle;
      if (nextType !== original.chart_type) changes.chart_type = nextType;
      if (nextRange && nextRange !== original.data_range.trim()) changes.data_range = nextRange;
      if (nextLabel !== original.label_range.trim()) changes.label_range = nextLabel;
      close();
      if (typeof onApply === "function" && Object.keys(changes).length) onApply(changes);
    });
    box.__close = close;
    document.addEventListener("pointerdown", dismiss, true);
    document.addEventListener("keydown", onKey, true);
    titleInput.focus();
  }


  return { open: open };
})();
