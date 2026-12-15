"use strict";
/*
 * #3554 — offline content checks for normal sessions.
 * Run: node botui/ui/suite/tests/issue_3554_offline.js
 *
 * No server, browser, network or cargo. The lists preview runs with controlled
 * responses, the retail/banking formatters are driven directly, and source
 * guards cover the explicitly-simulated presentation activity.
 */
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function listsSandbox(response, demo) {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    sandbox.context.GB_DEMO_MODE = demo === true;
    sandbox.context.fetch = function () {
        return Promise.resolve({
            ok: !!response.ok,
            status: response.status,
            json: function () { return Promise.resolve(response.body || {}); }
        });
    };
    load("lists/modules/00_namespace.js", sandbox);
    load("lists/modules/01_field_catalog.js", sandbox);
    load("lists/modules/02_model.js", sandbox);
    load("lists/modules/03_sample_data.js", sandbox);
    load("lists/modules/04_preview.js", sandbox);
    load("lists/modules/05_render.js", sandbox);
    return { ns: sandbox.context.GBSegments, doc: doc };
}

function preview(ns, response, demo) {
    return new Promise(function (resolve) {
        ns.previewState.serverAvailable = null;
        ns.requestPreview(ns.emptyModel(), resolve);
    });
}

test("lists never substitute sample contacts when the server is unavailable", function () {
    var ns = listsSandbox({ ok: false, status: 503 }, false).ns;
    return preview(ns, { ok: false, status: 503 }, false).then(function (result) {
        assert(result.source === "unavailable", "source is " + result.source);
        assert(result.items.length === 0, "no sample rows may be shown");
        assert(result.matched === null && result.suppressed === null, "no invented totals");
        assert(ns.previewSourceLabel(result).toLowerCase().indexOf("sample") < 0,
            "unavailable label must not claim sample data");
    });
});

test("lists only shows the labelled sample preview in explicit demo mode", function () {
    var ns = listsSandbox({ ok: false, status: 404 }, true).ns;
    return preview(ns, { ok: false, status: 404 }, true).then(function (result) {
        assert(result.source === "sample", "source is " + result.source);
        assert(result.items.length > 0, "demo preview keeps its fixture rows");
        assert(ns.previewSourceLabel(result).indexOf("SAMPLE DATA") === 0,
            "sample preview is explicitly labelled");
    });
});

test("lists keeps a successful zero and a nonzero server answer distinct", function () {
    var ns = listsSandbox({ ok: true, status: 200, body: { matched: 0, suppressed: 0, matches: [] } }, false).ns;
    return preview(ns, { ok: true, status: 200, body: { matched: 0, suppressed: 0, matches: [] } }, false).then(function (zero) {
        assert(zero.source === "server", "server source survives");
        assert(zero.matched === 0 && zero.suppressed === 0, "zero is a real reading");
        assert(zero.items.length === 0, "a successful empty answer adds no rows");
        assert(ns.previewSourceLabel(zero).toLowerCase().indexOf("sample") < 0,
            "a successful empty answer is not sample data");
        var ns2 = listsSandbox({ ok: true, status: 200, body: { matched: 7, suppressed: 2, matches: [] } }, false).ns;
        return preview(ns2, { ok: true, status: 200, body: { matched: 7, suppressed: 2, matches: [] } }, false);
    }).then(function (nonzero) {
        assert(nonzero.matched === 7 && nonzero.suppressed === 2, "nonzero totals match the response");
    });
});

test("lists separates permission denial from an unavailable server", function () {
    var forbidden = listsSandbox({ ok: false, status: 403 }, false).ns;
    return preview(forbidden, { ok: false, status: 403 }, false).then(function (denied) {
        assert(denied.source === "denied", "a 403 is a denial, not an outage: " + denied.source);
        assert(denied.items.length === 0, "a denied preview shows no sample rows");
        assert(denied.matched === null && denied.suppressed === null, "a denial invents no totals");
        assert(forbidden.previewSourceLabel(denied).toLowerCase().indexOf("access denied") >= 0,
            "the denial label names access, not just a missing server");
        assert(forbidden.previewSourceLabel(denied).toLowerCase().indexOf("sample") < 0,
            "a denial never falls back to the sample preview");
        var unauthorized = listsSandbox({ ok: false, status: 401 }, false).ns;
        return preview(unauthorized, { ok: false, status: 401 }, false);
    }).then(function (unauthenticated) {
        assert(unauthenticated.source === "denied", "a 401 is a denial too");
        assert(unauthenticated.matched === null, "a 401 invents no totals");
    });
});

