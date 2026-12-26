#!/usr/bin/env node
"use strict";
// #4746: render synthetic diagnostics metadata only; never Retest or connect.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (p) => fs.readFileSync(path.join(ROOT, p), "utf8");

function renderer(gbT) {
    const namespace = {
        escapeHtml: (value) => String(value ?? "").replace(/&/g, "&amp;")
            .replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;"),
        text: (value, fallback) => value == null ? fallback : String(value),
    };
    const window = { GBIntegrationsCatalog: namespace };
    if (gbT) window.gbT = gbT;
    vm.runInNewContext(read("botui/ui/suite/integrations/modules/02a_render_test_cell.js"), { window });
    const helpers = {
        statusBadge: (status) => "<span>" + namespace.escapeHtml(status) + "</span>",
        relativeDate: () => "synthetic time",
        formatDate: () => "synthetic time",
        expiryState: () => null,
    };
    const row = { id: "fixture-only", provider_slug: "synthetic", last_test_status: "failed",
        last_test_detail: "Synthetic diagnostic", last_tested_at: "2026-01-01" };
    return (metadata) => namespace.buildTestCell({ ...row, ...metadata }, helpers);
}
let passed = 0;
function check(condition, message) { assert.ok(condition, message); passed++; }

const render = renderer();
let html = render({ latency_ms: 37 });
check(html.includes("Latency: 37 ms"), "standalone fallback renders measured latency, not a template");
check(!html.includes("{ $ms }") && !html.includes("{ms}"), "no unresolved latency placeholder");
check(html.includes("Synthetic diagnostic") && html.includes("failed"), "diagnostic status and detail unchanged");
check(html.includes('data-action="test-connection"') && html.includes('data-connection-id="fixture-only"'),
    "existing test control markup unchanged; no action executed");
check(html.includes("Rotate / renew") && html.includes("disabled"), "unavailable renewal control remains disabled");
check(render({ latency_ms: 0 }).includes("Latency: 0 ms"), "zero latency remains an actual measurement");
check(render({ latency_ms: 12.5 }).includes("Latency: 12.5 ms"), "fractional measurement preserved");
for (const latency of [null, undefined]) {
    check(!render({ latency_ms: latency }).includes("Latency:"), "missing latency is not invented");
}
check(render({ latency_ms: "<synthetic>" }).includes("&lt;synthetic&gt;"), "latency fallback remains escaped");

let observedParams;
const localized = renderer((key, fallback, params) => {
    if (key !== "integrations-diagnostics-latency") return fallback;
    observedParams = params;
    return "Latência: " + params.ms + " ms";
});
check(localized({ latency_ms: 19 }).includes("Latência: 19 ms") && observedParams.ms === 19,
    "existing translator receives measurement and renders localized copy");
const fallbackOnly = renderer((_key, fallback) => fallback);
check(fallbackOnly({ latency_ms: 25 }).includes("Latency: 25 ms"), "translator fallback also already contains the measurement");
for (const locale of ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"]) {
    const ftl = read("botlib/locales/" + locale + "/integrations.ftl");
    const line = ftl.split("\n").find((entry) => entry.startsWith("integrations-diagnostics-latency ="));
    check(line && /\{\s*\$ms\s*\}/.test(line), locale + " latency translation key and parameter exist");
}
console.log("issue 4746 passive integration latency: " + passed + " checks PASS; zero API calls");
