"use strict";
(function (window) {
  var C = (window.GBSlidesCharts = window.GBSlidesCharts || {});
  var E = (C.editor = C.editor || {});
  var U = C.ui;
  var S = C.style;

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
    if (!isModelChart) {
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
          if (!existing && C.columnChart && typeof C.columnChart.saveNew === "function") {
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
          // #4843 — a new column chart saved from the chart editor becomes a
          // model-backed deck element and reloads the slide; an existing local
          // chart stays local.
          if (!existing && saved && C.canvas && typeof C.canvas.persistChart === "function") {
            var pending = C.canvas.persistChart(saved, C.num(working.slideIndex, 0));
            if (pending && typeof pending.catch === "function") pending.catch(function () {});
          }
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

  // #4188 — imported chart elements live in the deck model as chart_data. The
  // local chart store never saw them, so the chart button used to open a fresh
  // Q1/Q2/Q3 sample instead of the selected imported chart. Read the model,
  // edit its categories/series, and persist through element/update.
  function chartAuthHeaders(base) {
    var headers = Object.assign({ "Content-Type": "application/json" }, base || {});
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      headers = security.buildAuthHeaders(headers);
    }
    if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    return headers;
  }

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

  E.renderModelPreview = function (node, data) {
    if (!node) return;
    if (typeof C.build === "function" && typeof C.materialize === "function") {
      try {
        var built = C.materialize(C.build(E.fromModel(data, 0), { width: 520, height: 310 }));
        if (built) {
          node.textContent = "";
          node.appendChild(built);
          return;
        }
      } catch (error) {
        /* fall through to the compact bar preview */
      }
    }
    var labels = Array.isArray(data.labels) ? data.labels : [];
    var datasets = Array.isArray(data.datasets) ? data.datasets : [];
    var max = 0;
    datasets.forEach(function (series) {
      (series.data || []).forEach(function (value) {
        var n = Math.abs(Number(value) || 0);
        if (n > max) max = n;
      });
    });
    if (max <= 0) max = 1;
    var palette = (S && S.DEFAULT_PALETTE) ||
      ["#FFA65B", "#9CBDFE", "#64D7A6", "#64D3C6", "#C0B0FE", "#FFA095"];
    var groups = labels.map(function (label, index) {
      var bars = datasets.map(function (series, seriesIndex) {
        var value = Number((series.data || [])[index] || 0);
        var pct = Math.max(0, Math.min(100, Math.abs(value) / max * 100));
        return '<div style="flex:1;display:flex;flex-direction:column;justify-content:flex-end;align-items:center;height:100%;">' +
          '<div style="width:70%;height:' + pct.toFixed(2) + '%;background:' +
          (series.color || palette[seriesIndex % palette.length]) + ';border-radius:2px 2px 0 0;"></div></div>';
      }).join("");
      return '<div style="flex:1;display:flex;flex-direction:column;justify-content:flex-end;align-items:center;height:100%;">' +
        '<div style="display:flex;align-items:flex-end;gap:2px;flex:1;width:100%;justify-content:center;">' + bars + '</div>' +
        '<span style="font-size:10px;color:#475569;">' + String(label)
          .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") + '</span></div>';
    }).join("");
    node.innerHTML = '<div style="width:100%;height:100%;display:flex;flex-direction:column;gap:4px;padding:4px;box-sizing:border-box;">' +
      '<div style="font-weight:600;font-size:13px;color:#0f172a;"></div>' +
      '<div style="flex:1;display:flex;align-items:flex-end;gap:6px;min-height:40px;">' + groups + '</div></div>';
  };

  function deckRevisionOf(deckJson) {
    if (!deckJson || typeof deckJson !== "object") return null;
    var value = deckJson.model_revision !== undefined ? deckJson.model_revision
      : (deckJson.revision !== undefined ? deckJson.revision : deckJson.updated_at);
    if (typeof value === "number" && isFinite(value)) return value;
    if (typeof value === "string" && value.trim()) {
      if (/^\d+$/.test(value.trim())) return Number(value.trim());
      var parsed = Date.parse(value);
      if (isFinite(parsed)) return parsed;
    }
    return null;
  }

  E.openModel = function (elementId, slideIndex) {
    var deck = C.deckId();
    var slide = C.num(slideIndex, 0);
    function loadElement() {
      return fetch('/api/slides/load?id=' + encodeURIComponent(deck), {
        headers: { Accept: "application/json" }, credentials: "same-origin"
      }).then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      }).then(function (deckJson) {
        var slideObj = deckJson && deckJson.slides ? deckJson.slides[slide] : null;
        var element = slideObj && Array.isArray(slideObj.elements)
          ? slideObj.elements.filter(function (item) { return item.id === elementId; })[0] : null;
        if (!element || !element.content || !element.content.chart_data) {
          throw new Error("chart element not found");
        }
        element.__deckRevision = deckRevisionOf(deckJson);
        return element;
      });
    }
    function failureOutcome(error) {
      return {
        ok: false,
        code: error && error.code ? error.code : "save-failed",
        message: error && error.message ? error.message : "save failed"
      };
    }
    return loadElement().then(function (element) {
      var working = E.fromModel(element.content.chart_data, slide);
      var existing = C.clone(working);
      existing.__modelElementId = elementId;
      existing.__modelSlide = slide;
      var holder = {};
      holder.currentElement = element;
      holder.currentRevision = element.__deckRevision;
      holder.elementId = elementId;
      function columnPreview(api) {
        if (!C.columnChart || typeof C.columnChart.preview !== "function") return;
        var original = holder.currentElement && holder.currentElement.content
          && holder.currentElement.content.chart_data
          ? String(holder.currentElement.content.chart_data.chart_type || "column").toLowerCase()
          : "column";
        if (original !== "column" && String(working.type || "").toLowerCase() !== "column") return;
        var geometry = typeof C.columnChart.elementGeometry === "function"
          ? C.columnChart.elementGeometry(holder.currentElement || element)
          : { x: element.x, y: element.y, width: element.width, height: element.height, rotation: element.rotation };
        C.columnChart.preview(working, geometry, holder, function (outcome) {
          if (!outcome || !outcome.ok) {
            if (typeof C.columnChart.statusFor === "function") C.columnChart.statusFor(api, outcome);
          } else {
            api.setStatus("slides-charts-status-preview", "Preview updated");
          }
        }, elementId);
        if (holder.columnOutcome && !holder.columnOutcome.ok &&
            typeof C.columnChart.statusFor === "function") {
          C.columnChart.statusFor(api, holder.columnOutcome);
        }
      }
      var dialog = U.openDialog({
        titleKey: "slides-charts-title",
        titleFallback: "Chart editor",
        onBuild: function (api) {
          holder.api = api;
          holder.redraw = function (structure) {
            if (structure === true) {
              api.body.textContent = "";
              E.compose(api, working, existing, holder);
              columnPreview(api);
              return;
            }
            if (typeof holder.refreshPreview === "function") holder.refreshPreview();
            if (typeof holder.refreshA11y === "function") holder.refreshA11y();
            api.setStatus("slides-charts-status-preview", "Preview updated");
            if (C.binding && typeof C.binding.preview === "function") {
              C.binding.preview(holder.currentElement || existing, working, holder, api);
            }
            columnPreview(api);
          };
          api.addButton("slides-charts-save", "Save chart", function () {
            loadElement().then(function (current) {
              holder.currentElement = current;
              holder.currentRevision = current.__deckRevision;
              function persistUpdated() {
                var before = JSON.parse(JSON.stringify(current));
                var updated = JSON.parse(JSON.stringify(current));
                updated.content.chart_data = E.toModel(working);
                if (C.binding && typeof C.binding.preview === "function") {
                  C.binding.preview(current, working, holder, null);
                }
                var requestBody = {
                  presentation_id: deck, slide_index: slide, element: updated
                };
                if (holder.currentRevision !== null && holder.currentRevision !== undefined) {
                  requestBody.expected_revision = holder.currentRevision;
                }
                return fetch("/api/slides/element/update", {
                  method: "POST",
                  credentials: "same-origin",
                  headers: chartAuthHeaders(),
                  body: JSON.stringify(requestBody)
                }).then(function (response) {
                  if (!response.ok) {
                    if (response.status === 409 && typeof response.json === "function") {
                      return response.json().catch(function () { return {}; }).then(function (body) {
                        var stale = new Error(body && body.error ? body.error : "stale revision");
                        stale.code = body && body.code ? body.code : "stale_revision";
                        throw stale;
                      });
                    }
                    throw new Error("HTTP " + response.status);
                  }
                  return response.json().catch(function () { return {}; }).then(function (savedBody) {
                    if (savedBody && savedBody.model_revision !== undefined) {
                      holder.currentRevision = savedBody.model_revision;
                    }
                    if (window.SlidesUndo && typeof window.SlidesUndo.recordElementChange === "function") {
                      window.SlidesUndo.recordElementChange(elementId, before, updated, slide);
                    }
                    var node = document.querySelector('#slide-canvas .sl-element[data-id="' + elementId + '"]');
                    if (node) E.renderModelPreview(node, updated.content.chart_data);
                    holder.saved = working;
                    api.setStatus("slides-charts-status-saved", "Chart saved");
                  });
                });
              }
              var original = current.content.chart_data
                ? String(current.content.chart_data.chart_type || "column").toLowerCase()
                : "column";
              var needsColumn = original === "column" ||
                String(working.type || "").toLowerCase() === "column";
              if (!needsColumn || !C.columnChart || typeof C.columnChart.validate !== "function") {
                return persistUpdated();
              }
              return C.columnChart.validate(working, C.columnChart.elementGeometry(current))
                .then(function (outcome) {
                  if (!outcome || !outcome.ok) {
                    if (typeof C.columnChart.statusFor === "function") C.columnChart.statusFor(api, outcome);
                    var refused = new Error(outcome && outcome.message ? outcome.message : "chart refused");
                    refused.code = outcome && outcome.code;
                    refused.outcome = outcome;
                    throw refused;
                  }
                  return persistUpdated();
                });
            }).catch(function (error) {
              if (error && error.outcome && C.columnChart && typeof C.columnChart.statusFor === "function") {
                C.columnChart.statusFor(api, error.outcome);
              } else if (C.columnChart && typeof C.columnChart.statusFor === "function") {
                C.columnChart.statusFor(api, failureOutcome(error));
              } else {
                api.setStatus("slides-charts-status-invalid", "Could not save this chart.");
              }
            });
          }, "primary");
          api.addButton("slides-charts-close", "Close", function () { api.close(); });
          holder.redraw(true);
        }
      });
      holder.dialog = dialog;
      return dialog;
    }).catch(function () {
      if (typeof C.tr === "function") {
        C.tr("slides-charts-model-missing", "Select an imported chart on the slide to edit it.");
      }
      return null;
    });
  };
})(typeof window !== "undefined" ? window : globalThis);
