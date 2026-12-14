"use strict";

/*
 * Series math and rendering primitives for the analytics brush (#3477).
 * Pure functions over the server payload so the selection, the table total and
 * the CSV export can never disagree.
 */
(function (window, document) {
  if (window.GBBrushChart) return;

  var SVG_NS = "http://www.w3.org/2000/svg";
  var PLOT_W = 600;
  var PLOT_H = 160;
  var PAD_X = 8;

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
    data.drilldown = String(data.drilldown || "/api/ui/analytics/drilldown");
    return data;
  }

  function unitLabel(series) {
    if (series.unit === "messages") return t("analytics-brush-unit-messages", "messages");
    if (series.unit === "s") return t("analytics-brush-unit-seconds", "s");
    return String(series.unit || "");
  }

  function fmt(series, value) {
    var number = series.unit === "s" ? value.toFixed(2) : String(Math.round(value * 100) / 100);
    return number + " " + unitLabel(series);
  }

  function aggregate(series, buckets) {
    if (!buckets.length) return 0;
    var total = buckets.reduce(function (sum, bucket) { return sum + bucket.value; }, 0);
    return series.aggregate === "avg" ? total / buckets.length : total;
  }

  function slice(series, from, to) {
    return series.buckets.slice(Math.min(from, to), Math.max(from, to) + 1);
  }

  function baseline(series, from, to) {
    var length = Math.abs(to - from) + 1;
    var start = Math.min(from, to) - length;
    if (start < 0) return null;
    return aggregate(series, series.buckets.slice(start, Math.min(from, to)));
  }

  function seriesHash(series) {
    return series.metric + ":" + series.buckets.map(function (b) {
      return b.label + "=" + b.value;
    }).join(",");
  }

  function bucketTime(series, index) {
    var start = Date.parse(series.start || "");
    if (!isFinite(start)) return null;
    return new Date(start + index * 3600 * 1000);
  }

  function toLocal(date) {
    var pad = function (n) { return String(n).padStart(2, "0"); };
    return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) +
      "T" + pad(date.getHours()) + ":00";
  }

  // Selection indexes become a half-open UTC window; the server never has to
  // interpret a label like "14:00" for the browser's timezone.
  function recordsUrl(series, from, to) {
    var start = bucketTime(series, from);
    var end = bucketTime(series, to + 1);
    if (!start || !end) return "";
    var base = series.drilldown || "/api/ui/analytics/drilldown";
    return base + (base.indexOf("?") === -1 ? "?" : "&") +
      "metric=" + encodeURIComponent(series.metric || "") +
      "&from=" + encodeURIComponent(start.toISOString()) +
      "&to=" + encodeURIComponent(end.toISOString());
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

  /** Visible selection summary: breadcrumb, units/baseline/timezone/refresh and totals. */
  function describe(series, options) {
    var opts = options || {};
    var count = series.buckets.length;
    var to = opts.to == null ? count - 1 : opts.to;
    var from = opts.from == null ? 0 : opts.from;
    var buckets = slice(series, from, to);
    var before = baseline(series, from, to);
    var full = from === 0 && to === count - 1;
    var range = series.buckets[from].label + "–" + series.buckets[to].label;
    var refreshed = opts.lastRefresh || new Date();
    return {
      crumbs: full
        ? t("analytics-brush-all", "All {count} intervals", { count: count })
        : series.buckets[from].label + " – " + series.buckets[to].label,
      meta: [
        t("analytics-brush-unit", "Unit: {unit}", { unit: unitLabel(series) }),
        before == null
          ? t("analytics-brush-baseline-none", "Baseline: not enough earlier data")
          : t("analytics-brush-baseline", "Baseline: {value} over the previous {count}", {
            value: fmt(series, before),
            count: t("analytics-brush-intervals", "{count} intervals", { count: to - from + 1 }),
          }),
        t("analytics-brush-timezone", "Timezone: {tz}", { tz: timezone() }),
        opts.stale
          ? t("analytics-brush-stale", "Stale — last valid refresh at {time}", { time: clock(refreshed) })
          : t("analytics-brush-refreshed", "Refreshed {time}", { time: clock(refreshed) }),
      ],
      status: t("analytics-brush-totals", "{range}: {total} across {count} intervals", {
        range: full ? t("analytics-brush-all-short", "All intervals") : range,
        total: fmt(series, aggregate(series, buckets)),
        count: to - from + 1,
      }),
    };
  }

  function drawPlot(plot, series, from, to, cursor) {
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

    var cursorX = PAD_X + cursor * slot + slot / 2;
    var line = document.createElementNS(SVG_NS, "line");
    line.setAttribute("x1", String(cursorX));
    line.setAttribute("x2", String(cursorX));
    line.setAttribute("y1", "0");
    line.setAttribute("y2", String(PLOT_H - 16));
    line.setAttribute("class", "ab-cursor");
    plot.appendChild(line);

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
      th.setAttribute("scope", "col");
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
    var buckets = slice(series, from, to);
    var rows = [["interval", series.metric, "unit", "aggregate"]];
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

  window.GBBrushChart = {
    parseSeries: parseSeries,
    unitLabel: unitLabel,
    fmt: fmt,
    aggregate: aggregate,
    slice: slice,
    baseline: baseline,
    seriesHash: seriesHash,
    bucketTime: bucketTime,
    toLocal: toLocal,
    recordsUrl: recordsUrl,
    describe: describe,
    drawPlot: drawPlot,
    renderTable: renderTable,
    exportCsv: exportCsv,
  };
})(window, document);
