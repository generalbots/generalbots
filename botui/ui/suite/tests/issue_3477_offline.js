#!/usr/bin/env node
"use strict";

/*
 * #3477 — Analytics brush drill-down, offline contract.
 *
 * Loads the shipped pure modules (rate, history, chart) and checks that the
 * pointer/keyboard selection, the visible totals, the table alternative and the
 * CSV export all derive from the same buckets. Also pins the two gaps fixed
 * here:
 *   - Back/popstate restores the active time-range filter and brush selection
 *     from history state (merged with htmx's own entry).
 *   - A rate/percentage whose denominator is zero renders an explicit
 *     “No denominator” state, never 0%/NaN.
 *
 * Run: node botui/ui/suite/tests/issue_3477_offline.js
 */
const nodeAssert = require("assert");
let checks = 0;
function assert(value, message) {
    checks += 1;
    return nodeAssert(value, message);
}
assert.strictEqual = (actual, expected, message) => {
    checks += 1;
    return nodeAssert.strictEqual(actual, expected, message);
};
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

/* Tiny DOM node good enough for the table renderer and CSV export. */
function makeNode(tag) {
    const node = {
        tagName: String(tag).toUpperCase(),
        children: [],
        className: "",
        attributes: {},
        _text: "",
        setAttribute(name, value) { this.attributes[name] = value; },
        appendChild(child) { this.children.push(child); return child; },
        removeChild(child) {
            const index = this.children.indexOf(child);
            if (index >= 0) this.children.splice(index, 1);
            return child;
        },
        click() { this.clicked = true; },
    };
    Object.defineProperty(node, "textContent", {
        get() {
            return this.children.length
                ? this.children.map((child) => child.textContent).join("")
                : this._text;
        },
        set(value) {
            this.children = [];
            this._text = String(value);
        },
    });
    return node;
}

const sandbox = {
    window: {},
    document: {
        createElement(tag) { return makeNode(tag); },
        createElementNS(_ns, tag) { return makeNode(tag); },
        addEventListener() {},
        getElementById() { return null; },
        querySelectorAll() { return []; },
        readyState: "complete",
    },
    Intl,
    Date,
    JSON,
    Math,
    String,
    Number,
    Array,
    Object,
    console,
    setTimeout,
    clearTimeout,
};
sandbox.window.document = sandbox.document;
sandbox.Blob = class Blob {
    constructor(parts) { this.parts = parts; this.type = "text/csv"; }
};
sandbox.URL = { createObjectURL: () => "blob:test", revokeObjectURL() {} };
const context = vm.createContext(sandbox);

["analytics-brush-rate.js", "analytics-brush-history.js", "analytics-brush-chart.js"].forEach((name) => {
    vm.runInContext(read("analytics/" + name), context, { filename: name });
});

const api = sandbox.window.GBBrushChart;
const historyApi = sandbox.window.GBBrushHistory;
assert(api, "analytics-brush-chart exposes GBBrushChart");
assert(historyApi, "analytics-brush-history exposes GBBrushHistory");

/* VM-realm objects have their own prototypes; compare their JSON shape. */
const same = (actual, expected, message) =>
    assert.strictEqual(JSON.stringify(actual), JSON.stringify(expected), message);

const series = {
    metric: "messages_sent",
    unit: "messages",
    aggregate: "sum",
    interval: "hour",
    start: "2026-12-14T00:00:00Z",
    buckets: [
        { label: "00:00", value: 10 },
        { label: "01:00", value: 20 },
        { label: "02:00", value: 30 },
        { label: "03:00", value: 40 },
        { label: "04:00", value: 50 },
    ],
    filters: ["workspace:test"],
};

/* 1. Selection is bucket math, not pixels: pointer range 1..3 totals 90. */
assert.strictEqual(api.aggregate(series, api.slice(series, 1, 3)), 90);
assert.strictEqual(api.aggregate(series, api.slice(series, 3, 1)), 90,
    "reverse direction (drag right-to-left) yields the same buckets");
assert.strictEqual(api.aggregate(series, api.slice(series, 0, 4)), 150);

/* 2. Visible units, baseline, timezone and refresh stay in the summary. */
const full = api.describe(series, { lastRefresh: new Date("2026-12-14T05:00:00Z") });
assert.strictEqual(full.crumbs, "All 5 intervals", "full range breadcrumb");
assert(full.meta.some((line) => /Unit: messages/.test(line)), "unit visible");
assert(full.meta.some((line) => /Timezone: /.test(line)), "timezone visible");
assert(full.meta.some((line) => /Refreshed /.test(line)), "last refresh visible");
assert(/Total/.test(api.describe(series, {}).meta.join(" ")) === false, "no fabricated total line");

