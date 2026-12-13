"use strict";

/*
 * Analytics — brush a chart to drill into the records behind a metric (#3477).
 *
 * The server renders each timeseries twice: the visual markup and an inert
 * `<script type="application/json" class="gb-chart-series">` payload. This
 * module reads that payload (never the pixels), so a selection, the filtered
 * table, the totals line and the CSV export all derive from the same numbers.
 *
 * Interaction: drag across the plot (mouse, pen, touch) OR focus the plot and
 * use ←/→ with Shift to extend, Enter to apply, Esc/Home to reset. Exact ranges
 * can be typed into two datetime fields. Units, comparison baseline, timezone
 * and last refresh stay visible; a failed refresh keeps the last valid series
 * and marks it stale; the table view is always available as the accessible
 * alternative.
 */
(function (window, document) {
  if (window.GBAnalyticsBrush) return;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    if (!params) return fallback;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, fallback);
  }

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function chart() {
    return window.GBBrushChart;
  }

  function timezone() {
    try {
      return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
    } catch (e) {
      return "UTC";
    }
  }

  function clock(date) {
    try {
      return date.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
    } catch (e) {
      return date.toISOString().slice(11, 16);
    }
  }

  function panelFor(container) {
    return (container.closest && container.closest(".chart-panel")) || container.parentNode;
  }

  function enhance(container) {
    var api = chart();
    if (!api) return null;
    var series = api.parseSeries(container);
    if (!series) return null;
    var panel = panelFor(container);
    var hash = api.seriesHash(series);

    if (panel.__gbBrushUI && panel.__gbBrush && panel.__gbBrush.hash === hash) {
      panel.__gbBrush.lastRefresh = new Date();
      panel.__gbBrush.stale = false;
      renderUI(panel.__gbBrushUI, panel.__gbBrush);
      return panel.__gbBrush;
    }

    var previous = panel.__gbBrush;
    var model = {
      container: container,
      series: series,
      hash: hash,
      expanded: previous ? previous.expanded : false,
      selection: previous && previous.hash === hash ? previous.selection : null,
      cursor: previous && previous.hash === hash ? previous.cursor : 0,
      stale: false,
      lastRefresh: new Date(),
    };
    panel.__gbBrush = model;

    if (panel.__gbBrushUI && panel.__gbBrushUI.parentNode) {
      panel.__gbBrushUI.parentNode.removeChild(panel.__gbBrushUI);
    }
    var ui = buildUI(model);
    panel.__gbBrushUI = ui;
    model.ui = ui;
    panel.appendChild(ui);
    renderUI(ui, model);
    return model;
  }

  function buildUI(model) {
    var api = chart();
    var ui = el("section", "ab-panel");
    ui.setAttribute("aria-label", t("analytics-brush-title", "Chart drill-down"));

    var bar = el("div", "ab-bar");
    var crumb = el("nav", "ab-breadcrumb");
    crumb.setAttribute("aria-label", t("analytics-brush-selection", "Current selection"));
    bar.appendChild(crumb);
    var meta = el("div", "ab-meta");
    bar.appendChild(meta);

    var actions = el("div", "ab-actions");
    var tableBtn = el("button", "ab-btn", t("analytics-brush-table", "Table view"));
    tableBtn.type = "button";
    tableBtn.addEventListener("click", function () {
      model.expanded = !model.expanded;
      renderUI(ui, model);
    });
    actions.appendChild(tableBtn);

    var exportBtn = el("button", "ab-btn", t("analytics-brush-export", "Export CSV"));
    exportBtn.type = "button";
    exportBtn.addEventListener("click", function () { exportCsv(model); });
    actions.appendChild(exportBtn);

    var resetBtn = el("button", "ab-btn", t("analytics-brush-reset", "Reset selection"));
    resetBtn.type = "button";
    resetBtn.addEventListener("click", function () {
      model.selection = { from: 0, to: model.series.buckets.length - 1 };
      model.cursor = 0;
      renderUI(ui, model);
      plot.focus();
    });
    actions.appendChild(resetBtn);

    var askBtn = el("button", "ab-btn ab-btn-primary", t("analytics-brush-ask", "Ask why"));
    askBtn.type = "button";
    askBtn.addEventListener("click", function () { askInChat(model); });
    actions.appendChild(askBtn);
    bar.appendChild(actions);
    ui.appendChild(bar);

    var plotWrap = el("div", "ab-plot-wrap");
    var plot = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    plot.setAttribute("viewBox", "0 0 600 160");
    plot.setAttribute("class", "ab-plot");
    plot.setAttribute("role", "application");
    plot.setAttribute("tabindex", "0");
    plot.setAttribute("aria-describedby", "ab-plot-help");
    plotWrap.appendChild(plot);
    ui.appendChild(plotWrap);

    var help = el("p", "ab-help", t("analytics-brush-help",
      "Drag to select, or use ←/→ and Shift+←/→, then Enter. Esc resets."));
    help.id = "ab-plot-help";
    ui.appendChild(help);

    var dates = el("div", "ab-dates");
    ui.__from = dateField(dates, "from", model);
    ui.__to = dateField(dates, "to", model);
    ui.appendChild(dates);

    var status = el("p", "ab-selection");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    ui.appendChild(status);

    var table = el("div", "ab-table-wrap");
    ui.appendChild(table);

    var records = el("div", "ab-records-wrap");
    ui.appendChild(records);

    ui.__crumbs = crumb;
    ui.__meta = meta;
    ui.__plot = plot;
    ui.__status = status;
    ui.__table = table;
    ui.__records = records;
    ui.__tableBtn = tableBtn;
    if (api) wirePlot(ui, plot, model);
    return ui;
  }

  function dateField(host, side, model) {
    var wrap = el("label", "ab-date");
    wrap.appendChild(el("span", null, side === "from"
      ? t("analytics-brush-from", "From")
      : t("analytics-brush-to", "To")));
    var input = document.createElement("input");
    input.type = "datetime-local";
    input.step = "3600";
    input.addEventListener("change", function () { applyDates(model); });
    wrap.appendChild(input);
    host.appendChild(wrap);
    return input;
  }

  function applyDates(model) {
    var api = chart();
    var ui = model.ui;
    var from = Date.parse(ui.__from.value);
    var to = Date.parse(ui.__to.value);
    var start = Date.parse(model.series.start || "");
    if (!api || !isFinite(start) || !isFinite(from) || !isFinite(to)) return;
    var count = model.series.buckets.length;
    var a = Math.max(0, Math.min(count - 1, Math.round((from - start) / 3600000)));
    var b = Math.max(0, Math.min(count - 1, Math.round((to - start) / 3600000)));
    model.selection = { from: Math.min(a, b), to: Math.max(a, b) };
    model.cursor = model.selection.from;
    renderUI(ui, model);
  }

  function wirePlot(ui, plot, model) {
    function bucketAt(clientX) {
      var rect = plot.getBoundingClientRect ? plot.getBoundingClientRect() : { left: 0, width: 1 };
      var ratio = rect.width ? (clientX - rect.left) / rect.width : 0;
      var count = model.series.buckets.length;
      return Math.max(0, Math.min(count - 1, Math.floor(ratio * count)));
    }
    var dragging = false;
    plot.addEventListener("pointerdown", function (event) {
      dragging = true;
      var index = bucketAt(event.clientX);
      model.dragAnchor = index;
      model.cursor = index;
      model.selection = { from: index, to: index };
      if (plot.setPointerCapture && event.pointerId != null) {
        try { plot.setPointerCapture(event.pointerId); } catch (e) { /* unsupported */ }
      }
      renderUI(ui, model);
      event.preventDefault();
    });
    plot.addEventListener("pointermove", function (event) {
      if (!dragging) return;
      var index = bucketAt(event.clientX);
      if (index === model.cursor) return;
      model.cursor = index;
      model.selection = { from: model.dragAnchor, to: index };
      renderUI(ui, model);
    });
    function stop() {
      dragging = false;
      model.dragAnchor = null;
    }
    plot.addEventListener("pointerup", stop);
    plot.addEventListener("pointercancel", stop);

    plot.addEventListener("keydown", function (event) {
      var count = model.series.buckets.length;
      if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
        event.preventDefault();
        var delta = event.key === "ArrowRight" ? 1 : -1;
        var next = Math.max(0, Math.min(count - 1, model.cursor + delta));
        model.cursor = next;
        if (event.shiftKey && model.selection) model.selection.to = next;
        else model.selection = { from: next, to: next };
        renderUI(ui, model);
        return;
      }
      if (event.key === "Home" || event.key === "Escape") {
        event.preventDefault();
        model.selection = { from: 0, to: count - 1 };
        model.cursor = 0;
        renderUI(ui, model);
        return;
      }
      if (event.key === "End") {
        event.preventDefault();
        model.cursor = count - 1;
        model.selection = { from: 0, to: count - 1 };
        renderUI(ui, model);
        return;
      }
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        if (!model.selection) model.selection = { from: 0, to: count - 1 };
        renderUI(ui, model);
        if (model.expanded) return;
      }
    });
  }

  function renderUI(ui, model) {
    var api = chart();
    if (!api) return;
    var series = model.series;
    var count = series.buckets.length;
    if (!model.selection) model.selection = { from: 0, to: count - 1 };
    var from = Math.min(model.selection.from, model.selection.to);
    var to = Math.max(model.selection.from, model.selection.to);
    var selected = api.slice(series, from, to);
    var total = api.aggregate(series, selected);
    var before = api.baseline(series, from, to);
    var full = from === 0 && to === count - 1;

    ui.__crumbs.textContent = full
      ? t("analytics-brush-all", "All {count} intervals", { count: count })
      : series.buckets[from].label + " – " + series.buckets[to].label;

    var meta = [
      t("analytics-brush-unit", "Unit: {unit}", { unit: api.unitLabel(series) }),
      before == null
        ? t("analytics-brush-baseline-none", "Baseline: not enough earlier data")
        : t("analytics-brush-baseline", "Baseline: {value} over the previous {count}", {
          value: api.fmt(series, before),
          count: t("analytics-brush-intervals", "{count} intervals", { count: to - from + 1 }),
        }),
      t("analytics-brush-timezone", "Timezone: {tz}", { tz: timezone() }),
      model.stale
        ? t("analytics-brush-stale", "Stale — last valid refresh at {time}", { time: clock(model.lastRefresh) })
        : t("analytics-brush-refreshed", "Refreshed {time}", { time: clock(model.lastRefresh) }),
    ];
    ui.__meta.textContent = meta.join(" · ");
    ui.__meta.classList.toggle("is-stale", !!model.stale);

    ui.__status.textContent = t("analytics-brush-totals", "{range}: {total} across {count} intervals", {
      range: full
        ? t("analytics-brush-all-short", "All intervals")
        : series.buckets[from].label + "–" + series.buckets[to].label,
      total: api.fmt(series, total),
      count: to - from + 1,
    });

    var start = api.bucketTime(series, from);
    var end = api.bucketTime(series, to);
    if (start) ui.__from.value = api.toLocal(start);
    if (end) ui.__to.value = api.toLocal(end);

    api.drawPlot(ui.__plot, series, from, to, model.cursor);
    ui.__tableBtn.setAttribute("aria-pressed", model.expanded ? "true" : "false");
    var records = window.GBBrushRecords;
    if (model.expanded) {
      api.renderTable(ui.__table, series, selected);
      if (records && ui.__records) records.load(ui.__records, series, from, to);
    } else {
      ui.__table.textContent = "";
      if (records && ui.__records) records.clear(ui.__records);
    }
  }

  function exportCsv(model) {
    var api = chart();
    if (!api) return;
    var series = model.series;
    var from = Math.min(model.selection.from, model.selection.to);
    var to = Math.max(model.selection.from, model.selection.to);
    var buckets = api.slice(series, from, to);
    var rows = [["interval", series.metric, "unit", "aggregate"]];
    buckets.forEach(function (bucket) {
      rows.push([bucket.label, bucket.value, series.unit, series.aggregate]);
    });
    rows.push(["total", api.aggregate(series, buckets), series.unit, series.aggregate]);
    var csv = rows.map(function (row) {
      return row.map(function (cell) {
        var value = String(cell == null ? "" : cell);
        if (/^[=+\-@\t\r]/.test(value)) value = "'" + value;
        return '"' + value.replace(/"/g, '""') + '"';
      }).join(",");
    }).join("\n");
    var blob = new Blob([csv], { type: "text/csv" });
    var link = document.createElement("a");
    link.href = URL.createObjectURL(blob);
    link.download = (series.metric || "metric") + "-" + from + "-" + to + ".csv";
    link.click();
    URL.revokeObjectURL(link.href);
  }

  function askInChat(model) {
    if (!window.GBEntityChat || typeof window.GBEntityChat.mount !== "function") return;
    var api = chart();
    var series = model.series;
    var from = Math.min(model.selection.from, model.selection.to);
    var to = Math.max(model.selection.from, model.selection.to);
    var buckets = api.slice(series, from, to);
    var before = api.baseline(series, from, to);
    var context = [
      t("analytics-brush-metric", "Metric: {metric}", { metric: series.metric }),
      t("analytics-brush-interval-label", "Interval: {interval}", { interval: series.interval }),
      t("analytics-brush-range", "Range: {range}", {
        range: series.buckets[from].label + "–" + series.buckets[to].label,
      }),
      t("analytics-brush-total-label", "Total: {total}", {
        total: api.fmt(series, api.aggregate(series, buckets)),
      }),
      t("analytics-brush-baseline-label", "Baseline: {baseline}", {
        baseline: before == null ? "—" : api.fmt(series, before),
      }),
      t("analytics-brush-permitted", "Permitted filters: {filters}", {
        filters: (series.filters || []).join(", "),
      }),
    ].join("; ");

    // Re-check access before the reference is resolved into a draft.
    var url = (model.container && model.container.getAttribute("hx-get")) || "";
    var check = url
      ? fetch(url.replace(/\?.*$/, ""), { credentials: "same-origin" })
        .then(function (response) { return response.ok; })
        .catch(function () { return false; })
      : Promise.resolve(true);

    check.then(function (allowed) {
      if (!allowed) {
        var status = panelFor(model.container);
        if (status && status.__gbBrushUI) {
          status.__gbBrushUI.__status.textContent = t("analytics-brush-access",
            "You no longer have access to this metric.");
        }
        return;
      }
      window.GBEntityChat.mount({
        title: t("analytics-brush-title", "Chart drill-down"),
        entity: { type: "metric", id: series.metric, name: series.metric },
        context: context,
        question: t("analytics-brush-question", "Explain this change against the previous interval."),
      });
    });
  }

  function enhanceAll(root) {
    var scope = root || document;
    scope.querySelectorAll(".chart-container").forEach(function (container) {
      if (!container.querySelector("script.gb-chart-series")) return;
      enhance(container);
    });
  }

  function markStale(container) {
    var panel = panelFor(container);
    var model = panel && panel.__gbBrush;
    if (!model) return;
    model.stale = true;
    if (panel.__gbBrushUI) renderUI(panel.__gbBrushUI, model);
  }

  function onSwap(event) {
    var target = event && (event.target || (event.detail && event.detail.target));
    if (!target || !target.querySelectorAll) return;
    if (target.classList && target.classList.contains("chart-container")) {
      var panel = panelFor(target);
      if (panel.__gbBrushUI && panel.__gbBrushUI.parentNode) {
        panel.__gbBrushUI.parentNode.removeChild(panel.__gbBrushUI);
      }
      panel.__gbBrushUI = null;
      enhance(target);
      return;
    }
    enhanceAll(target);
  }

  document.addEventListener("htmx:afterSwap", onSwap);
  document.addEventListener("htmx:load", onSwap);

  ["htmx:responseError", "htmx:sendError", "htmx:timeout"].forEach(function (name) {
    document.addEventListener(name, function (event) {
      var target = event && (event.target || (event.detail && event.detail.target));
      if (target && target.classList && target.classList.contains("chart-container")) markStale(target);
    });
  });

  window.GBAnalyticsBrush = {
    enhance: enhance,
    enhanceAll: enhanceAll,
    markStale: markStale,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () { enhanceAll(document); });
  } else {
    enhanceAll(document);
  }
})(window, document);
