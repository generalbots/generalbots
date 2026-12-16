"use strict";

/*
 * Analytics — accessible panel for the comparable-period investigation (#4105).
 *
 * Adds "Compare similar periods" to each timeseries panel. The table shows the
 * typical (median) value, the observed value, the difference, the change, the
 * alert rule, every comparable date and — from `analytics-segments.js` — the
 * segment contributions with their residual.
 *
 * The on-demand record drill reuses the brush records endpoint. Closing the
 * panel only hides it: the brush model and its selected interval are untouched,
 * so the operator returns to the same dashboard state.
 */
(function (window, document) {
  if (window.GBAnalyticsInvestigationPanel) return;

  var counter = 0;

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

  function finite(value) {
    if (value == null || value === "" || typeof value === "boolean") return null;
    var parsed = Number(value);
    return isFinite(parsed) ? parsed : null;
  }

  function format(series, value) {
    var api = window.GBAnalyticsInvestigation;
    return api ? api.format(series, value) : String(value == null ? "" : value);
  }

  function signed(series, value) {
    var parsed = finite(value);
    if (parsed == null) return t("analytics-brush-no-value", "—");
    return (parsed > 0 ? "+" : "") + format(series, parsed);
  }

  function percentText(value) {
    var parsed = finite(value);
    if (parsed == null) return t("analytics-brush-no-value", "—");
    return (parsed > 0 ? "+" : "") + (Math.round(parsed * 100) / 100) + "%";
  }

  function status(series, result) {
    if (result.state === "insufficient") {
      return t("analytics-investigation-status-insufficient",
        "Not enough comparable history: {count} of {minimum} intervals required.",
        { count: result.samples.length, minimum: result.minHistory });
    }
    if (result.state === "empty") {
      return t("analytics-investigation-status-empty", "No comparable intervals for this selection.");
    }
    if (result.state === "incomplete") {
      return t("analytics-investigation-status-incomplete",
        "This interval is incomplete, so it cannot be compared.");
    }
    if (result.state === "missing") {
      return t("analytics-investigation-status-missing",
        "This interval has no data, so it cannot be compared.");
    }
    if (result.state === "no-denominator") {
      return t("analytics-investigation-status-no-denominator",
        "This interval has no denominator, so no rate can be compared.");
    }
    return t("analytics-investigation-status-ok",
      "Typical {expected}, observed {observed}, difference {delta} on {count} comparable intervals.", {
        expected: format(series, result.expected),
        observed: format(series, result.observedValue),
        delta: signed(series, result.delta),
        count: result.samples.length,
      });
  }

  function summaryTable(series, result) {
    var table = el("table", "ab-table ab-investigation-table");
    table.appendChild(el("caption", null, t("analytics-investigation-table-caption",
      "Typical value, observed value and the difference for the selected interval")));
    var head = el("tr");
    [t("analytics-investigation-metric-label", "Measure"),
      t("analytics-investigation-value-label", "Value")].forEach(function (label) {
      var cell = el("th", null, label);
      cell.setAttribute("scope", "col");
      head.appendChild(cell);
    });
    var thead = el("thead");
    thead.appendChild(head);
    table.appendChild(thead);
    var body = el("tbody");
    [
      [t("analytics-investigation-observed", "Observed"), format(series, result.observedValue)],
      [t("analytics-investigation-expected", "Typical (median)"), format(series, result.expected)],
      [t("analytics-investigation-delta", "Difference"), signed(series, result.delta)],
      [t("analytics-investigation-change", "Change"), result.changePercent == null
        ? t("analytics-brush-no-value", "—") : percentText(result.changePercent)],
    ].forEach(function (pair) {
      var row = el("tr");
      var label = el("th", null, pair[0]);
      label.setAttribute("scope", "row");
      row.appendChild(label);
      row.appendChild(el("td", null, pair[1]));
      body.appendChild(row);
    });
    table.appendChild(body);
    return table;
  }

  function samplesTable(series, result) {
    if (!result.samples.length) return null;
    var table = el("table", "ab-table ab-investigation-samples");
    table.appendChild(el("caption", null, t("analytics-investigation-samples",
      "Comparable intervals")));
    var head = el("tr");
    [t("analytics-investigation-sample-date", "Date"),
      t("analytics-investigation-sample-value", "Value")].forEach(function (label) {
      var cell = el("th", null, label);
      cell.setAttribute("scope", "col");
      head.appendChild(cell);
    });
    var thead = el("thead");
    thead.appendChild(head);
    table.appendChild(thead);
    var body = el("tbody");
    result.samples.forEach(function (sample) {
      var row = el("tr");
      row.appendChild(el("td", null, sample.date.slice(0, 16).replace("T", " ") + " UTC"));
      row.appendChild(el("td", null, format(series, sample.value)));
      body.appendChild(row);
    });
    table.appendChild(body);
    return table;
  }

  function thresholdNote(series, result) {
    if (result.threshold == null) {
      return el("p", "ab-records-note", t("analytics-investigation-no-rule",
        "No alert rule is configured for this metric."));
    }
    var message = t("analytics-investigation-threshold",
      "Alert rule: flagged when the absolute difference exceeds {threshold}.", {
        threshold: format(series, result.threshold),
      });
    var verdict = result.flagged == null
      ? t("analytics-investigation-not-evaluated", "The alert rule was not evaluated for this interval.")
      : t(result.flagged ? "analytics-investigation-flagged" : "analytics-investigation-not-flagged",
        result.flagged ? "Flagged by the configured alert rule."
          : "Within the alert rule — not flagged.");
    message += " " + verdict;
    var note = el("p", "ab-records-note", message);
    note.setAttribute("data-investigation-flag",
      result.flagged == null ? "not-evaluated" : result.flagged ? "flagged" : "clear");
    return note;
  }

  function render(state) {
    var series = state.series;
    var result = state.result;
    state.status.textContent = status(series, result);
    state.status.classList.toggle("is-stale", result.state !== "ok");
    state.summary.textContent = "";
    state.samples.textContent = "";
    state.segments.textContent = "";
    state.records.textContent = "";
    state.records.hidden = true;

    state.summary.appendChild(summaryTable(series, result));
    state.summary.appendChild(thresholdNote(series, result));
    state.summary.appendChild(el("p", "ab-records-note", t(
      "analytics-investigation-minimum", "Minimum history: {count} intervals.", {
        count: result.minHistory,
      })));
    if (result.excluded.incomplete || result.excluded.missing || result.excluded.noDenominator) {
      state.summary.appendChild(el("p", "ab-records-note", t(
        "analytics-investigation-excluded",
        "Excluded: {incomplete} incomplete, {missing} missing, {noDenominator} without denominator.", {
          incomplete: result.excluded.incomplete,
          missing: result.excluded.missing,
          noDenominator: result.excluded.noDenominator,
        })));
    }
    if (result.state === "ok" && result.expected === 0) {
      state.summary.appendChild(el("p", "ab-records-note", t(
        "analytics-investigation-zero-baseline",
        "Typical value is zero, so a percentage change is not defined.")));
    }
    var samples = samplesTable(series, result);
    if (samples) state.samples.appendChild(samples);

    var segments = window.GBAnalyticsSegments;
    if (result.state === "ok" && segments && typeof segments.analyze === "function") {
      var analysis = segments.analyze(series, result.cohortBuckets, result.observedBucket);
      if (analysis && analysis.rows.length) segments.render(state.segments, series, analysis);
    }
  }

  function open(state, focus) {
    var api = window.GBAnalyticsInvestigation;
    var fresh = api && api.parse(state.container);
    if (fresh) state.series = fresh;
    var model = state.panel.__gbBrush;
    var selection = model && model.selection;
    var observedIndex = selection
      ? Math.min(selection.from, selection.to)
      : state.series.buckets.length - 1;
    state.result = api.analyze(state.series, { observedIndex: observedIndex });
    render(state);
    state.section.hidden = false;
    state.button.setAttribute("aria-expanded", "true");
    if (focus !== false && state.section.focus) state.section.focus();
  }

  function close(state) {
    state.section.hidden = true;
    state.button.setAttribute("aria-expanded", "false");
    if (window.GBBrushRecords && typeof window.GBBrushRecords.clear === "function") {
      window.GBBrushRecords.clear(state.records);
    }
    var plot = state.panel.querySelector && state.panel.querySelector(".ab-plot");
    if (plot && plot.focus) plot.focus();
  }

  function toolbar(panel, button) {
    var actions = panel.querySelector && panel.querySelector(".ab-actions");
    if (actions) {
      actions.appendChild(button);
      return;
    }
    var host = el("div", "ab-actions ab-investigation-actions");
    host.appendChild(button);
    panel.appendChild(host);
  }

  function build(container) {
    if (!container) return null;
    var api = window.GBAnalyticsInvestigation;
    if (!api) return null;
    var series = api.parse(container);
    if (!series) return null;
    var panel = (container.closest && container.closest(".chart-panel")) || container.parentNode;
    if (!panel) return null;
    var existing = panel.__gbInvestigation;
    if (existing) {
      existing.container = container;
      if (!panel.contains || !panel.contains(existing.button)) toolbar(panel, existing.button);
      if (!existing.section.hidden) open(existing, false);
      return existing;
    }

    var id = "gb-investigation-" + (counter += 1);
    var button = el("button", "ab-btn", t("analytics-investigation-open",
      "Compare similar periods"));
    button.type = "button";
    button.setAttribute("aria-expanded", "false");
    button.setAttribute("aria-controls", id);
    button.setAttribute("data-investigation-open", "");

    var section = el("section", "ab-investigation ab-panel");
    section.id = id;
    section.hidden = true;
    section.tabIndex = -1;
    section.setAttribute("aria-label", t("analytics-investigation-title", "Comparable periods"));
    section.setAttribute("data-investigation-panel", "");

    var heading = el("h4", "ab-investigation-title", t("analytics-investigation-title",
      "Comparable periods"));
    var statusNode = el("p", "ab-selection");
    statusNode.setAttribute("role", "status");
    statusNode.setAttribute("aria-live", "polite");
    statusNode.setAttribute("aria-atomic", "true");
    var summary = el("div", "ab-investigation-summary");
    var samples = el("div", "ab-investigation-samples-wrap");
    var segments = el("div", "ab-investigation-segments-wrap");
    var records = el("div", "ab-investigation-records");
    records.hidden = true;

    var drill = el("button", "ab-btn", t("analytics-investigation-drill",
      "Records behind this interval"));
    drill.type = "button";
    drill.setAttribute("data-investigation-drill", "");
    drill.addEventListener("click", function () {
      records.hidden = false;
      var recordsApi = window.GBBrushRecords;
      if (recordsApi && typeof recordsApi.load === "function") {
        recordsApi.load(records, state.series, state.result.observedIndex, state.result.observedIndex);
      }
    });

    var back = el("button", "ab-btn", t("analytics-investigation-back",
      "Back to the selected interval"));
    back.type = "button";
    back.setAttribute("data-investigation-back", "");
    back.addEventListener("click", function () { close(state); });

    var footer = el("div", "ab-actions");
    footer.appendChild(drill);
    footer.appendChild(back);
    section.appendChild(heading);
    section.appendChild(statusNode);
    section.appendChild(summary);
    section.appendChild(samples);
    section.appendChild(segments);
    section.appendChild(footer);
    section.appendChild(records);

    var state = {
      panel: panel,
      container: container,
      series: series,
      button: button,
      section: section,
      status: statusNode,
      summary: summary,
      samples: samples,
      segments: segments,
      records: records,
      result: null,
    };
    panel.__gbInvestigation = state;
    toolbar(panel, button);
    panel.appendChild(section);
    button.addEventListener("click", function () {
      if (section.hidden) open(state);
      else close(state);
    });
    return state;
  }

  function mountAll(root) {
    var scope = root || document;
    if (!scope.querySelectorAll) return;
    scope.querySelectorAll(".chart-container").forEach(function (container) {
      if (container.querySelector("script.gb-chart-series")) build(container);
    });
  }

  function onSwap(event) {
    var target = event && (event.target || (event.detail && event.detail.target));
    if (!target || !target.querySelectorAll) return;
    if (target.classList && target.classList.contains("chart-container")) build(target);
    mountAll(target);
  }

  document.addEventListener("htmx:afterSwap", onSwap);
  document.addEventListener("htmx:load", onSwap);

  window.GBAnalyticsInvestigationPanel = {
    mount: build,
    mountAll: mountAll,
  };

  function boot() {
    mountAll(document);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window, document);
