#!/usr/bin/env node
"use strict";

/* #4105 — investigate an abnormal interval against comparable weekdays and
 * isolate contributing segments. Loads the production modules in a small DOM;
 * no server, model, browser or network is used. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const document = createDocument();
const sandbox = { document, console };
sandbox.window = sandbox;
vm.createContext(sandbox);
function load(file) {
  const filename = path.resolve(__dirname, "../analytics/", file);
  vm.runInContext(fs.readFileSync(filename, "utf8"), sandbox, { filename });
}

/* Monday 09:00 in Europe/Berlin across the winter→summer offset change. */
const starts = [
  "2026-01-05T08:00:00Z",
  "2026-01-12T08:00:00Z",
  "2026-02-02T08:00:00Z",
  "2026-03-30T07:00:00Z",
  "2026-04-06T07:00:00Z",
];
const segmentWeeks = [
  { channel: 40, other: 55 },
  { channel: 45, other: 55 },
  { channel: 45, other: 55 },
  { channel: 50, other: 55 },
  { channel: 95, other: 65 },
];
const values = [95, 100, 100, 105, 160];
function seriesWith(valuesIn, segmentSets, extra) {
  return Object.assign({
    metric: "messages",
    unit: "messages",
    aggregate: "sum",
    interval: "1h",
    start: starts[0],
    timeZone: "Europe/Berlin",
    minHistory: 3,
    alertThreshold: 40,
    buckets: starts.map((start, index) => ({
      label: "Mon 09",
      start: start,
      value: valuesIn[index],
      segments: segmentSets[index],
    })),
  }, extra || {});
}
const series = seriesWith(values, segmentWeeks);
const chartPayload = document.createElement("div");
chartPayload.className = "chart-panel";
const container = document.createElement("div");
container.className = "chart-container";
const payload = document.createElement("script");
payload.className = "gb-chart-series";
payload.setAttribute("type", "application/json");
payload.textContent = JSON.stringify(series);
container.appendChild(payload);
chartPayload.appendChild(container);
document.body.appendChild(chartPayload);

load("analytics-brush-rate.js");
load("analytics-investigation.js");
load("analytics-segments.js");
load("analytics-investigation-panel.js");

const investigation = sandbox.GBAnalyticsInvestigation;
const segments = sandbox.GBAnalyticsSegments;
assert.ok(investigation && segments, "both investigation modules load");

/* Comparable cohort: same Monday 09:00 across the DST offset change. */
const result = investigation.analyze(series, { observedIndex: 4 });
assert.equal(result.state, "ok");
assert.equal(result.expected, 100, "median of 95, 100, 100 and 105");
assert.equal(result.observedValue, 160);
assert.equal(result.delta, 60);
assert.equal(result.changePercent, 60);
assert.equal(result.samples.length, 4);
assert.deepEqual(Array.from(result.samples, (sample) => sample.value), [95, 100, 100, 105]);
assert.ok(result.samples.every((sample) => sample.hour === 9));
assert.ok(result.samples.every((sample) => sample.weekday === 1));
assert.ok(result.samples.every((sample) => sample.date.startsWith("2026-")));
assert.equal(result.minHistory, 3);
assert.equal(result.threshold, 40);
assert.equal(result.flagged, true, "an absolute difference over 40 is flagged");
assert.deepEqual(Object.assign({}, result.excluded), { incomplete: 0, missing: 0, noDenominator: 0 });

/* A comparison inside the configured rule is still shown, marked not flagged. */
const calm = investigation.analyze(seriesWith([95, 100, 100, 105, 120], segmentWeeks),
  { observedIndex: 4 });
assert.equal(calm.state, "ok");
assert.equal(calm.delta, 20);
assert.equal(calm.flagged, false, "within the alert rule — not flagged");
assert.equal(calm.samples.length, 4);

