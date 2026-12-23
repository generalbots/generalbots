"use strict";

(function () {
  const t = window.SheetCharting ? window.SheetCharting.t : function (key, fallback) { return fallback; };
  const TYPES = [
    "waterfall", "histogram", "pareto", "box", "heatmap", "treemap",
    "sunburst", "combo", "stacked-bar", "stacked-column", "clustered-bar", "clustered-column",
  ];
  const HIERARCHY = { heatmap: true, treemap: true, sunburst: true };

  function sheetNames() {
    const sheet = window.__LOADED_SHEET;
    if (sheet && Array.isArray(sheet.worksheets) && sheet.worksheets.length) {
      return sheet.worksheets.map(function (ws, index) {
        return { name: ws && ws.name ? String(ws.name) : ("Sheet" + (index + 1)), index: index };
      });
    }
    return [{ name: "Sheet1", index: 0 }];
  }
  function activeSheetName() {
    const list = sheetNames();
    let index = 0;
    try {
      if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") index = Number(window.SheetCore.wsIndex()) || 0;
      else index = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10) || 0;
    } catch (error) { index = 0; }
    return (list[index] || list[0] || { name: "Sheet1" }).name;
  }
  function quoteSheet(name) {
    return "'" + String(name || "").replace(/'/g, "''") + "'";
  }
  function applySheet(text, sheetName) {
    const raw = String(text || "").trim();
    if (!raw || raw.indexOf("!") >= 0 || !sheetName || sheetName === activeSheetName()) return raw;
    return quoteSheet(sheetName) + "!" + raw;
  }
  function colName(index) {
    let n = Number(index) + 1;
    let out = "";
    while (n > 0) {
      const r = (n - 1) % 26;
      out = String.fromCharCode(65 + r) + out;
      n = Math.floor((n - 1) / 26);
    }
    return out;
  }
  function columnRange(text, sheetName, columnIndex) {
    const parsed = window.SheetChartingData && window.SheetChartingData.parseRange
      ? window.SheetChartingData.parseRange(String(text || "").replace(/^[^!]+!/, ""))
      : null;
    if (!parsed) return "";
    const col = colName(columnIndex);
    return applySheet(col + (parsed.start.row + 1) + ":" + col + (parsed.end.row + 1), sheetName);
  }
  function transposeBound(bound) {
    const labels = bound.labels || [];
    const series = bound.series || [];
    if (!series.length) return bound;
    const nextSeries = labels.map(function (labelText, rowIndex) {
      return {
        label: labelText || ("Row " + (rowIndex + 1)),
        data: series.map(function (item) { return item.data ? item.data[rowIndex] : null; })
      };
    });
    return {
      labels: series.map(function (item, index) { return item.label || ("Series " + (index + 1)); }),
      series: nextSeries
    };
  }

  function label(key, fallback, params) {
    let text = t(key, fallback, params);
    if (params && typeof params === "object" && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function defaultPosition(rangeText) {
    const parsed = window.SheetChartingData && window.SheetChartingData.parseRange
      ? window.SheetChartingData.parseRange(rangeText)
      : null;
    if (!parsed) return { row: 1, col: 1, width: 320, height: 200 };
    let col = parsed.end.col + 2;
    let row = parsed.start.row;
    if (col > 12) {
      col = parsed.start.col;
      row = parsed.end.row + 2;
    }
    return { row: row, col: col, width: 320, height: 200 };
  }

  function hasNumbers(definition) {
    const datasets = definition && definition.datasets ? definition.datasets : [];
    return datasets.some(function (series) {
      return (series.data || []).some(function (value) { return Number.isFinite(value); });
    });
  }

  function field(labelKey, fallback, control) {
    const row = document.createElement("label");
    row.className = "ss-charting-field";
    const caption = document.createElement("span");
    caption.textContent = label(labelKey, fallback);
    caption.setAttribute("data-i18n", labelKey);
    control.style.width = "100%";
    row.appendChild(caption);
    row.appendChild(control);
    return row;
  }

  function input(type, id, value) {
    const element = document.createElement("input");
    element.type = type;
    element.id = id;
    if (value != null) element.value = value;
    return element;
  }

  function select(id, options, selected) {
    const element = document.createElement("select");
    element.id = id;
    options.forEach(function (entry) {
      const option = document.createElement("option");
      option.value = entry.value;
      option.textContent = label(entry.key, entry.fallback);
      if (entry.value === selected) option.selected = true;
      element.appendChild(option);
    });
    return element;
  }

  function button(textKey, fallback, className) {
    const element = document.createElement("button");
    element.type = "button";
    element.className = className || "";
    element.textContent = label(textKey, fallback);
    element.setAttribute("data-i18n", textKey);
    return element;
  }

  function closeDialog(dialog, restore, onKey, onDown) {
    if (!dialog.isConnected) return;
    document.removeEventListener("keydown", onKey, true);
    document.removeEventListener("pointerdown", onDown, true);
    dialog.remove();
    if (restore && restore.isConnected && typeof restore.focus === "function") restore.focus();
  }

  function open(existing, anchor) {
    const previous = window.SheetChartingPicker && window.SheetChartingPicker.dialog;
    if (previous && previous.isConnected) previous.remove();
    const restore = document.activeElement;
    const source = existing || {};
    const dialog = document.createElement("div");
    dialog.className = "ss-charting-dialog";
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    dialog.setAttribute("aria-labelledby", "ss-charting-dialog-title");
    dialog.tabIndex = -1;

    const heading = document.createElement("h2");
    heading.id = "ss-charting-dialog-title";
    heading.textContent = label("sheet-charting-title", "Advanced charts");
    heading.setAttribute("data-i18n", "sheet-charting-title");
    const close = button("sheet-charting-close", "Close", "ss-charting-close");
    close.setAttribute("aria-label", label("sheet-charting-close", "Close"));
    const header = document.createElement("div");
    header.className = "ss-charting-header";
    header.appendChild(heading);
    header.appendChild(close);
    dialog.appendChild(header);

    const body = document.createElement("div");
    body.className = "ss-charting-body";
    const chooser = document.createElement("div");
    chooser.className = "ss-charting-types";
    chooser.setAttribute("role", "radiogroup");
    chooser.setAttribute("aria-label", label("sheet-charting-type", "Chart type"));
    let selectedType = source.chart_type && TYPES.indexOf(source.chart_type) >= 0 ? source.chart_type : TYPES[0];
    const typeButtons = [];
    TYPES.forEach(function (type) {
      const option = button("sheet-charting-type-" + type, type, "ss-charting-type-btn");
      option.setAttribute("role", "radio");
      option.setAttribute("aria-checked", type === selectedType ? "true" : "false");
      option.dataset.type = type;
      chooser.appendChild(option);
      typeButtons.push(option);
    });
    body.appendChild(chooser);

    const sourceSheet = source.sheet || activeSheetName();
    const sheetOptions = sheetNames();
    const dataPane = document.createElement("div");
    dataPane.className = "ss-charting-data-pane";
    const paneTitle = document.createElement("h3");
    paneTitle.className = "ss-charting-pane-title";
    paneTitle.textContent = label("sheet-charting-data-pane", "Chart data");
    dataPane.appendChild(paneTitle);
    const backing = document.createElement("p");
    backing.id = "ss-charting-backing-warning";
    backing.className = "ss-charting-backing";
    backing.textContent = source.id
      ? label("sheet-charting-backing-workbook", "Workbook-backed chart — unsupported edits are disclosed before saving.")
      : label("sheet-charting-backing-local", "Local only — this chart is not stored in the workbook package yet.");
    dataPane.appendChild(backing);

    const sourceRow = document.createElement("div");
    sourceRow.className = "ss-charting-source-row";
    const sheetSelect = select("ss-charting-sheet-select", sheetOptions.map(function (item) {
      return { value: item.name, key: "sheet-charting-sheet-" + item.index, fallback: item.name };
    }), sourceSheet);
    sourceRow.appendChild(field("sheet-charting-source-sheet", "Source sheet", sheetSelect));
    const categoryWrap = document.createElement("div");
    const categoryLabel = document.createElement("span");
    categoryLabel.textContent = label("sheet-charting-category-range", "Category / X range");
    const categoryInput = input("text", "ss-charting-category-range", source.label_range || "");
    categoryInput.placeholder = "A1:A3";
    categoryWrap.appendChild(categoryLabel);
    categoryWrap.appendChild(categoryInput);
    sourceRow.appendChild(categoryWrap);
    dataPane.appendChild(sourceRow);

    const toggles = document.createElement("div");
    toggles.className = "ss-charting-toggles";
    const headerToggle = input("checkbox", "ss-charting-header-toggle");
    headerToggle.checked = !(source.options && source.options.header === false);
    const headerWrap = document.createElement("label");
    headerWrap.appendChild(headerToggle);
    headerWrap.appendChild(document.createTextNode(" " + label("sheet-charting-header-row", "First row is headers")));
    const labelToggle = input("checkbox", "ss-charting-label-col-toggle");
    labelToggle.checked = !(source.options && source.options.labelColumn === false);
    const labelWrap = document.createElement("label");
    labelWrap.appendChild(labelToggle);
    labelWrap.appendChild(document.createTextNode(" " + label("sheet-charting-label-column", "First column is categories")));
    const transposeBtn = button("sheet-charting-transpose", "Switch rows / columns", "ss-charting-transpose");
    transposeBtn.id = "ss-charting-transpose";
    toggles.appendChild(headerWrap);
    toggles.appendChild(labelWrap);
    toggles.appendChild(transposeBtn);
    dataPane.appendChild(toggles);

    const styleRow = document.createElement("div");
    styleRow.className = "ss-charting-style-row";
    const legendSelect = select("ss-charting-legend-select", [
      { value: "auto", key: "sheet-charting-legend-auto", fallback: "Legend: auto" },
      { value: "top", key: "sheet-charting-legend-top", fallback: "Legend: top" },
      { value: "right", key: "sheet-charting-legend-right", fallback: "Legend: right" },
      { value: "bottom", key: "sheet-charting-legend-bottom", fallback: "Legend: bottom" },
      { value: "left", key: "sheet-charting-legend-left", fallback: "Legend: left" },
      { value: "none", key: "sheet-charting-legend-none", fallback: "Legend: hidden" }
    ], (source.options && source.options.legend) || "auto");
    const dataLabelsToggle = input("checkbox", "ss-charting-data-labels");
    dataLabelsToggle.checked = !!(source.options && source.options.dataLabels);
    const dataLabelsWrap = document.createElement("label");
    dataLabelsWrap.appendChild(dataLabelsToggle);
    dataLabelsWrap.appendChild(document.createTextNode(" " + label("sheet-charting-data-labels", "Data labels")));
    const xTitleInput = input("text", "ss-charting-x-title", (source.options && source.options.xTitle) || "");
    const yTitleInput = input("text", "ss-charting-y-title", (source.options && source.options.yTitle) || "");
    const formatInput = input("text", "ss-charting-number-format", (source.options && source.options.numberFormat) || "");
    const missingSelect = select("ss-charting-missing-select", [
      { value: "gap", key: "sheet-charting-missing-gap", fallback: "Missing values: gap" },
      { value: "zero", key: "sheet-charting-missing-zero", fallback: "Missing values: zero" },
      { value: "connect", key: "sheet-charting-missing-connect", fallback: "Missing values: connect" }
    ], (source.options && source.options.missing) || "gap");
    styleRow.appendChild(legendSelect);
    styleRow.appendChild(dataLabelsWrap);
    styleRow.appendChild(xTitleInput);
    styleRow.appendChild(yTitleInput);
    styleRow.appendChild(formatInput);
    styleRow.appendChild(missingSelect);
    dataPane.appendChild(styleRow);

    const seriesList = document.createElement("div");
    seriesList.id = "ss-charting-series-list";
    seriesList.className = "ss-charting-series-list";
    dataPane.appendChild(seriesList);
    const addSeriesBtn = button("sheet-charting-add-series", "Add series", "ss-charting-add-series");
    addSeriesBtn.id = "ss-charting-add-series";
    dataPane.appendChild(addSeriesBtn);

    const previewTable = document.createElement("div");
    previewTable.id = "ss-charting-data-preview";
    previewTable.className = "ss-charting-data-preview";
    dataPane.appendChild(previewTable);
    const rangeBadge = document.createElement("p");
    rangeBadge.id = "ss-charting-range-badge";
    rangeBadge.className = "ss-charting-range-badge";
    dataPane.appendChild(rangeBadge);
    body.appendChild(dataPane);

    let seriesConfig = Array.isArray(source.seriesConfig) ? source.seriesConfig.map(function (item) {
      return { label: String(item.label || ""), values: String(item.values || ""), color: String(item.color || "") };
    }) : null;
    let seriesDirty = false;
    let transposed = !!(source.options && source.options.transposed);
    let currentBound = { labels: [], series: [] };

    function seriesHeader(index) {
      return columnRange(rangeInput.value, sheetSelect.value, (function () {
        const parsed = window.SheetChartingData.parseRange(String(rangeInput.value || "").replace(/^[^!]+!/, ""));
        if (!parsed) return 0;
        return parsed.start.col + ((labelToggle.checked && parsed.end.col > parsed.start.col) ? 1 : 0) + index;
      })());
    }

    function computeBound() {
      const effectiveRange = applySheet(rangeInput.value, sheetSelect.value);
      const options = { header: headerToggle.checked, labelColumn: labelToggle.checked };
      let bound = window.SheetChartingData.bindRange(effectiveRange, options);
      if (categoryInput.value.trim()) {
        bound.labels = window.SheetChartingData.rangeLabels(applySheet(categoryInput.value, sheetSelect.value));
      }
      if (seriesConfig && (seriesDirty || seriesConfig.length)) {
        const resolved = seriesConfig.map(function (item, index) {
          const ref = applySheet(item.values, sheetSelect.value);
          let data = [];
          if (ref && window.SheetChartingData.parseSeriesRange(ref)) {
            data = window.SheetChartingData.seriesRangeValues ? window.SheetChartingData.seriesRangeValues(ref) : [];
          }
          if (!data.length && bound.series[index] && bound.series[index].data) data = bound.series[index].data.slice();
          return { label: item.label || bound.series[index] && bound.series[index].label || ("Series " + (index + 1)), data: data, color: item.color || "" };
        });
        if (resolved.some(function (item) { return item.data.some(function (v) { return v != null; }); })) {
          bound = { range: effectiveRange, labels: bound.labels || [], series: resolved };
        }
      }
      if (transposed) bound = transposeBound(bound);
      return bound;
    }

    function renderSeriesList() {
      seriesList.innerHTML = "";
      (seriesConfig || []).forEach(function (item, index) {
        const row = document.createElement("div");
        row.className = "ss-charting-series-row";
        row.setAttribute("data-series-index", String(index));
        const nameInput = input("text", "ss-charting-series-label-" + index, item.label || "");
        nameInput.className = "ss-charting-series-label";
        nameInput.setAttribute("aria-label", label("sheet-charting-series-name", "Series name"));
        const valuesInput = input("text", "ss-charting-series-values-" + index, item.values || "");
        valuesInput.className = "ss-charting-series-values";
        valuesInput.placeholder = "B2:B3";
        valuesInput.setAttribute("aria-label", label("sheet-charting-series-range", "Y values range"));
        const colorInput = input("color", "ss-charting-series-color-" + index, item.color || "#2563eb");
        colorInput.className = "ss-charting-series-color";
        colorInput.setAttribute("aria-label", label("sheet-charting-series-color", "Series color"));
        const up = button("sheet-charting-series-up", "Up", "ss-charting-series-move");
        up.setAttribute("data-direction", "-1");
        up.disabled = index === 0;
        const down = button("sheet-charting-series-down", "Down", "ss-charting-series-move");
        down.setAttribute("data-direction", "1");
        down.disabled = index === (seriesConfig.length - 1);
        const remove = button("sheet-charting-series-remove", "Remove", "ss-charting-series-remove");
        remove.setAttribute("data-remove", String(index));
        row.appendChild(nameInput);
        row.appendChild(valuesInput);
        row.appendChild(colorInput);
        row.appendChild(up);
        row.appendChild(down);
        row.appendChild(remove);
        seriesList.appendChild(row);
      });
    }

    function updateSeriesConfigFromDom() {
      if (!seriesConfig) return;
      Array.prototype.forEach.call(seriesList.querySelectorAll(".ss-charting-series-row"), function (row) {
        const index = parseInt(row.getAttribute("data-series-index"), 10);
        if (!seriesConfig[index]) return;
        const labelInput = row.querySelector(".ss-charting-series-label");
        const valuesInput = row.querySelector(".ss-charting-series-values");
        const colorInput = row.querySelector(".ss-charting-series-color");
        if (labelInput) seriesConfig[index].label = labelInput.value;
        if (valuesInput) seriesConfig[index].values = valuesInput.value;
        if (colorInput) seriesConfig[index].color = colorInput.value;
      });
    }

    function renderDataPreview(bound) {
      previewTable.innerHTML = "";
      const table = document.createElement("table");
      table.className = "ss-charting-preview-table";
      const caption = document.createElement("caption");
      caption.textContent = label("sheet-charting-data-preview", "Names and values preview");
      table.appendChild(caption);
      const head = document.createElement("thead");
      const htr = document.createElement("tr");
      const labelTh = document.createElement("th");
      labelTh.textContent = label("sheet-charting-column-label", "Label");
      htr.appendChild(labelTh);
      (bound.series || []).forEach(function (item) {
        const th = document.createElement("th");
        th.textContent = item.label || label("sheet-charting-value", "Value");
        htr.appendChild(th);
      });
      head.appendChild(htr);
      table.appendChild(head);
      const tbody = document.createElement("tbody");
      (bound.labels || []).forEach(function (labelText, rowIndex) {
        const tr = document.createElement("tr");
        const th = document.createElement("th");
        th.textContent = labelText;
        tr.appendChild(th);
        (bound.series || []).forEach(function (item) {
          const td = document.createElement("td");
          const value = item.data ? item.data[rowIndex] : null;
          td.textContent = value == null ? "" : String(value);
          tr.appendChild(td);
        });
        tbody.appendChild(tr);
      });
      table.appendChild(tbody);
      previewTable.appendChild(table);
      rangeBadge.textContent = label("sheet-charting-range-highlight", "Selected range: {range}", { range: bound.range || rangeInput.value || "" });
    }

    sheetSelect.addEventListener("change", function () { seriesConfig = null; seriesDirty = false; refresh(); });
    headerToggle.addEventListener("change", function () { seriesDirty = false; seriesConfig = null; refresh(); });
    labelToggle.addEventListener("change", function () { seriesDirty = false; seriesConfig = null; refresh(); });
    transposeBtn.addEventListener("click", function () { transposed = !transposed; refresh(); });
    addSeriesBtn.addEventListener("click", function () {
      updateSeriesConfigFromDom();
      if (!seriesConfig) seriesConfig = (currentBound.series || []).map(function (item) { return { label: item.label || "", values: "", color: "" }; });
      const index = seriesConfig.length;
      seriesConfig.push({ label: "Series " + (index + 1), values: seriesHeader(index), color: "" });
      seriesDirty = true;
      renderSeriesList();
      refresh();
    });
    seriesList.addEventListener("click", function (event) {
      const target = event.target && event.target.closest ? event.target.closest("button") : null;
      if (!target) return;
      updateSeriesConfigFromDom();
      const row = target.closest(".ss-charting-series-row");
      const index = row ? parseInt(row.getAttribute("data-series-index"), 10) : -1;
      if (target.hasAttribute("data-remove")) {
        seriesConfig.splice(index, 1);
        seriesDirty = true;
        renderSeriesList();
        refresh();
        return;
      }
      if (target.hasAttribute("data-direction")) {
        const direction = parseInt(target.getAttribute("data-direction"), 10);
        const next = index + direction;
        if (next < 0 || next >= seriesConfig.length) return;
        const swap = seriesConfig[index];
        seriesConfig[index] = seriesConfig[next];
        seriesConfig[next] = swap;
        seriesDirty = true;
        renderSeriesList();
        refresh();
      }
    });

    const form = document.createElement("div");
    form.className = "ss-charting-form";
    const titleInput = input("text", "ss-charting-title-input", source.title || "");
    const rangeInput = input("text", "ss-charting-range-input", source.data_range || "");
    if (!rangeInput.value && window.SheetCharts && window.SheetCharts.currentRange) {
      rangeInput.value = window.SheetCharts.currentRange() || "";
    }
    rangeInput.addEventListener("input", function () { seriesConfig = null; seriesDirty = false; });
    rangeInput.addEventListener("change", function () { seriesConfig = null; seriesDirty = false; });
    const options = source.options || {};
    const minInput = input("number", "ss-charting-min-input", options.min != null ? options.min : "");
    const maxInput = input("number", "ss-charting-max-input", options.max != null ? options.max : "");
    const paletteSelect = select("ss-charting-palette-select", [
      { value: "cvd", key: "sheet-charting-palette-cvd", fallback: "Colour-blind safe" },
      { value: "contrast", key: "sheet-charting-palette-contrast", fallback: "High contrast" },
    ], options.palette || "cvd");
    const binsInput = input("number", "ss-charting-bins-input", options.bins != null ? options.bins : 6);
    binsInput.min = "2";
    binsInput.max = "30";
    const depthSelect = select("ss-charting-depth-select", [
      { value: "2", key: "sheet-charting-max-depth", fallback: "Maximum depth: 2" },
      { value: "1", key: "sheet-charting-total", fallback: "Total" },
    ], String(options.maxDepth || 2));
    form.appendChild(field("sheet-charting-chart-title", "Chart title", titleInput));
    form.appendChild(field("sheet-charting-data-range", "Data range", rangeInput));
    const bounds = document.createElement("div");
    bounds.className = "ss-charting-bounds";
    bounds.appendChild(field("sheet-charting-min", "Minimum bound", minInput));
    bounds.appendChild(field("sheet-charting-max", "Maximum bound", maxInput));
    form.appendChild(bounds);
    form.appendChild(field("sheet-charting-palette", "Palette", paletteSelect));
    const binsField = field("sheet-charting-bins", "Bins", binsInput);
    const depthField = field("sheet-charting-depth", "Depth", depthSelect);
    form.appendChild(binsField);
    form.appendChild(depthField);

    const analysis = source.analysis || {};
    const analysisFields = document.createElement("fieldset");
    analysisFields.className = "ss-charting-analysis";
    const legend = document.createElement("legend");
    legend.textContent = label("sheet-charting-analysis", "Analysis overlays");
    legend.setAttribute("data-i18n", "sheet-charting-analysis");
    analysisFields.appendChild(legend);
    const trendSelect = select("ss-charting-trend-select", [
      { value: "none", key: "sheet-charting-trendline-none", fallback: "None" },
      { value: "linear", key: "sheet-charting-trendline-linear", fallback: "Linear" },
      { value: "exponential", key: "sheet-charting-trendline-exponential", fallback: "Exponential" },
      { value: "moving", key: "sheet-charting-trendline-moving", fallback: "Moving average" },
    ], analysis.trendline || "none");
    analysisFields.appendChild(field("sheet-charting-trendline", "Trendline", trendSelect));
    analysisFields.appendChild(field("sheet-charting-moving-period", "Period", input("number", "ss-charting-period-input", analysis.movingPeriod || 3)));
    const errorBox = input("checkbox", "ss-charting-error-box");
    errorBox.checked = Boolean(analysis.errorBars);
    analysisFields.appendChild(field("sheet-charting-error-bars", "Error bars", errorBox));
    analysisFields.appendChild(field("sheet-charting-error-percent", "Error (%)", input("number", "ss-charting-error-input", analysis.errorPercent || 5)));
    const referenceValue = input("number", "ss-charting-reference-input", "");
    const referenceLabel = input("text", "ss-charting-reference-label-input", "");
    analysisFields.appendChild(field("sheet-charting-reference-value", "Reference line", referenceValue));
    analysisFields.appendChild(field("sheet-charting-reference-label", "Reference label", referenceLabel));
    analysisFields.appendChild(field("sheet-charting-target-low", "Target low", input("number", "ss-charting-target-low-input", analysis.targetBand ? analysis.targetBand.low : "")));
    analysisFields.appendChild(field("sheet-charting-target-high", "Target high", input("number", "ss-charting-target-high-input", analysis.targetBand ? analysis.targetBand.high : "")));
    const varianceBox = input("checkbox", "ss-charting-variance-box");
    varianceBox.checked = Boolean(analysis.variance);
    analysisFields.appendChild(field("sheet-charting-variance-callouts", "Variance callouts", varianceBox));
    form.appendChild(analysisFields);

    const preview = document.createElement("div");
    preview.className = "ss-charting-preview";
    preview.setAttribute("role", "img");
    const previewCaption = document.createElement("span");
    previewCaption.className = "ss-charting-preview-caption";
    previewCaption.textContent = label("sheet-charting-preview", "Live preview");
    previewCaption.setAttribute("data-i18n", "sheet-charting-preview");
    const previewFrame = document.createElement("div");
    previewFrame.appendChild(previewCaption);
    previewFrame.appendChild(preview);
    body.appendChild(form);
    body.appendChild(previewFrame);
    dialog.appendChild(body);

    const status = document.createElement("div");
    status.className = "ss-charting-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.textContent = label("sheet-charting-status-ready", "Choose a chart type and a data range.");
    status.setAttribute("data-i18n", "sheet-charting-status-ready");
    const cancel = button("sheet-charting-cancel", "Cancel", "ss-charting-cancel");
    const apply = button("sheet-charting-apply", "Apply", "ss-charting-apply");
    const footer = document.createElement("div");
    footer.className = "ss-charting-footer";
    footer.appendChild(status);
    footer.appendChild(cancel);
    footer.appendChild(apply);
    dialog.appendChild(footer);
    document.body.appendChild(dialog);

    function definition() {
      const bound = computeBound();
      return {
        id: source.id,
        chart_type: selectedType,
        title: titleInput.value,
        data_range: applySheet(rangeInput.value, sheetSelect.value),
        sheet: sheetSelect.value,
        label_range: categoryInput.value,
        labels: bound.labels,
        datasets: bound.series.map(function (series) {
          return { label: series.label, data: series.data, color: series.color || "" };
        }),
        seriesConfig: seriesConfig ? seriesConfig.slice() : [],
        options: {
          palette: paletteSelect.value,
          min: minInput.value,
          max: maxInput.value,
          bins: binsInput.value,
          maxDepth: depthSelect.value,
          header: headerToggle.checked,
          labelColumn: labelToggle.checked,
          transposed: transposed,
          legend: legendSelect.value,
          dataLabels: dataLabelsToggle.checked,
          xTitle: xTitleInput.value,
          yTitle: yTitleInput.value,
          numberFormat: formatInput.value,
          missing: missingSelect.value,
          localOnly: !source.id
        },
        analysis: {
          trendline: trendSelect.value,
          movingPeriod: Number(document.getElementById("ss-charting-period-input").value) || 3,
          errorBars: errorBox.checked,
          errorPercent: Number(document.getElementById("ss-charting-error-input").value) || 0,
          referenceLines: [{ value: referenceValue.value, label: referenceLabel.value }],
          targetBand: {
            low: document.getElementById("ss-charting-target-low-input").value,
            high: document.getElementById("ss-charting-target-high-input").value,
          },
          variance: varianceBox.checked,
        },
        position: source.position || defaultPosition(rangeInput.value),
        localOnly: !source.id,
      };
    }

    function refresh(skipSeriesList) {
      const def = definition();
      currentBound = computeBound();
      if (!seriesConfig) {
        seriesConfig = (currentBound.series || []).map(function (item, index) {
          return { label: item.label || "", values: seriesHeader(index), color: item.color || "" };
        });
      }
      if (!skipSeriesList) renderSeriesList();
      renderDataPreview(currentBound);
      const hidden = Boolean(HIERARCHY[selectedType]);
      binsField.hidden = selectedType !== "histogram";
      depthField.hidden = selectedType !== "treemap" && selectedType !== "sunburst";
      analysisFields.hidden = hidden;
      const rangeIsValid = Boolean(window.SheetChartingData.parseRange(rangeInput.value));
      const usable = rangeIsValid && hasNumbers(def);
      apply.disabled = !usable;
      if (!rangeIsValid) {
        preview.textContent = label("sheet-charting-status-invalid-range", "Enter a range such as A1:D10.");
        status.textContent = label("sheet-charting-status-invalid-range", "Enter a range such as A1:D10.");
        return;
      }
      if (!usable) {
        preview.textContent = label("sheet-charting-status-empty", "No numeric data in the selected range.");
        status.textContent = label("sheet-charting-status-empty", "No numeric data in the selected range.");
        return;
      }
      preview.innerHTML = window.SheetCharting.renderSvg(def, 300, 180);
      status.textContent = label("sheet-charting-status-preview", "Preview updated for {type}.", {
        type: label("sheet-charting-type-" + selectedType, selectedType),
      });
    }

    typeButtons.forEach(function (option, index) {
      option.addEventListener("click", function () {
        selectedType = option.dataset.type;
        typeButtons.forEach(function (item) { item.setAttribute("aria-checked", item === option ? "true" : "false"); });
        refresh();
      });
      option.addEventListener("keydown", function (event) {
        if (event.key !== "ArrowRight" && event.key !== "ArrowDown" && event.key !== "ArrowLeft" && event.key !== "ArrowUp") return;
        event.preventDefault();
        const step = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : -1;
        const next = typeButtons[(index + step + typeButtons.length) % typeButtons.length];
        next.focus();
        next.click();
      });
    });
    body.addEventListener("input", function (event) {
      const target = event.target;
      if (target && target.closest && target.closest(".ss-charting-series-row")) {
        updateSeriesConfigFromDom();
        seriesDirty = true;
        refresh(true);
        return;
      }
      refresh();
    });
    body.addEventListener("change", function (event) {
      const target = event.target;
      if (target && target.closest && target.closest(".ss-charting-series-row")) {
        updateSeriesConfigFromDom();
        seriesDirty = true;
        refresh(true);
        return;
      }
      refresh();
    });

    function focusables() {
      return Array.from(dialog.querySelectorAll("button:not([hidden]), input:not([hidden]), select:not([hidden])"))
        .filter(function (element) { return element.offsetParent !== null || element === apply; });
    }

    function onKey(event) {
      if (event.key === "Escape") {
        event.preventDefault();
        closeDialog(dialog, restore, onKey, onDown);
        return;
      }
      if (event.key !== "Tab") return;
      const elements = focusables();
      if (!elements.length) return;
      const first = elements[0];
      const last = elements[elements.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    }

    function onDown(event) {
      if (!dialog.contains(event.target)) closeDialog(dialog, restore, onKey, onDown);
    }

    close.addEventListener("click", function () { closeDialog(dialog, restore, onKey, onDown); });
    cancel.addEventListener("click", function () { closeDialog(dialog, restore, onKey, onDown); });
    apply.addEventListener("click", function () {
      if (!window.SheetChartingData.parseRange(rangeInput.value)) {
        apply.disabled = true;
        status.textContent = label("sheet-charting-status-invalid-range", "Enter a range such as A1:D10.");
        rangeInput.focus();
        return;
      }
      const def = definition();
      if (!hasNumbers(def)) {
        apply.disabled = true;
        status.textContent = label("sheet-charting-status-empty", "No numeric data in the selected range.");
        rangeInput.focus();
        return;
      }
      if (source.id) {
        const list = window.SheetCharting.localCharts();
        const index = list.findIndex(function (item) { return item.id === source.id; });
        if (index >= 0) list[index] = def;
        window.SheetCharting.renderAll();
      } else {
        window.SheetCharting.addLocal(def);
      }
      const message = label("sheet-charting-status-applied", "Local chart added: {type}.", {
        type: label("sheet-charting-type-" + selectedType, selectedType),
      });
      status.textContent = message;
      if (window.sheetNotify) window.sheetNotify(message, false);
      closeDialog(dialog, restore, onKey, onDown);
    });

    document.addEventListener("keydown", onKey, true);
    document.addEventListener("pointerdown", onDown, true);
    window.SheetChartingPicker.dialog = dialog;
    refresh();
    titleInput.focus();
  }

  window.SheetChartingPicker = { open: open, dialog: null };
})();