test("lists renders an unavailable preview without the sample label", function () {
    var pair = listsSandbox({ ok: false, status: 503 }, false);
    var ns = pair.ns;
    ["gb-segment-source", "gb-segment-count-value", "gb-segment-suppressed",
        "gb-segment-preview-rows", "gb-segment-preview-empty", "gb-segment-sample-note"].forEach(function (id) {
        var node = pair.doc.createElement("div");
        node.id = id;
        pair.doc._ids[id] = node;
    });
    ns.renderPreview({ source: "unavailable", matched: null, suppressed: null, items: [] });
    assert(ns.byId("gb-segment-source").textContent.indexOf("SAMPLE") < 0, "no sample label on unavailable");
    assert(ns.byId("gb-segment-count-value").textContent === "—", "no invented total");
    assert(ns.byId("gb-segment-sample-note").hidden === true, "sample note stays hidden");
    assert(ns.byId("gb-segment-preview-empty").hidden === false, "the unavailable state explains itself");
});

function metrics() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    load("retail/retail-metrics.js", sandbox);
    return sandbox.context.GBRetailMetrics;
}

test("retail shows no metric until a load succeeded, then preserves real zero", function () {
    var M = metrics();
    var unloaded = M.statValues({ topProducts: [], stock: [], promos: [] });
    ["stat-revenue", "stat-orders", "stat-low-stock", "stat-promos"].forEach(function (id) {
        assert(unloaded[id] === "—", id + " must not be invented: " + unloaded[id]);
    });
    var empty = M.statValues({ topProductsLoaded: true, topProducts: [], stockLoaded: true, stock: [], promosLoaded: true, promos: [] });
    assert(empty["stat-revenue"] === "$0.00", "empty successful response is a real zero");
    assert(empty["stat-orders"] === "0" && empty["stat-low-stock"] === "0" && empty["stat-promos"] === "0",
        "empty counts are real zeros");
    var known = M.statValues({
        topProductsLoaded: true,
        topProducts: [{ revenue: 12.5, orders: 3 }, { revenue: 2, units_sold: 1 }],
        stockLoaded: true,
        stock: [{ available: 2, min: 3 }, { available: 9, min: 1 }],
        promosLoaded: true,
        promos: [{ status: "active" }, { status: "inactive" }]
    });
    assert(known["stat-revenue"] === "$14.50", "revenue adds the returned rows");
    assert(known["stat-orders"] === "4", "orders add the returned rows");
    assert(known["stat-low-stock"] === "1", "only finite stock rows are compared");
    assert(known["stat-promos"] === "1", "only active promotions count");
});

test("retail does not turn a missing row value into zero", function () {
    var M = metrics();
    var values = M.statValues({
        topProductsLoaded: true, topProducts: [{ name: "no revenue" }],
        stockLoaded: true, stock: [{ available: 4 }],
        promosLoaded: true, promos: []
    });
    assert(values["stat-revenue"] === "—", "missing revenue is unavailable");
    assert(values["stat-orders"] === "—", "missing orders is unavailable");
    assert(values["stat-low-stock"] === "—", "missing thresholds cannot produce a low-stock count");
});

test("#4091 ignores blank and invalid numbers while preserving zero and threshold equality", function () {
    const stockMetrics = metrics();
    const rows = [
        { available: null, min: 5 }, { min: 5 }, { available: " ", min: 5 },
        { available: "n/a", min: 5 }, { available: false, min: 5 },
        { available: 0, min: 5 }, { available: "5", min: 5 }, { available: 8, min: "" },
    ];
    const results = stockMetrics.stockSummary(rows, true);
    assert(results.low === 2 && results.unverified === 6, "zero and equality are low, incomplete rows unverified");
    assert(results.readings[5].available === 0, "valid zero is preserved");
    assert(stockMetrics.stockSummary(rows, false).low === null, "unloaded readings never contribute a count");
});