/* DST: the repeated fall-back hour is the same slot; the spring gap is absent. */
const fallBackA = investigation.slotOf(new Date("2026-10-25T00:30:00Z"), "Europe/Berlin");
const fallBackB = investigation.slotOf(new Date("2026-10-25T01:30:00Z"), "Europe/Berlin");
assert.deepEqual(Object.assign({}, fallBackA), Object.assign({}, fallBackB), "both fall-back halves map to Sunday 02:00");
assert.equal(fallBackA.key, "0:2");
assert.equal(investigation.slotOf(new Date("2026-03-29T01:00:00Z"), "Europe/Berlin").hour, 3,
  "02:00 does not exist on the spring-forward day");

/* Incomplete, missing and zero-denominator buckets never enter the cohort. */
const dirtyStarts = [
  "2026-01-05T08:00:00Z",
  "2026-01-12T08:00:00Z",
  "2026-02-09T08:00:00Z",
  "2026-02-16T08:00:00Z",
  "2026-03-16T08:00:00Z",
  "2026-04-06T07:00:00Z",
];
const dirtyValues = [95, 100, 1000, null, 105, 160];
const dirty = {
  metric: "messages", unit: "messages", aggregate: "sum", interval: "1h",
  start: dirtyStarts[0], timeZone: "Europe/Berlin", minHistory: 3, alertThreshold: 40,
  buckets: dirtyStarts.map((start, index) => ({
    label: "Mon 09", start, value: dirtyValues[index],
    complete: index === 2 ? false : true,
  })),
};
const dirtyResult = investigation.analyze(dirty, { observedIndex: 5 });
assert.equal(dirtyResult.state, "ok");
assert.equal(dirtyResult.expected, 100);
assert.equal(dirtyResult.samples.length, 3, "only the three complete present weeks");
assert.deepEqual(Object.assign({}, dirtyResult.excluded), { incomplete: 1, missing: 1, noDenominator: 0 });

/* Low sample size states the rule instead of fabricating a typical value. */
const shortStarts = [
  "2026-01-05T08:00:00Z",
  "2026-01-12T08:00:00Z",
  "2026-04-06T07:00:00Z",
];
const short = {
  metric: "messages", unit: "messages", aggregate: "sum", interval: "1h",
  start: shortStarts[0], timeZone: "Europe/Berlin", minHistory: 3,
  buckets: shortStarts.map((start, index) => ({ label: "Mon 09", start, value: [95, 100, 160][index] })),
};
const shortResult = investigation.analyze(short, { observedIndex: 2 });
assert.equal(shortResult.state, "insufficient");
assert.equal(shortResult.expected, null);
assert.equal(shortResult.samples.length, 2);
assert.equal(shortResult.minHistory, 3);

/* Zero baseline: the difference is shown, the percentage is undefined. */
const zero = seriesWith([0, 0, 0, 0, 5], [{}, {}, {}, {}, {}]);
const zeroResult = investigation.analyze(zero, { observedIndex: 4 });
assert.equal(zeroResult.state, "ok");
assert.equal(zeroResult.expected, 0);
assert.equal(zeroResult.delta, 5);
assert.equal(zeroResult.changePercent, null, "zero baseline never becomes Infinity");

/* A missing observed bucket is not a zero; a partial hour is incomplete. */
const missing = seriesWith([95, 100, 100, 105, null], segmentWeeks);
assert.equal(investigation.analyze(missing, { observedIndex: 4 }).state, "missing");
const partialObserved = seriesWith(values, segmentWeeks);
partialObserved.buckets[4].complete = false;
const partialResult = investigation.analyze(partialObserved, { observedIndex: 4 });
assert.equal(partialResult.state, "incomplete");
assert.equal(partialResult.expected, null);

/* No configured rule is reported as such, never invented. */
const noRule = seriesWith(values, segmentWeeks, { alertThreshold: undefined });
const noRuleResult = investigation.analyze(noRule, { observedIndex: 4 });
assert.equal(noRuleResult.threshold, null);
assert.equal(noRuleResult.flagged, null);

/* Additive segments reconcile against one cohort; the residual is explicit. */
const reference = series.buckets.slice(0, 4);
const analysis = segments.analyze(series, reference, series.buckets[4]);
const channel = analysis.rows.find((row) => row.key === "channel");
const other = analysis.rows.find((row) => row.key === "other");
assert.equal(channel.expected, 45);
assert.equal(channel.observed, 95);
assert.equal(channel.contribution, 50);
assert.equal(other.expected, 55);
assert.equal(other.contribution, 10);
assert.equal(analysis.delta, 60);
assert.equal(analysis.explained, 60);
assert.equal(analysis.residual, 0);
assert.equal(analysis.reconciled, true);

