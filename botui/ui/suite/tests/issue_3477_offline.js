#!/usr/bin/env node
"use strict";

/*
 * #3477 — Analytics brush drill-down, offline contract.
 *
 * Loads the shipped pure-math module (analytics-brush-chart.js) and checks that
 * the pointer/keyboard selection, the visible totals, the table alternative and
 * the CSV export all derive from the same buckets. Source markers pin the
 * failed-refresh stale state and the reviewed Chat handoff.
 *
 * Run: node botui/ui/suite/tests/issue_3477_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

const sandbox = {
    window: {},
    document: {
        createElement(tag) {
            return {
                tagName: String(tag).toUpperCase(),
                click() { this.clicked = true; },
                setAttribute() {},
            };
        },
        addEventListener() {},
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
vm.runInContext(read("analytics/analytics-brush-chart.js"), context, {
    filename: "analytics-brush-chart.js",
});

const api = sandbox.window.GBBrushChart;
assert(api, "analytics-brush-chart exposes GBBrushChart");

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
assert(/analytics-brush-records\.js/.test(read("analytics/analytics.html")), "records module is loaded");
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

const html = read("analytics/analytics.html");
assert(/analytics-brush-chart\.js/.test(html) && /analytics-brush\.js/.test(html));

console.log("issue_3477_offline: all checks passed (brush math, stale, table, CSV, Chat)");