function banking() {
    var doc = makeDocument();
    doc.readyState = "loading";
    var sandbox = makeSandbox(doc);
    sandbox.context.BankingApp = sandbox.context.BankingApp || { state: { transactions: [] } };
    sandbox.context.gbT = function (key, fallback) { return fallback == null ? key : String(fallback); };
    load("banking/modules/05_reports_settings_boot.js", sandbox);
    load("banking/modules/02_transactions_accounts.js", sandbox);
    return { app: sandbox.context.BankingApp, doc: doc };
}

test("banking formats missing money as unavailable and zero as zero", function () {
    var B = banking().app;
    assert(B.fmtBRL(undefined) === "—", "missing amount is a dash");
    assert(B.fmtBRL(null) === "—", "null amount is a dash");
    assert(B.fmtBRL("not a number") === "—", "invalid amount is a dash");
    assert(B.fmtBRL(0).indexOf("0,00") >= 0, "zero is formatted as a real zero");
});

test("banking summary separates an empty success from missing amounts", function () {
    var pair = banking();
    var B = pair.app;
    var summary = pair.doc.createElement("div");
    pair.doc._ids["tx-summary"] = summary;
    B.state.transactions = [];
    B.renderSummary();
    assert(summary.innerHTML.indexOf("0,00") >= 0, "empty successful list is a real zero");
    B.state.transactions = [{ id: "t1", amount: "10.00" }, { id: "t2", amount: "" }];
    B.renderSummary();
    assert(summary.innerHTML.indexOf("—") >= 0, "a missing amount cannot be summed as zero");
});

test("banking transaction view is a scoped detail, not a placeholder toast", function () {
    var pair = banking();
    var B = pair.app;
    var detail = pair.doc.createElement("div");
    pair.doc._ids["tx-detail"] = detail;
    B.state.transactions = [{ id: "t1", date: "2026-01-02", description: "Card sale", amount: "12.50", platform: "shop", status: "reconciled" }];
    var toast = null;
    B.toast = function (message) { toast = message; };
    B.esc = function (value) { return String(value == null ? "" : value); };
    B.viewTransaction("t1");
    assert(toast === null, "the View action must not be a placeholder toast");
    assert(detail.hidden === false && detail.innerHTML.indexOf("Card sale") >= 0, "the selected record is shown");
    assert(detail.innerHTML.indexOf("12,50") >= 0, "the amount comes from the record");
    var source = src("banking/modules/05_reports_settings_boot.js");
    assert(source.indexOf("this.toast('Transaction ") < 0, "old placeholder toast stays removed");
});

test("an error never reports the success toast", function () {
    var pair = banking();
    var B = pair.app;
    var messages = [];
    B.toast = function (message) { messages.push(String(message)); };
    B.loadAccounts = function () {};
    B.api = function () { return Promise.reject(new Error("503")); };
    return B.syncAllAccounts().then(function () {
        assert(messages.length === 1, "the failure reports once: " + messages.join(" | "));
        assert(messages[0].indexOf("Sync failed") === 0, "the toast names the failure: " + messages[0]);
        assert(messages[0].indexOf("All accounts synced") < 0, "the success toast is not shown on error");
    });
});

test("slides exposes simulation as local and never seeds a live audience", function () {
    var init = src("slides/modules/74_analytics_init.js");
    assert(init.indexOf("liveFeed = false") >= 0, "follow-along is marked disconnected");
    assert(init.indexOf("markSimulated") >= 0, "simulation is explicit");
    var state = src("slides/modules/66_analytics_state.js");
    assert(state.indexOf("follow: { presenterSlide: 0, devices: [] }") >= 0,
        "boot state seeds no audience devices");
});

test("vision records empty labels and zero confidence, never a constant finding", function () {
    var rust = require("fs").readFileSync(
        require("path").resolve(__dirname, "..", "..", "..", "..",
            "botserver/crates/botvision/src/handlers.rs"), "utf8");
    assert(rust.indexOf("serde_json::json!([])") >= 0, "labels remain empty without an engine");
    assert(rust.indexOf("Decimal::new(0, 2)") >= 0, "confidence is the honest zero");
    assert(rust.indexOf("\"engine\": \"none\"") >= 0 || rust.indexOf("engine: \"none\"") >= 0,
        "no engine is reported as none");
});

h.finish();