/* An incomplete current segment is not attributed as zero. */
const incompleteSegments = segmentWeeks.map((set, index) => index === 4
  ? { channel: { value: 95, complete: false }, other: 65 }
  : set);
const incompleteSeries = seriesWith(values, incompleteSegments);
const incompleteAnalysis = segments.analyze(incompleteSeries,
  incompleteSeries.buckets.slice(0, 4), incompleteSeries.buckets[4]);
const incompleteRow = incompleteAnalysis.rows.find((row) => row.key === "channel");
assert.equal(incompleteRow.expected, 45);
assert.equal(incompleteRow.observed, null);
assert.equal(incompleteRow.contribution, null);
assert.equal(incompleteAnalysis.explained, 10, "only the complete segment is explained");
assert.equal(incompleteAnalysis.residual, 50, "the incomplete segment stays unexplained");
const incompleteHost = document.createElement("div");
segments.render(incompleteHost, incompleteSeries, incompleteAnalysis);
assert.ok(incompleteHost.textContent.includes("channel — incomplete"));

/* A residual is exposed when the medians do not add up to the total median. */
const residualSeries = seriesWith([100, 100, 100, 100, 160], [
  { channel: 40, other: 59 }, { channel: 40, other: 59 },
  { channel: 40, other: 59 }, { channel: 40, other: 59 },
  { channel: 45, other: 55 },
]);
const residual = segments.analyze(residualSeries, residualSeries.buckets.slice(0, 4),
  residualSeries.buckets[4]);
assert.equal(residual.explained, 1);
assert.equal(residual.residual, 59, "the unassigned change is not hidden");
assert.equal(residual.reconciled, false);

/* Rates reconcile numerator and denominator separately, never percentages. */
const rateSeries = {
  metric: "error_rate", unit: "%", aggregate: "rate", interval: "1h",
  start: starts[0], timeZone: "Europe/Berlin", rateScale: 100,
  buckets: starts.slice(0, 4).map((start) => ({
    label: "Mon 09", start, value: 5, numerator: 50, denominator: 1000,
    segments: {
      channel: { numerator: 30, denominator: 400 },
      other: { numerator: 20, denominator: 600 },
    },
  })).concat([{
    label: "Mon 09", start: starts[4], value: 8, numerator: 80, denominator: 1000,
    segments: {
      channel: { numerator: 60, denominator: 600 },
      other: { numerator: 20, denominator: 400 },
    },
  }]),
};
const rateResult = investigation.analyze(rateSeries, { observedIndex: 4 });
assert.equal(rateResult.state, "ok");
assert.equal(rateResult.observedRate, 8);
assert.equal(rateResult.expectedRate, 5);
assert.equal(rateResult.rateDelta, 3);
const rateAnalysis = segments.analyze(rateSeries, rateSeries.buckets.slice(0, 4),
  rateSeries.buckets[4]);
const rateChannel = rateAnalysis.rows.find((row) => row.key === "channel");
const rateOther = rateAnalysis.rows.find((row) => row.key === "other");
assert.equal(rateChannel.numeratorContribution, 30);
assert.equal(rateChannel.denominatorContribution, 200);
assert.equal(rateChannel.rateChange, 2.5);
assert.equal(rateOther.numeratorContribution, 0);
assert.equal(rateOther.denominatorContribution, -200);
assert.equal(rateAnalysis.numeratorExplained, 30);
assert.equal(rateAnalysis.denominatorExplained, 0);
assert.ok(Math.abs(rateAnalysis.residual - (-1.1666666667)) < 0.000001,
  "the non-additive part of a ratio is exposed as a residual");

