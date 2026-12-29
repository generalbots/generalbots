"use strict";
(function (window) {
  var C = (window.GBSlidesCharts = window.GBSlidesCharts || {});
  var E = (C.editor = C.editor || {});
  var U = C.ui;
  var S = C.style;

  // Model-backed chart editing (#4188/#4843) lives in 82b_charts_model.js:
  // openModel reads SlideElement.chart_data and saves through element/update.

  E.TYPE_ENTRIES = [
    ["column", "slides-charts-type-column", "Column (clustered)"],
    ["bar", "slides-charts-type-bar", "Bar"],
    ["column-stacked", "slides-charts-type-stacked", "Stacked column"],
    ["line", "slides-charts-type-line", "Line"],
    ["area", "slides-charts-type-area", "Area"],
    ["pie", "slides-charts-type-pie", "Pie"],
    ["donut", "slides-charts-type-donut", "Donut"],
    ["scatter", "slides-charts-type-scatter", "Scatter"],
    ["bubble", "slides-charts-type-bubble", "Bubble"],
    ["combo", "slides-charts-type-combo", "Combo (secondary axis)"],
    ["waterfall", "slides-charts-type-waterfall", "Waterfall"]
  ];
  E.FORMAT_ENTRIES = [
    ["0", "slides-charts-format-integer", "Integer"],
    ["0.0", "slides-charts-format-decimal", "One decimal"],
    ["#,##0", "slides-charts-format-grouped", "Grouped"],
    ["0%", "slides-charts-format-percent", "Percent"],
    ["currency", "slides-charts-format-currency", "Currency"]
  ];

  E.theme = function () {
    var M = window.GBSlidesMasters;
    if (!M || !M.state || !M.state.themes) return null;
    var raw = M.state.themes[M.state.master.defaultThemeId] || null;
    return raw && typeof M.view === "function" ? M.view(raw) : raw;
  };

  function onChange(node, handler) {
    node.addEventListener("change", handler);
    node.addEventListener("input", handler);
    return node;
  }

  /* Inline custom properties are the channel the stylesheet reads: the DOM stub
     in the offline tests has no CSSStyleDeclaration, so fall back to assignment. */
  function setVar(node, name, value) {
    if (!node.style) return;
    if (typeof node.style.setProperty === "function") node.style.setProperty(name, value);
    else node.style[name] = value;
  }

  function seriesLabel(working, index) {
    var raw = working.series[index] ? working.series[index].name : "";
    var name = raw === undefined || raw === null ? "" : String(raw).trim();
    return name || C.tr("slides-charts-series", "Series") + " " + (index + 1);
  }

  function categoryLabel(working, index) {
    var raw = working.categories[index];
    var name = raw === undefined || raw === null ? "" : String(raw).trim();
    return name || C.tr("slides-charts-category", "Category") + " " + (index + 1);
  }

  function ariaLabel(node, key, fallback, params) {
    node.setAttribute("aria-label", C.tr(key, fallback, params));
    return node;
  }

  function dataGrid(working, redraw) {
    var section = U.section("slides-charts-data", "Data");
    var grid = document.createElement("div");
    grid.className = "gbch-grid";
    /* One track per category/name column plus one per series, identical for the
       header and every data row — the shared widths the grid needs (#3874). */
    setVar(grid, "--gbch-template",
      "repeat(" + (working.series.length + 1) + ", minmax(var(--gbch-track-min, 132px), 1fr))");
    setVar(grid, "--gbch-cols", String(working.series.length + 1));

    var nameInputs = [];
    var removeButtons = [];
    var categoryInputs = [];
    var removeCategoryButtons = [];
    var valueInputs = [];

    /* Text edits update the model and relabel in place: a full recompose would
       replace the focused field mid-typing (#3873). */
    function syncLabels() {
      nameInputs.forEach(function (input, index) {
        ariaLabel(input, "slides-charts-series-name-n",
          "Series { $n } name", { n: index + 1 });
        ariaLabel(removeButtons[index], "slides-charts-remove-series",
          "Remove series { $n }", { n: index + 1 });
      });
      categoryInputs.forEach(function (input, rowIndex) {
        ariaLabel(input, "slides-charts-category-n", "Category { $n }", { n: rowIndex + 1 });
        if (removeCategoryButtons[rowIndex]) {
          ariaLabel(removeCategoryButtons[rowIndex], "slides-charts-remove-category-n",
            "Remove category { $n }", { n: rowIndex + 1 });
        }
      });
      valueInputs.forEach(function (rowInputs, rowIndex) {
        rowInputs.forEach(function (input, seriesIndex) {
          ariaLabel(input, "slides-charts-value-labelled",
            "Value for { $series }, { $category }", {
              series: seriesLabel(working, seriesIndex),
              category: categoryLabel(working, rowIndex)
            });
        });
      });
    }

    var head = document.createElement("div");
    head.className = "gbch-grid-row gbch-grid-head";
    var corner = document.createElement("span");
    corner.className = "gbch-grid-cell gbch-grid-corner";
    corner.appendChild(U.el("span", "gbch-grid-caption", "slides-charts-category", "Category"));
    head.appendChild(corner);

    working.series.forEach(function (series, index) {
      var cell = document.createElement("span");
      cell.className = "gbch-grid-cell";
      var input = document.createElement("input");
      input.type = "text";
      input.value = series.name;
      nameInputs.push(input);
      input.addEventListener("input", function () {
        working.series[index].name = input.value;
        syncLabels();
        redraw(false);
      });
      cell.appendChild(input);
      var remove = U.button("slides-charts-remove", "Remove", function () {
        working.series.splice(index, 1); redraw(true);
      }, "danger");
      removeButtons.push(remove);
      cell.appendChild(remove);
      head.appendChild(cell);
    });
    grid.appendChild(head);

    working.categories.forEach(function (category, rowIndex) {
      var row = document.createElement("div");
      row.className = "gbch-grid-row";
      var label = document.createElement("input");
      label.type = "text";
      label.value = category;
      categoryInputs.push(label);
      label.addEventListener("input", function () {
        working.categories[rowIndex] = label.value;
        syncLabels();
        redraw(false);
      });
      row.appendChild(label);
      var categoryCell = document.createElement("span");
      categoryCell.className = "gbch-grid-cell gbch-category-cell";
      if (label.parentNode === row && typeof row.removeChild === "function") row.removeChild(label);
      categoryCell.appendChild(label);
      var removeCategory = U.button("slides-charts-remove-category", "Remove category", function () {
        if (working.categories.length <= 1) return;
        working.categories.splice(rowIndex, 1);
        working.series.forEach(function (series) { series.values.splice(rowIndex, 1); });
        redraw(true);
      }, "danger");
      if (working.categories.length <= 1) removeCategory.disabled = true;
      removeCategoryButtons.push(removeCategory);
      categoryCell.appendChild(removeCategory);
      row.appendChild(categoryCell);
      var rowInputs = [];
      working.series.forEach(function (series, seriesIndex) {
        var cell = document.createElement("input");
        cell.type = "number";
        cell.value = C.num(series.values[rowIndex], 0);
        cell.addEventListener("input", function () {
          working.series[seriesIndex].values[rowIndex] = C.num(cell.value, 0);
          redraw(false);
        });
        rowInputs.push(cell);
        row.appendChild(cell);
      });
      valueInputs.push(rowInputs);
      grid.appendChild(row);
    });
    syncLabels();
    var actions = document.createElement("div");
    actions.className = "gbch-grid-actions";
    actions.appendChild(U.button("slides-charts-add-category", "Add category", function () {
      working.categories.push(C.tr("slides-charts-category", "Category") + " " + (working.categories.length + 1));
      working.series.forEach(function (series) { series.values.push(0); });
      redraw(true);
    }));
    actions.appendChild(U.button("slides-charts-add-series", "Add series", function () {
      working.series.push({
        id: C.uid("s"), name: C.tr("slides-charts-series", "Series") + " " + (working.series.length + 1),
        values: working.categories.map(function () { return 0; }), color: "",
        type: working.type === "combo" ? "line" : "", axis: "primary"
      });
      redraw(true);
    }));
    section.appendChild(grid);
    section.appendChild(actions);
    return section;
  }

  function stylingPanel(working, redraw) {
    var section = U.section("slides-charts-style", "Styling");
    var titleField = U.field("slides-charts-chart-title", "Chart title", working.title,
      "slides-charts-chart-title-placeholder", "Chart title");
    onChange(titleField.controlNode, function () { working.title = titleField.controlNode.value; redraw(false); });
    section.appendChild(titleField);

    var type = U.select("slides-charts-type", "Chart type", E.TYPE_ENTRIES, working.type);
    onChange(type.controlNode, function () { working.type = type.controlNode.value; redraw(true); });
    section.appendChild(type);

    var format = U.select("slides-charts-number-format", "Number format", E.FORMAT_ENTRIES, working.numberFormat);
    onChange(format.controlNode, function () { working.numberFormat = format.controlNode.value; redraw(false); });
    section.appendChild(format);

    var toggles = document.createElement("div");
    toggles.className = "gbch-toggles";
    [
      ["slides-charts-legend", "Show legend", "legend"],
      ["slides-charts-data-labels", "Show data labels", "dataLabels"],
      ["slides-charts-gridlines", "Show gridlines", "gridlines"]
    ].forEach(function (entry) {
      var box = U.checkbox(entry[0], entry[1], working[entry[2]]);
      onChange(box.controlNode, function () { working[entry[2]] = box.controlNode.checked; redraw(false); });
      toggles.appendChild(box);
    });
    [
      ["slides-charts-stacked", "Stacked", "stacked"],
      ["slides-charts-secondary", "Secondary axis (combo)", "comboSecondary"],
      ["slides-charts-trendline", "Trendline", "trendline"],
      ["slides-charts-error-bars", "Error bars", "errorBars"]
    ].forEach(function (entry) {
      var box = U.checkbox(entry[0], entry[1], working.options[entry[2]]);
      onChange(box.controlNode, function () { working.options[entry[2]] = box.controlNode.checked; redraw(false); });
      toggles.appendChild(box);
    });
    section.appendChild(toggles);

    [["axisTitles", "x", "slides-charts-axis-x", "X axis title"],
      ["axisTitles", "y", "slides-charts-axis-y", "Y axis title"],
      ["axisTitles", "y2", "slides-charts-axis-y2", "Secondary axis title"]].forEach(function (entry) {
      var field = U.field(entry[2], entry[3], working[entry[0]][entry[1]]);
      onChange(field.controlNode, function () { working[entry[0]][entry[1]] = field.controlNode.value; redraw(false); });
      section.appendChild(field);
    });

    E.seriesColors(section, working, redraw);
    return section;
  }

  E.seriesColors = function (section, working, redraw) {
    if (!working.series.length) return;
    var wrap = document.createElement("div");
    wrap.className = "gbch-series-colors";
    working.series.forEach(function (series, index) {
      var label = U.el("label", "gbch-color-field", "slides-charts-series-color",
        "Series { $n } colour");
      label.textContent = C.tr("slides-charts-series-color", "Series { $n } colour", { n: index + 1 });
      var input = document.createElement("input");
      input.type = "color";
      input.value = S.seriesColor(working, index, E.theme());
      onChange(input, function () { working.series[index].color = input.value; redraw(false); });
      label.appendChild(input);
      wrap.appendChild(label);
    });
    section.appendChild(wrap);
  };

  E.compose = function (api, working, existing, holder) {
    /* Build every panel off-document first, then mount in one step: a panel
       failure can no longer leave the data grid on screen without its styling
       controls (#3872). Panels register a soft refresher for edits that only
       touch the preview (#3873); dropping them first prevents a stale node
       from a previous compose being refreshed after a failure. */
    holder.refreshPreview = null;
    holder.refreshA11y = null;
    var staging = document.createElement("div");
    var target = {
      body: staging,
      setStatus: function (key, fallback, params) {
        return api.setStatus(key, fallback, params);
      }
    };
    var isModelChart = !!(existing && existing.__modelElementId);
    /* #4843 — a new clustered column is persisted through element/add with a
       native chart part + embedded workbook, so the retired local-only and
       deferred-native notices must not appear for it. Unsupported/local chart
       families still carry those notices. */
    var isPersistedColumn = !existing &&
      String(working.type || "column").toLowerCase() === "column" &&
      !!(C.columnChart && typeof C.columnChart.saveNew === "function");
    if (!isModelChart && !isPersistedColumn) {
      staging.appendChild(U.localNote());
      staging.appendChild(U.deferredNote());
    }
    staging.appendChild(dataGrid(working, holder.redraw));
    staging.appendChild(stylingPanel(working, holder.redraw));
    if (typeof E.extraPanels === "function") E.extraPanels(target, working, existing, holder);
    Array.prototype.slice.call(staging.children).forEach(function (child) {
      api.body.appendChild(child);
    });
  };

  E.open = function (chartId, slideIndex) {
    var existing = chartId ? C.get(chartId) : null;
    var working = existing ? C.clone(existing) : C.normalize({
      slideIndex: C.num(slideIndex, 0),
      categories: ["Q1", "Q2", "Q3"],
      series: [{ id: "s1", name: "Series 1", values: [12, 19, 15], axis: "primary" }]
    });
    if (!existing) working.id = "";
    var holder = {};
    holder.elementId = C.columnChart && typeof C.columnChart.newElementId === "function"
      ? C.columnChart.newElementId() : "";
    function columnPreview(api) {
      if (!C.columnChart || typeof C.columnChart.preview !== "function") return;
      if (String(working.type || "column").toLowerCase() !== "column") return;
      var geometry = typeof C.columnChart.geometryFor === "function"
        ? C.columnChart.geometryFor(working) : { x: 80, y: 80, width: 520, height: 310, rotation: 0 };
      C.columnChart.preview(working, geometry, holder, function (outcome) {
        if (!outcome || !outcome.ok) {
          if (typeof C.columnChart.statusFor === "function") C.columnChart.statusFor(api, outcome);
        } else {
          api.setStatus("slides-charts-status-preview", "Preview updated");
        }
      }, holder.elementId);
      if (holder.columnOutcome && !holder.columnOutcome.ok &&
          typeof C.columnChart.statusFor === "function") {
        C.columnChart.statusFor(api, holder.columnOutcome);
      }
    }
    var dialog = U.openDialog({
      titleKey: "slides-charts-title",
      titleFallback: "Chart editor (local)",
      onBuild: function (api) {
        holder.api = api;
        holder.redraw = function (structure) {
          /* #3873 — a value edit used to recompose the whole body, replacing
             the focused input after every keystroke. Only a structural change
             (add/remove row, set/clear link) rebuilds the panels; a value edit
             refreshes the preview in place so the input keeps focus and caret. */
          if (structure === true) {
            api.body.textContent = "";
            E.compose(api, working, existing, holder);
            columnPreview(api);
            return;
          }
          if (typeof holder.refreshPreview === "function") holder.refreshPreview();
          if (typeof holder.refreshA11y === "function") holder.refreshA11y();
          api.setStatus("slides-charts-status-preview", "Preview updated");
          columnPreview(api);
        };
        api.addButton("slides-charts-save", "Save chart", function () {
          // #4843 — a new chart is validated by the shared column-chart
          // builder worker and persisted through element/add before it is
          // reported saved. Unsupported families/limits keep the dialog open
          // with the working input intact.
          if (!existing && String(working.type || "column").toLowerCase() === "column" &&
              C.columnChart && typeof C.columnChart.saveNew === "function") {
            api.setStatus("slides-charts-status-preview", "Preview updated");
            C.columnChart.saveNew(working, holder, api, C.num(working.slideIndex, 0))
              .then(function () { holder.saved = working; })
              .catch(function () {});
            return;
          }
          var saved = existing ? C.update(existing.id, working) : C.create(working);
          if (!saved) { api.setStatus("slides-charts-status-invalid", "Could not save this chart."); return; }
          api.setStatus(existing ? "slides-charts-status-saved" : "slides-charts-status-created",
            existing ? "Chart saved locally" : "Chart created locally");
          holder.saved = saved;
          if (C.canvas) C.canvas.refresh();
        }, "primary");
        if (existing) {
          api.addButton("slides-charts-duplicate", "Duplicate", function () {
            var copy = C.duplicate(existing.id);
            api.setStatus("slides-charts-status-duplicated", copy ? "Chart duplicated locally" : "Could not duplicate this chart.");
            if (C.canvas) C.canvas.refresh();
          });
          api.addButton("slides-charts-delete", "Delete", function () {
            C.remove(existing.id);
            api.setStatus("slides-charts-status-deleted", "Chart deleted locally");
            if (C.canvas) C.canvas.refresh();
            api.close();
          }, "danger");
        }
        api.addButton("slides-charts-close", "Close", function () { api.close(); });
        holder.redraw(true);
      }
    });
    holder.dialog = dialog;
    return dialog;
  };

  E.fromModel = function (data, slideIndex) {
    var raw = data && typeof data === "object" ? data : {};
    var labels = Array.isArray(raw.labels) ? raw.labels.map(function (v) { return String(v); }) : [];
    var datasets = Array.isArray(raw.datasets) ? raw.datasets : [];
    var rawType = String(raw.chart_type || "column").toLowerCase();
    if (rawType === "horizontal") rawType = "bar";
    var type = C.TYPES.indexOf(rawType) >= 0 ? rawType : "column";
    return C.normalize({
      slideIndex: C.num(slideIndex, 0),
      type: type,
      categories: labels,
      series: datasets.map(function (item, index) {
        var source = item && typeof item === "object" ? item : {};
        var seriesType = String(source.series_type || source.type || "").toLowerCase();
        if (seriesType === "horizontal") seriesType = "bar";
        if ((C.SERIES_TYPES || ["column", "bar", "line", "area"]).indexOf(seriesType) < 0) {
          seriesType = type === "combo"
            ? (source.axis === "secondary" ? "line" : "column") : "";
        }
        return {
          id: "s" + (index + 1),
          name: source.label === undefined || source.label === null ? "" : String(source.label),
          values: Array.isArray(source.data) ? source.data : [],
          color: source.color ? String(source.color) : "",
          type: seriesType,
          axis: source.axis === "secondary" ? "secondary" : "primary"
        };
      }),
      legend: true,
      gridlines: true,
      numberFormat: "0"
    });
  };

  function modelSeriesColor(working, index) {
    var series = (working.series || [])[index] || {};
    if (series.color) return series.color;
    if (S && typeof S.seriesColor === "function") {
      var resolved = S.seriesColor({
        series: working.series || [],
        a11y: { colorBlindSafe: false }
      }, index, E.theme());
      if (resolved) return resolved;
    }
    var palette = (S && S.DEFAULT_PALETTE) ||
      ["#FFA65B", "#9CBDFE", "#64D7A6", "#64D3C6", "#C0B0FE", "#FFA095"];
    return palette[index % palette.length];
  }

  E.toModel = function (working) {
    var combo = working.type === "combo";
    return {
      chart_type: working.type || "column",
      labels: (working.categories || []).map(function (value) { return String(value); }),
      datasets: (working.series || []).map(function (series, index) {
        var dataset = {
          label: series.name || "",
          data: (series.values || []).map(function (value) { return C.num(value, 0); }),
          color: modelSeriesColor(working, index)
        };
        if (series.axis === "secondary") dataset.axis = "secondary";
        else if (combo) dataset.axis = "primary";
        if (combo) {
          var seriesType = String(series.type || "").toLowerCase();
          if (seriesType === "horizontal") seriesType = "bar";
          dataset.series_type = (C.SERIES_TYPES || ["column", "bar", "line", "area"]).indexOf(seriesType) >= 0
            ? seriesType : (series.axis === "secondary" ? "line" : "column");
        }
        return dataset;
      })
    };
  };

  // Persists chart_data through element/update with expected_revision after columnChart.validate.
  E.openModel = function (elementId, slideIndex) {
    return E.modelEditor && typeof E.modelEditor.openModel === "function"
      ? E.modelEditor.openModel(elementId, slideIndex) : null;
  };
})(typeof window !== "undefined" ? window : globalThis);
