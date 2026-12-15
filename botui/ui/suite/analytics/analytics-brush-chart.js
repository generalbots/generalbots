"use strict";

/*
 * Series math and rendering primitives for the analytics brush (#3477).
 * Pure functions over the server payload so the selection, the table total and
 * the CSV export can never disagree.
 *
 * Rate/percentage rules live in analytics-brush-rate.js and history state in
 * analytics-brush-history.js; both are re-exported here so callers (and the
 * offline contract test) keep one public namespace.
 */
(function (window, document) {
  if (window.GBBrushChart) return;

  var rate = window.GBBrushRate;
  var history = window.GBBrushHistory;
  if (!rate || !history) return;

  var SVG_NS = "http://www.w3.org/2000/svg";
  var PLOT_W = 600;
  var PLOT_H = 160;
  var PAD_X = 8;
  var CSV_NO_DENOMINATOR = "no_denominator";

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
      var entry = { label: String(bucket.label || "") };
      entry.value = rate.finite(bucket.value);
      if (entry.value == null) entry.value = 0;
      if (bucket.numerator != null) entry.numerator = rate.finite(bucket.numerator);
      if (bucket.denominator != null) entry.denominator = rate.finite(bucket.denominator);
      return entry;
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
    var parsed = rate.finite(value);
    if (parsed == null) {
      return rate.isRate(series)
        ? t("analytics-brush-no-denominator", "No denominator")
        : t("analytics-brush-no-value", "—");
    }
    var number = series.unit === "s" ? parsed.toFixed(2) : String(Math.round(parsed * 100) / 100);
    var unit = unitLabel(series);
    if (!unit) return number;
    if (unit === "%") return number + "%";
    return number + " " + unit;
  }

  function aggregate(series, buckets) {
    if (!buckets || !buckets.length) return rate.isRate(series) ? null : 0;
    if (rate.isRate(series)) {
      if (rate.noDenominator(series, buckets)) return null;
      var weight = rate.totalDenominator(series, buckets);
      if (weight != null && weight > 0) {
        var numerator = 0;
        var complete = true;
        buckets.forEach(function (bucket) {
          var value = rate.finite(bucket.numerator);
          if (value == null) {
            complete = false;
            return;
          }
          numerator += value;
        });
        // Weighted rate: sum(numerator) / sum(denominator) — never the average
        // of percentages, which would let a tiny bucket dominate the total.
        if (complete) return (numerator / weight) * rate.rateScale(series);
      }
      var values = [];
      buckets.forEach(function (bucket) {
        var value = rate.bucketValue(series, bucket);
        if (value == null) return;
        values.push(value);
      });
      if (!values.length) return null;
      return values.reduce(function (sum, value) { return sum + value; }, 0) / values.length;
    }
    var total = buckets.reduce(function (sum, bucket) {
      return sum + rate.bucketValue(series, bucket);
    }, 0);
    return series.aggregate === "avg" ? total / buckets.length : total;
  }

  function slice(series, from, to) {
    return series.buckets.slice(Math.min(from, to), Math.max(from, to) + 1);
  }

  function previousBuckets(series, from, to) {
    var length = Math.abs(to - from) + 1;
    var start = Math.min(from, to) - length;
    if (start < 0) return [];
    return series.buckets.slice(start, Math.min(from, to));
  }

  function baseline(series, from, to) {
    var previous = previousBuckets(series, from, to);
    if (!previous.length) return null;
    return aggregate(series, previous);
  }

  function seriesHash(series) {
    return series.metric + ":" + series.start + ":" + series.interval + ":" + series.buckets.map(function (b) {
      return b.label + "=" + b.value;
    }).join(",");
  }

  function bucketMilliseconds(series) {
    var interval = /^(\d+)(m|h|d)$/.exec(series.interval || "");
    var units = { m: 60000, h: 3600000, d: 86400000 };
    return interval ? Number(interval[1]) * units[interval[2]] : 3600000;
  }

  function bucketTime(series, index) {
    var start = Date.parse(series.start || "");
    if (!isFinite(start)) return null;
    return new Date(start + index * bucketMilliseconds(series));
  }

  function toLocal(date) {
    var pad = function (n) { return String(n).padStart(2, "0"); };
    return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) +
      "T" + pad(date.getHours()) + ":" + pad(date.getMinutes());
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

  function rangeLabel(series, from, to) {
    var count = series.buckets.length;
    var full = from === 0 && to === count - 1;
    return full
      ? t("analytics-brush-all-short", "All intervals")
      : series.buckets[from].label + " – " + series.buckets[to].label;
  }

  /** Visible selection summary: breadcrumb, units/baseline/timezone/refresh and totals. */
  function describe(series, options) {
    var opts = options || {};
    var count = series.buckets.length;
    var to = opts.to == null ? count - 1 : opts.to;
    var from = opts.from == null ? 0 : opts.from;
    var buckets = slice(series, from, to);
    var before = baseline(series, from, to);
    var previous = previousBuckets(series, from, to);
    var total = aggregate(series, buckets);
    var full = from === 0 && to === count - 1;
    var refreshed = opts.lastRefresh || new Date();
    var label = rangeLabel(series, from, to);

    var baselineLine;
    if (before != null) {
      baselineLine = t("analytics-brush-baseline", "Baseline: {value} over the previous {count}", {
        value: fmt(series, before),
        count: t("analytics-brush-intervals", "{count} intervals", { count: to - from + 1 }),
      });
    } else if (previous.length && rate.noDenominator(series, previous)) {
      baselineLine = t("analytics-brush-baseline-no-denominator",
        "Baseline: no denominator in the previous {count}", {
          count: t("analytics-brush-intervals", "{count} intervals", { count: previous.length }),
        });
    } else {
      baselineLine = t("analytics-brush-baseline-none", "Baseline: not enough earlier data");
    }

    return {
      crumbs: full
        ? t("analytics-brush-all", "All {count} intervals", { count: count })
        : series.buckets[from].label + " – " + series.buckets[to].label,
      meta: [
        t("analytics-brush-unit", "Unit: {unit}", { unit: unitLabel(series) }),
        baselineLine,
        t("analytics-brush-timezone", "Timezone: {tz}", { tz: timezone() }),
        opts.stale
          ? t("analytics-brush-stale", "Stale — last valid refresh at {time}", { time: clock(refreshed) })
          : t("analytics-brush-refreshed", "Refreshed {time}", { time: clock(refreshed) }),
      ],
      status: total == null
        ? t("analytics-brush-no-denominator-status",
          "{range}: no denominator in this range — no rate can be shown", { range: label })
        : t("analytics-brush-totals", "{range}: {total} across {count} intervals", {
          range: label,
          total: fmt(series, total),
          count: to - from + 1,
        }),
    };
  }

  function drawPlot(plot, series, from, to, cursor) {
    var count = series.buckets.length;
    var max = series.buckets.reduce(function (m, b) {
      var value = rate.bucketValue(series, b);
      return Math.max(m, value == null ? 0 : value);
    }, 0) || 1;
    var slot = (PLOT_W - PAD_X * 2) / count;
    while (plot.firstChild) plot.removeChild(plot.firstChild);

    series.buckets.forEach(function (bucket, index) {
      var value = rate.bucketValue(series, bucket);
      var height = value == null ? 0 : Math.max(0, (value / max) * (PLOT_H - 20));
      var bar = document.createElementNS(SVG_NS, "rect");
      bar.setAttribute("x", String(PAD_X + index * slot + 1));
      bar.setAttribute("y", String(PLOT_H - 16 - height));
      bar.setAttribute("width", String(Math.max(1, slot - 2)));
      bar.setAttribute("height", String(height));
      var baseClass = index >= from && index <= to ? "ab-bar-in" : "ab-bar-out";
      bar.setAttribute("class", value == null ? baseClass + " ab-bar-missing" : baseClass);
      if (value == null) {
        var title = document.createElementNS(SVG_NS, "title");
        title.textContent = t("analytics-brush-no-denominator", "No denominator");
        bar.appendChild(title);
      }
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
      var value = rate.bucketValue(series, bucket);
      var row = el("tr");
      row.appendChild(el("td", null, bucket.label));
      row.appendChild(el("td", value == null ? "ab-no-denominator" : null, fmt(series, value)));
      tbody.appendChild(row);
    });
    var total = aggregate(series, buckets);
    var foot = el("tr", "ab-total");
    foot.appendChild(el("th", null, t("analytics-brush-total", "Total")));
    foot.appendChild(el("td", total == null ? "ab-no-denominator" : null, fmt(series, total)));
    tbody.appendChild(foot);
    table.appendChild(tbody);
    host.appendChild(table);
  }

  function csvValue(series, bucket) {
    var value = rate.bucketValue(series, bucket);
    if (value == null && rate.isRate(series)) return CSV_NO_DENOMINATOR;
    return value;
  }

  function exportCsv(model) {
    var series = model.series;
    var from = Math.min(model.selection.from, model.selection.to);
    var to = Math.max(model.selection.from, model.selection.to);
    var buckets = slice(series, from, to);
    var rows = [["interval", series.metric, "unit", "aggregate"]];
    buckets.forEach(function (bucket) {
      rows.push([bucket.label, csvValue(series, bucket), series.unit, series.aggregate]);
    });
    var total = aggregate(series, buckets);
    rows.push([
      "total",
      total == null && rate.isRate(series) ? CSV_NO_DENOMINATOR : total,
      series.unit,
      series.aggregate,
    ]);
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
    HISTORY_KEY: history.HISTORY_KEY,
    parseSeries: parseSeries,
    isRate: rate.isRate,
    noDenominator: rate.noDenominator,
    totalDenominator: rate.totalDenominator,
    bucketValue: rate.bucketValue,
    selectionState: history.selectionState,
    clampSelection: history.clampSelection,
    mergeHistoryState: history.mergeHistoryState,
    readHistoryState: history.readHistoryState,
    readHistoryFilter: history.readHistoryFilter,
    readHistoryMetrics: history.readHistoryMetrics,
    unitLabel: unitLabel,
    fmt: fmt,
    aggregate: aggregate,
    slice: slice,
    baseline: baseline,
    seriesHash: seriesHash,
    bucketTime: bucketTime,
    bucketMilliseconds: bucketMilliseconds,
    toLocal: toLocal,
    recordsUrl: recordsUrl,
    describe: describe,
    drawPlot: drawPlot,
    renderTable: renderTable,
    exportCsv: exportCsv,
  };
})(window, document);