/* A zero denominator is "no rate": no 0 %, NaN or Infinity. */
const noDenominator = {
  metric: "error_rate", unit: "%", aggregate: "rate", interval: "1h",
  start: starts[0], timeZone: "Europe/Berlin",
  buckets: starts.slice(0, 4).map((start) => ({
    label: "Mon 09", start, value: 0, numerator: 0, denominator: 0,
    segments: { channel: { numerator: 0, denominator: 0 } },
  })).concat([{
    label: "Mon 09", start: starts[4], value: 0, numerator: 10, denominator: 0,
    segments: { channel: { numerator: 10, denominator: 0 } },
  }]),
};
assert.equal(investigation.analyze(noDenominator, { observedIndex: 4 }).state,
  "no-denominator");
const emptyRate = segments.analyze(noDenominator, noDenominator.buckets.slice(0, 4),
  noDenominator.buckets[4]);
assert.equal(emptyRate.rate, true);
assert.equal(emptyRate.observedRate, null);
assert.equal(emptyRate.expectedRate, null);
assert.equal(emptyRate.rows[0].rateChange, null);
assert.equal(emptyRate.delta, null);
[emptyRate.observedRate, emptyRate.expectedRate, emptyRate.rows[0].rateChange].forEach((value) => {
  assert.ok(value === null || Number.isFinite(value), "no NaN or Infinity");
});

/* The rendered contribution table is text-only and names the residual. */
const segmentHost = document.createElement("div");
segments.render(segmentHost, series, analysis);
assert.equal(segmentHost.querySelectorAll("tbody tr").length, 4);
segmentHost.querySelectorAll("tbody tr").forEach((row) => {
  assert.equal(row.cells.length, 4, "every additive row keeps four aligned cells");
});
assert.ok(segmentHost.textContent.includes("Other / unexplained"));
assert.ok(segmentHost.textContent.includes("not a cause"));
const rateHost = document.createElement("div");
segments.render(rateHost, rateSeries, rateAnalysis);
assert.equal(rateHost.querySelectorAll("thead th").length, 4);
rateHost.querySelectorAll("tbody tr").forEach((row) => {
  assert.equal(row.cells.length, 4, "every rate row keeps four aligned cells");
});
assert.ok(rateHost.textContent.includes("Rate change"));
const hostile = segments.analyze({
  metric: "messages", unit: "messages", aggregate: "sum",
}, [{
  value: 0, segments: { "<img src=x onerror=alert(1)>": 0 },
}], { value: 10, segments: { "<img src=x onerror=alert(1)>": 10 } });
const hostileHost = document.createElement("div");
segments.render(hostileHost, { unit: "messages" }, hostile);
assert.equal(hostileHost.querySelector("img"), null, "segment names never become markup");
assert.ok(hostileHost.textContent.includes("<img src=x"));

/* Panel: button → tables → back, with the brush selection untouched. */
const panel = chartPayload;
const selection = { from: 4, to: 4 };
panel.__gbBrush = { selection: selection, series: series };
assert.ok(panel.__gbInvestigation, "the panel auto-mounts on the chart");
const openButton = panel.querySelector("[data-investigation-open]");
assert.equal(openButton.type, "button");
assert.equal(openButton.getAttribute("aria-expanded"), "false");
const section = panel.querySelector("[data-investigation-panel]");
assert.equal(openButton.getAttribute("aria-controls"), section.id);
assert.equal(section.hidden, true);
assert.equal(section.getAttribute("aria-label"), "Comparable periods");
const statusNode = section.querySelector("[role=status]");
assert.equal(statusNode.getAttribute("aria-live"), "polite");

openButton.click();
assert.equal(section.hidden, false);
assert.equal(openButton.getAttribute("aria-expanded"), "true");
assert.ok(statusNode.textContent.includes("Typical 100 messages"));
assert.ok(statusNode.textContent.includes("observed 160 messages"));
assert.ok(statusNode.textContent.includes("difference +60 messages"));
assert.equal(section.querySelectorAll(".ab-investigation-table tbody tr").length, 4);
assert.equal(section.querySelectorAll(".ab-investigation-samples tbody tr").length, 4);
assert.equal(section.querySelectorAll(".ab-segments tbody tr").length, 4);
assert.ok(section.textContent.includes("Minimum history: 3 intervals."));
assert.ok(section.textContent.includes("Alert rule: flagged when the absolute difference exceeds 40 messages."));
assert.ok(section.textContent.includes("Flagged by the configured alert rule."));
assert.ok(section.querySelector("[data-investigation-drill]"), "record drill is on demand");
assert.equal(panel.__gbInvestigation.result.observedIndex, 4);

