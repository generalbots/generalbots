"use strict";

/*
 * Analytics — brush a chart to drill into the records behind a metric (#3477).
 *
 * The server renders the series twice: the visual markup and an inert
 * `<script type="application/json" class="gb-chart-series">` payload. This
 * module reads that payload (never the pixels), so a selection, the filtered
 * table, the "totals" line and the CSV export all derive from the same
 * numbers.
 *
 * Interaction:
 *  - pointer: drag across the plot; touch is the same gesture (touch-action).
 *  - keyboard: focus the plot, ←/→ move, Shift+←/→ extend, Enter/Space apply,
 *    Esc/Home reset. No drag required.
 *  - exact range: two datetime fields map to the nearest buckets.
 * The current units, comparison baseline, timezone and last refresh stay
 * visible, a failed refresh keeps the last valid series and marks it stale,
 * and a table view is always available as the accessible alternative.
 */
(function (window, document) {
  if (window.GBAnalyticsBrush) return;

  var SVG_NS = "http://www.w3.org/2000/svg";
  var PLOT_W = 600;
  var PLOT_H = 160;
  var PAD_X = 8;

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    if (!params) return text;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, text);
  }

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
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

  function parseSeries(container) {
    var node = container.querySelector("script.gb-chart-series");
    if (!node) return null;
    var data = null;
    try {
      data = JSON.parse(node.textContent || "{}");
    } catch (e) {
      return null;
    }
    if (!data || !Array.isArray(data.buckets) || !data.buckets.length) return null;
    data.buckets = data.buckets.map(function (bucket) {
      return { label: String(bucket.label || ""), value: Number(bucket.value) || 0 };
    });
    return data;
  }

  function fmt(series, value) {
    if (series.unit === "s") return value.toFixed(2) + " " + t("analytics-brush-unit-seconds", "s");
    var rounded = Math.round(value * 100) / 100;
    return String(rounded) + " " + (series.unit === "messages"
      ? t("analytics-brush-unit-messages", "messages")
      : series.unit);
  }

  function aggregate(series, buckets) {
    if (!buckets.length) return 0;
    var total = buckets.reduce(function (sum, b) { return sum + b.value; }, 0);
    return series.aggregate === "avg" ? total / buckets.length : total;
  }

  function slice(series, from, to) {
    var start = Math.min(from, to);
    var end = Math.max(from, to);
    return series.buckets.slice(start, end + 1);
  }

  function baseline(series, from, to) {
    var length = Math.abs(to - from) + 1;
    var start = Math.min(from, to) - length;
    if (start < 0) return null;
    return aggregate(series, series.buckets.slice(start, Math.min(from, to)));
  }

  function seriesHash(series) {
    return series.metric + ":" + series.buckets.map(function (b) { return b.label + "=" + b.value; }).join(",");
  }

  function enhance(container) {
    var series = parseSeries(container);
    var panel = container.closest ? container.closest(".chart-panel") : null;
    if (!panel) panel = container.parentNode;
    if (!series) return null;

    var hash = seriesHash(series);
    var previous = panel.__gbBrush;
    var model = {
      series: series,
      hash: hash,
      expanded: previous && previous.expanded ? previous.expanded : false,
      selection: previous && previous.hash === hash ? previous.selection : null,
      cursor: previous && previous.hash === hash ? previous.cursor : 0,
      stale: false,
      lastRefresh: new Date(),
    };
    panel.__gbBrush = model;

    if (panel.__gbBrushUI && panel.__gbBrushUI.parentNode) {
      panel.__gbBrushUI.parentNode.removeChild(panel.__gbBrushUI);
    }
    var ui = buildUI(panel, model);
    panel.__gbBrushUI = ui;
    var chart = panel.querySelector(".chart-container");
    if (chart) chart.setAttribute("data-brush-enhanced", "1");
    panel.appendChild(ui);
    renderUI(ui, model);
    return model;
  }

  function buildUI(panel, model) {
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

    var askBtn = el("button", "ab-btn ab-btn-primary", t("analytics-brush-ask", "Ask why"));
    askBtn.type = "button";
    askBtn.addEventListener("click", function () { askInChat(model); });
    actions.appendChild(askBtn);
    bar.appendChild(actions);
    ui.appendChild(bar);

    var plotWrap = el("div", "ab-plot-wrap");
    var plot = document.createElementNS(SVG_NS, "svg");
    plot.setAttribute("viewBox", "0 0 " + PLOT_W + " " + PLOT_H);
    plot.setAttribute("class", "ab-plot");
    plot.setAttribute("role", "application");
    plot.setAttribute("tabindex", "0");
    plot.setAttribute("aria-describedby", "ab-plot-help");
    plot.dataset.role = "plot";
    plotWrap.appendChild(plot);
    ui.appendChild(plotWrap);

    var help = el("p", "ab-help", t("analytics-brush-help",
      "Drag to select, or use ←/→ and Shift+←/→, then Enter. Esc resets."));
    help.id = "ab-plot-help";
    ui.appendChild(help);

    var dates = el("div", "ab-dates");
    var fromInput = dateInput("from", model);
    var toInput = dateInput("to", model);
    dates.appendChild(fromInput.wrap);
    dates.appendChild(toInput.wrap);
    ui.appendChild(dates);

    var status = el("p", "ab-selection");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    ui.appendChild(status);

    var table = el("div", "ab-table-wrap");
    ui.appendChild(table);

    ui.__crumbs = crumb;
    ui.__meta = meta;
    ui.__plot = plot;
    ui.__from = fromInput.input;
    ui.__to = toInput.input;
    ui.__status = status;
    ui.__table = table;
    ui.__tableBtn = tableBtn;
    wirePlot(ui, plot, model);
    return ui;
  }

  function dateInput(side, model) {
    var wrap = el("label", "ab-date");
    wrap.appendChild(el("span", null, side === "from"
      ? t("analytics-brush-from", "From")
      : t("analytics-brush-to", "To")));
    var input = document.createElement("input");
    input.type = "datetime-local";
    input.step = "3600";
    input.addEventListener("change", function () {
      applyDates(model);
    });
    wrap.appendChild(input);
    return { wrap: wrap, input: input };
  }

  function bucketTime(model, index) {
    var start = Date.parse(model.series.start || "");
    if (!isFinite(start)) return null;
    return new Date(start + index * 3600 * 1000);
  }

  function applyDates(model) {
    var ui = model.ui;
    var from = Date.parse(ui.__from.value);
    var to = Date.parse(ui.__to.value);
    var start = Date.parse(model.series.start || "");
    if (!isFinite(start) || !isFinite(from) || !isFinite(to)) return;
    var count = model.series.buckets.length;
    var a = Math.round((from - start) / 3600000);
    var b = Math.round((to - start) / 3600000);
    model.selection = {
      from: Math.max(0, Math.min(count - 1, a)),
      to: Math.max(0, Math.min(count - 1, b)),
    };
    if (model.selection.from > model.selection.to) {
      var swap = model.selection.from;
      model.selection.from = model.selection.to;
      model.selection.to = swap;
    }
    renderUI(model.ui, model);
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
        if (event.shiftKey) {
          if (!model.selection) model.selection = { from: model.cursor, to: next };
          model.selection.to = next;
        } else {
          model.selection = { from: next, to: next };
        }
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
      }
    });
  }

  function renderUI(ui, model) {
    model.ui = ui;
    var series = model.series;
    var count = series.buckets.length;
    if (!model.selection) model.selection = { from: 0, to: count - 1 };
    var from = Math.min(model.selection.from, model.selection.to);
    var to = Math.max(model.selection.from, model.selection.to);
    var selected = slice(series, from, to);
    var total = aggregate(series, selected);
    var before = baseline(series, from, to);
    var full = from === 0 && to === count - 1;

    ui.__crumbs.textContent = full
      ? t("analytics-brush-all", "All {count} intervals", { count: count })
      : series.buckets[from].label + " – " + series.buckets[to].label;

    var meta = [];
    meta.push(t("analytics-brush-unit", "Unit: {unit}", { unit: fmt(series, 1).replace(/^[-\d.,]+\s*/, "") }));
    meta.push(before == null
      ? t("analytics-brush-baseline-none", "Baseline: not enough earlier data")
      : t("analytics-brush-baseline", "Baseline: {value} in the previous {count}", {
        value: fmt(series, before),
        count: t("analytics-brush-intervals", "{count} intervals", { count: to - from + 1 }),
      }));
    meta.push(t("analytics-brush-timezone", "Timezone: {tz}", { tz: timezone() }));
    meta.push(model.stale
      ? t("analytics-brush-stale", "Stale — showing the last valid refresh at {time}", {
        time: clock(model.lastRefresh),
      })
      : t("analytics-brush-refreshed", "Refreshed {time}", { time: clock(model.lastRefresh) }));
    ui.__meta.textContent = meta.join(" · ");
    ui.__meta.classList.toggle("is-stale", !!model.stale);

    var statusText = t("analytics-brush-totals", "{range}: {total} across {count} intervals", {
      range: full ? t("analytics-brush-all-short", "All intervals") : series.buckets[from].label + "–" + series.buckets[to].label,
      total: fmt(series, total),
      count: to - from + 1,
    });
    ui.__status.textContent = statusText;

    var start = bucketTime(model, from);
    var end = bucketTime(model, to);
    if (start && ui.__from.value !== toLocal(start)) ui.__from.value = toLocal(start);
    if (end && ui.__to.value !== toLocal(end)) ui.__to.value = toLocal(end);

    drawPlot(ui.__plot, model, from, to);
    ui.__tableBtn.setAttribute("aria-pressed", model.expanded ? "true" : "false");
    if (model.expanded) renderTable(ui.__table, series, selected);
    else ui.__table.textContent = "";
  }

  function toLocal(date) {
    var pad = function (n) { return String(n).padStart(2, "0"); };
    return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) +
      "T" + pad(date.getHours()) + ":00";
  }

  function drawPlot(plot, model, from, to) {
    var series = model.series;
    var count = series.buckets.length;
    var max = series.buckets.reduce(function (m, b) { return Math.max(m, b.value); }, 0) || 1;
    var slot = (PLOT_W - PAD_X * 2) / count;
    while (plot.firstChild) plot.removeChild(plot.firstChild);

    series.buckets.forEach(function (bucket, index) {
      var height = Math.max(0, (bucket.value / max) * (PLOT_H - 20));
      var bar = document.createElementNS(SVG_NS, "rect");
      bar.setAttribute("x", String(PAD_X + index * slot + 1));
      bar.setAttribute("y", String(PLOT_H - 16 - height));
      bar.setAttribute("width", String(Math.max(1, slot - 2)));
      bar.setAttribute("height", String(height));
      bar.setAttribute("class", index >= from && index <= to ? "ab-bar-in" : "ab-bar-out");
      plot.appendChild(bar);
    });

    var band = document.createElementNS(SVG_NS, "rect");
    band.setAttribute("x", String(PAD_X + from * slot));
    band.setAttribute("y", "0");
    band.setAttribute("width", String((to - from + 1) * slot));
    band.setAttribute("height", String(PLOT_H - 16));
    band.setAttribute("class", "ab-band");
    plot.appendChild(band);

    var cursorX = PAD_X + model.cursor * slot + slot / 2;
    var cursor = document.createElementNS(SVG_NS, "line");
    cursor.setAttribute("x1", String(cursorX));
    cursor.setAttribute("x2", String(cursorX));
    cursor.setAttribute("y1", "0");
    cursor.setAttribute("y2", String(PLOT_H - 16));
    cursor.setAttribute("class", "ab-cursor");
    plot.appendChild(cursor);

    var axis = document.createElementNS(SVG_NS, "text");
    axis.setAttribute("x", String(PAD_X));
    axis.setAttribute("y", String(PLOT_H - 2));
    axis.setAttribute("class", "ab-axis");
    axis.textContent = series.buckets[0].label + " → " + series.buckets[count - 1].label;
    plot.appendChild(axis);

    plot.setAttribute("aria-label", t("analytics-brush-plot", "Chart from {first} to {last}", {
      first: series.buckets[0].label,
      last: series.buckets[count - 1].label,
    }));
  }

  function renderTable(host, series, buckets) {
    host.textContent = "";
    var table = el("table", "ab-table");
    var caption = el("caption", null, t("analytics-brush-table-caption", "Records behind the selected intervals"));
    table.appendChild(caption);
    var head = el("tr");
    [t("analytics-brush-col-interval", "Interval"),
      t("analytics-brush-col-value", "Value")].forEach(function (label) {
      var th = el("th", null, label);
      th.scope = "col";
      head.appendChild(th);
    });
    var thead = el("thead");
    thead.appendChild(head);
    table.appendChild(thead);
    var tbody = el("tbody");
    buckets.forEach(function (bucket) {
      var row = el("tr");
      row.appendChild(el("td", null, bucket.label));
      row.appendChild(el("td", null, fmt(series, bucket.value)));
      tbody.appendChild(row);
    });
    var foot = el("tr", "ab-total");
    foot.appendChild(el("th", null, t("analytics-brush-total", "Total")));
    foot.appendChild(el("td", null, fmt(series, aggregate(series, buckets))));
    tbody.appendChild(foot);
    table.appendChild(tbody);
    host.appendChild(table);
  }

  function exportCsv(model) {
    var series = model.series;
    var from = Math.min(model.selection.from, model.selection.to);
    var to = Math.max(model.selection.from, model.selection.to);
    var rows = [["interval", series.metric, "unit", "aggregate"]];
    var buckets = slice(series, from, to);
    buckets.forEach(function (bucket) {
      rows.push([bucket.label, bucket.value, series.unit, series.aggregate]);
    });
    rows.push(["total", aggregate(series, buckets), series.unit, series.aggregate]);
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
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") return;
    var series = model.series;
    var from = Math.min(model.selection.from, model.selection.to);
    var to = Math.max(model.selection.from, model.selection.to);
    var buckets = slice(series, from, to);
    var before = baseline(series, from, to);
    window.GBEntityChat.open({
      app: "analytics",
      entity: { type: "metric", id: series.metric, label: series.metric },
      facts: [
        { label: t("analytics-brush-metric", "Metric"), value: series.metric },
        { label: t("analytics-brush-interval-label", "Interval"), value: series.interval },
        { label: t("analytics-brush-range", "Range"), value: series.buckets[from].label + "–" + series.buckets[to].label },
        { label: t("analytics-brush-total-label", "Total"), value: fmt(series, aggregate(series, buckets)) },
        { label: t("analytics-brush-baseline-label", "Baseline"), value: before == null ? "—" : fmt(series, before) },
      ],
      allowedFilters: series.filters || [],
      question: t("analytics-brush-question", "Explain this change against the previous interval."),
      verify: function () {
        var url = (model.container && model.container.getAttribute("hx-get")) || "";
        if (!url) return true;
        return fetch(url.replace(/\?.*$/, ""), { credentials: "same-origin" })
          .then(function (response) { return response.ok; })
          .catch(function () { return false; });
      },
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
    var panel = container.closest ? container.closest(".chart-panel") : null;
    var model = panel && panel.__gbBrush;
    if (!model) return;
    model.stale = true;
    if (panel.__gbBrushUI) renderUI(panel.__gbBrushUI, model);
  }

  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event && event.target;
    if (!target) return;
    if (target.classList && target.classList.contains("chart-container")) {
      var panel = target.closest ? target.closest(".chart-panel") : null;
      if (panel && panel.__gbBrushUI) {
        panel.__gbBrushUI.parentNode && panel.__gbBrushUI.parentNode.removeChild(panel.__gbBrushUI);
        panel.__gbBrushUI = null;
      }
      enhance(target);
      return;
    }
    enhanceAll(target);
  });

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