const partial = api.describe(series, { from: 1, to: 3 });
assert.strictEqual(partial.crumbs, "01:00 – 03:00");
assert(/90 messages/.test(partial.status), "totals line matches the filtered buckets");
assert(/Baseline: not enough earlier data/.test(partial.meta.join(" ")),
    "an incomplete previous window is reported, never invented");
const withBaseline = api.describe(series, { from: 3, to: 4 });
assert(/Baseline: 50 messages over the previous 2 intervals/.test(withBaseline.meta.join(" ")),
    "baseline is the equally sized previous window");

/* 3. A failed refresh keeps the last valid series and marks it stale. */
const stale = api.describe(series, { from: 1, to: 3, stale: true, lastRefresh: new Date("2026-12-14T05:00:00Z") });
assert(stale.meta.some((line) => /Stale — last valid refresh at/.test(line)),
    "stale marker replaces the healthy refreshed label");
assert(/90 messages/.test(stale.status), "values survive a stale refresh");

/* 4. CSV export carries exactly the selected rows and the same total. */
let csv = null;
sandbox.Blob = class Blob { constructor(parts) { csv = parts.join(""); } };
api.exportCsv({ series, selection: { from: 1, to: 3 } });
assert(csv, "export produced a blob");
const lines = csv.split("\n");
assert.strictEqual(lines.length, 5, "header + 3 selected rows + total");
assert(/"02:00","30","messages","sum"/.test(csv));
assert(/"total","90","messages","sum"/.test(csv), "export total equals the table total");

/* 5. The drill-down window is half-open and UTC, derived from the same range. */
const url = api.recordsUrl(series, 1, 3);
assert(/metric=messages_sent/.test(url));
assert(/from=2026-12-14T01%3A00%3A00.000Z/.test(url));
assert(/to=2026-12-14T04%3A00%3A00.000Z/.test(url), "to is exclusive (bucket 3 + 1)");