panel.querySelector("[data-investigation-back]").click();
assert.equal(section.hidden, true);
assert.equal(openButton.getAttribute("aria-expanded"), "false");
assert.deepEqual(panel.__gbBrush.selection, selection,
  "returning to the interval does not reset the dashboard selection");
openButton.remove();
sandbox.GBAnalyticsInvestigationPanel.mount(container);
assert.equal(panel.querySelectorAll("[data-investigation-open]").length, 1,
  "a chart refresh restores exactly one compare button");
assert.equal(panel.querySelectorAll("[data-investigation-panel]").length, 1,
  "a chart refresh never duplicates the investigation section");

/* The page loads the modules in dependency order. */
const page = fs.readFileSync(path.join(__dirname, "../analytics/analytics.html"), "utf8");
const order = ["analytics-brush.js", "analytics-segments.js", "analytics-investigation.js",
  "analytics-investigation-panel.js", "analytics-periods.js"].map((name) => page.indexOf(name));
assert.ok(order.every((position) => position >= 0), "every investigation module is loaded");
for (let index = 1; index < order.length; index += 1) {
  assert.ok(order[index - 1] < order[index], "modules load in dependency order");
}

/* Every new key exists in all ten catalogs, without duplicates or auto-* keys. */
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const keys = [
  "analytics-investigation-open", "analytics-investigation-title",
  "analytics-investigation-status-ok", "analytics-investigation-status-insufficient",
  "analytics-investigation-status-empty", "analytics-investigation-status-incomplete",
  "analytics-investigation-status-missing",
  "analytics-investigation-status-no-denominator", "analytics-investigation-observed",
  "analytics-investigation-expected", "analytics-investigation-delta",
  "analytics-investigation-change", "analytics-investigation-metric-label",
  "analytics-investigation-value-label", "analytics-investigation-table-caption",
  "analytics-investigation-samples", "analytics-investigation-sample-date",
  "analytics-investigation-sample-value", "analytics-investigation-minimum",
  "analytics-investigation-excluded", "analytics-investigation-incomplete",
  "analytics-investigation-threshold",
  "analytics-investigation-flagged", "analytics-investigation-not-flagged",
  "analytics-investigation-not-evaluated", "analytics-investigation-no-rule",
  "analytics-investigation-zero-baseline", "analytics-investigation-drill",
  "analytics-investigation-back", "analytics-investigation-noncausal",
  "analytics-investigation-segments-caption", "analytics-investigation-segment",
  "analytics-investigation-contribution", "analytics-investigation-explained",
  "analytics-investigation-residual", "analytics-investigation-numerator",
  "analytics-investigation-denominator", "analytics-investigation-rate-change",
];
for (const locale of locales) {
  const catalog = fs.readFileSync(
    path.resolve(__dirname, "../../../../botlib/locales", locale, "analytics.ftl"), "utf8");
  for (const key of keys) {
    assert.ok(new RegExp("^" + key + " = .+", "m").test(catalog), locale + " catalogs " + key);
    assert.equal((catalog.match(new RegExp("^" + key + " = ", "gm")) || []).length, 1,
      locale + " defines " + key + " once");
  }
}
const ptBR = fs.readFileSync(
  path.resolve(__dirname, "../../../../botlib/locales/pt-BR/analytics.ftl"), "utf8");
assert.ok(/analytics-investigation-open = Comparar períodos semelhantes/.test(ptBR),
  "pt-BR keeps a long label");
assert.ok(/analytics-investigation-status-ok = Típico \{ \$expected \}/.test(ptBR),
  "pt-BR keeps the placeholders");

console.log("issue 4105 comparable periods: " + result.samples.length +
  " samples, delta " + result.delta + ", all guards passed");