/* 6. Source contract: keyboard and pointer share the same selection model. */
const brush = read("analytics/analytics-brush.js");
assert(/plot\.addEventListener\("pointerdown"/.test(brush));
assert(/plot\.addEventListener\("pointermove"/.test(brush));
assert(/event\.key === "ArrowRight" \|\| event\.key === "ArrowLeft"/.test(brush));
assert(/event\.shiftKey && model\.selection/.test(brush), "Shift extends the range from the keyboard");
assert(/event\.key === "Enter"/.test(brush));
assert(/event\.key === "Home" \|\| event\.key === "Escape"/.test(brush), "reset via Home/Escape");
assert(/datetime-local/.test(brush), "exact dates can be typed");
assert(/ui\.__tableBtn\.setAttribute\("aria-pressed"/.test(brush));
assert(/api\.renderTable\(ui\.__table, series, selected\)/.test(brush), "table alternative renders the same buckets");
assert(/markStale/.test(brush) && /htmx:responseError/.test(brush), "failed refresh marks the panel stale");
const html = read("analytics/analytics.html");
assert(/analytics-brush-records\.js/.test(html), "records module is loaded");
assert(/analytics-brush-rate\.js/.test(html) && /analytics-brush-history\.js/.test(html),
    "rate and history modules are loaded");
assert(html.indexOf("analytics-brush-rate.js") < html.indexOf("analytics-brush-chart.js") &&
    html.indexOf("analytics-brush-history.js") < html.indexOf("analytics-brush-chart.js"),
    "helpers load before the chart module");
assert(!/\.innerHTML\s*=/.test(brush) && !/\.innerHTML\s*=/.test(read("analytics/analytics-brush-records.js")),
    "records render through textContent, never innerHTML");

/* 7. Chat context carries the metric, interval and aggregate only (no raw rows),
 *    and access is rechecked before the reference resolves. */
assert(/Metric: \{metric\}/.test(brush) && /Interval: \{interval\}/.test(brush));
assert(/Permitted filters: \{filters\}/.test(brush));
assert(!/buckets\.map\(function \(b\) \{ return b\.label \+ "=" \+ b\.value/.test(brush.slice(brush.indexOf("function askInChat"), brush.indexOf("function enhanceAll"))),
    "no raw rows in the Chat context");
assert(/fetch\(url\.replace/.test(brush), "permission is rechecked before mounting Chat");
assert(/window\.GBEntityChat\.mount/.test(brush), "uses the shared entity-chat handoff");
assert(/analytics-brush-chart\.js/.test(html) && /analytics-brush\.js/.test(html));

/* 8. Zero denominator: explicit state, never 0% or NaN. */
const zeroRate = {
    metric: "error_rate",
    unit: "%",
    aggregate: "rate",
    denominator: 0,
    interval: "hour",
    start: "2026-12-14T00:00:00Z",
    buckets: [
        { label: "00:00", value: NaN },
        { label: "01:00", value: 0 },
        { label: "02:00", value: 100 },
    ],
};
assert.strictEqual(api.aggregate(zeroRate, api.slice(zeroRate, 0, 2)), null,
    "a rate with a zero denominator has no aggregate");
assert.strictEqual(api.fmt(zeroRate, api.aggregate(zeroRate, zeroRate.buckets)), "No denominator");
assert.strictEqual(api.fmt(zeroRate, null), "No denominator");
assert.strictEqual(api.fmt(zeroRate, api.bucketValue(zeroRate, zeroRate.buckets[2])), "No denominator",
    "a per-series zero denominator also hides otherwise plausible bucket values");
const rateStatus = api.describe(zeroRate, { from: 0, to: 2 });
assert(/no denominator/i.test(rateStatus.status), "status names the missing denominator");
assert(!/NaN/.test(rateStatus.status) && !/0\s*%/.test(rateStatus.status), "never 0% or NaN");
assert.strictEqual(api.fmt(series, NaN), "—", "non-rate invalid values never print NaN");

const mixedRate = {
    metric: "conversion_rate",
    unit: "%",
    aggregate: "rate",
    buckets: [
        { label: "00:00", value: 50, numerator: 5, denominator: 10 },
        { label: "01:00", value: 0, numerator: 0, denominator: 0 },
    ],
};
assert.strictEqual(api.aggregate(mixedRate, mixedRate.buckets), 50,
    "weighted rate = sum(numerator) / sum(denominator)");
assert.strictEqual(api.bucketValue(mixedRate, mixedRate.buckets[1]), null,
    "a zero-denominator bucket has no value");
assert.strictEqual(api.fmt(mixedRate, api.bucketValue(mixedRate, mixedRate.buckets[1])), "No denominator");

const tableHost = makeNode("div");
api.renderTable(tableHost, zeroRate, zeroRate.buckets);
assert(/No denominator/.test(tableHost.textContent), "table renders the explicit state");
assert(!/NaN/.test(tableHost.textContent), "table never renders NaN");
let rateCsv = null;
sandbox.Blob = class Blob { constructor(parts) { rateCsv = parts.join(""); } };
api.exportCsv({ series: zeroRate, selection: { from: 0, to: 2 } });
assert(/"no_denominator"/.test(rateCsv), "CSV exports an explicit no_denominator marker");
assert(!/NaN/.test(rateCsv), "CSV never exports NaN");

const parsed = api.parseSeries({
    querySelector: () => ({
        textContent: JSON.stringify({
            metric: "error_rate", unit: "%", aggregate: "rate",
            buckets: [{ label: "00:00", value: 25, numerator: 1, denominator: 0 }],
        }),
    }),
});
assert.strictEqual(parsed.buckets[0].denominator, 0, "parseSeries keeps the denominator");
assert.strictEqual(api.aggregate(parsed, parsed.buckets), null, "parsed zero denominators stay explicit");

/* 9. Back/popstate: filter + brush round-trip, other history keys preserved. */
same(api.clampSelection(series, { from: -5, to: 99 }), { from: 0, to: 4 });
const brushed = api.mergeHistoryState({ htmx: true }, { range: "7d" }, [
    api.selectionState(series, { from: 3, to: 1 }),
    api.selectionState(zeroRate, { from: 0, to: 1 }),
]);
assert.strictEqual(brushed.htmx, true, "unrelated history keys survive");
same(api.readHistoryState(brushed, "messages_sent"), { from: 1, to: 3 },
    "reverse drag normalizes into history");
same(api.readHistoryState(brushed, "error_rate"), { from: 0, to: 1 });
assert.strictEqual(api.readHistoryFilter(brushed), "7d");
same(api.readHistoryMetrics(brushed).sort(), ["error_rate", "messages_sent"]);
assert.strictEqual(api.readHistoryState({}, "messages_sent"), null);
assert.strictEqual(api.readHistoryState(brushed, "missing"), null);
const nextEntry = api.mergeHistoryState(brushed, { range: "24h" }, [
    api.selectionState(series, { from: 0, to: 2 }),
]);
same(api.readHistoryState(nextEntry, "messages_sent"), { from: 0, to: 2 });
same(api.readHistoryState(nextEntry, "error_rate"), { from: 0, to: 1 },
    "brushes for other metrics are kept");
assert.strictEqual(api.readHistoryFilter(nextEntry), "24h");
const malformed = api.mergeHistoryState({}, { range: "1h" }, [{ metric: "x", from: "no", to: 2 }]);
assert.strictEqual(api.readHistoryState(malformed, "x"), null);

/* 10. Exercised history wiring: capture pushes, popstate restores the brush and
 *     the active filter — the real Back path, not only source markers. */
const select = {
    value: "7d",
    addEventListener(type, handler) { this.handlers = this.handlers || {}; this.handlers[type] = handler; },
};
const fakeHistory = {
    state: { htmx: true },
    entries: [],
    pushState(state) { this.state = state; this.entries.push(state); },
    replaceState(state) {
        this.state = state;
        if (this.entries.length) this.entries[this.entries.length - 1] = state;
        else this.entries.push(state);
    },
};
let restoredRange = null;
let rendered = null;
const panel = {
    __gbBrushUI: {},
    __gbBrush: { series, selection: { from: 0, to: 4 }, cursor: 0 },
};
sandbox.window.history = fakeHistory;
sandbox.window.location = { href: "http://localhost:3000/analytics" };
sandbox.window.updateTimeRange = (range) => { restoredRange = range; };
sandbox.window.listeners = {};
sandbox.window.addEventListener = function (type, handler) {
    this.listeners[type] = this.listeners[type] || [];
    this.listeners[type].push(handler);
};
sandbox.document.getElementById = (id) => (id === "timeRange" ? select : null);
sandbox.document.querySelectorAll = (selector) => (selector === ".chart-panel" ? [panel] : []);
sandbox.document.listeners = {};
sandbox.document.addEventListener = function (type, handler) {
    this.listeners[type] = this.listeners[type] || [];
    this.listeners[type].push(handler);
};

historyApi.capture(true);
assert.strictEqual(fakeHistory.entries.length, 1, "committed brush pushes one entry");
assert.strictEqual(api.readHistoryFilter(fakeHistory.state), "7d");
same(api.readHistoryState(fakeHistory.state, "messages_sent"), { from: 0, to: 4 });

panel.__gbBrush.selection = { from: 2, to: 4 };
select.value = "24h";
historyApi.capture(true);
assert.strictEqual(fakeHistory.entries.length, 2, "second commit pushes a second entry");
assert.strictEqual(api.readHistoryFilter(fakeHistory.state), "24h");

const firstEntry = fakeHistory.entries[0];
historyApi.wire((_panel, model) => { rendered = model.selection; });
assert(Array.isArray(sandbox.window.listeners.popstate) && sandbox.window.listeners.popstate.length,
    "popstate listener is wired");
sandbox.window.listeners.popstate[0]({ state: firstEntry });
same(rendered, { from: 0, to: 4 }, "Back restores the earlier brush selection");
assert.strictEqual(select.value, "7d", "Back restores the active time-range filter");
assert.strictEqual(restoredRange, "7d", "restored filter refreshes the dashboard");

rendered = null;
historyApi.restore({ htmx: true }, true, (_panel, model) => { rendered = model.selection; });
same(rendered, { from: 0, to: 4 },
    "Back before the first brush entry returns to the full range");

/* 11. Source contract for the history wiring and the explicit rate state. */
const historySource = read("analytics/analytics-brush-history.js");
const chartSource = read("analytics/analytics-brush-chart.js");
assert(/pushState/.test(historySource) && /replaceState/.test(historySource));
assert(/addEventListener\("popstate"/.test(historySource), "popstate is handled");
assert(/htmx:historyRestore/.test(historySource), "htmx history restore is handled");
assert(/mergeHistoryState\(/.test(historySource) &&
    /Object\.assign\(\{\}, history\.state/.test(historySource),
    "history state is merged, not replaced");
assert(/GBBrushHistory\.capture\(push/.test(brush) &&
    /captureHistory\(true, model\)/.test(brush) && /captureHistory\(false, model\)/.test(brush),
    "committed gestures push, live drags replace");
assert(/history\.wire/.test(brush) && /history\.restore/.test(brush));
assert(/analytics-brush-no-denominator/.test(chartSource), "explicit no-denominator label exists");
assert(!/NaN\s*%/.test(chartSource) && !/NaN\s*%/.test(historySource));

console.log(`issue_3477_offline: ${checks} passed, 0 failed (brush math, stale, table, CSV, Chat, Back, zero denominator)`);
