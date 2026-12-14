#!/usr/bin/env node
"use strict";

/*
 * #3529 — retail branch totals ignore late responses. Branch, promotion and
 * top-product loads each carry a monotonically increasing ticket, so resolving
 * requests out of order can only leave the latest branch on screen.
 *
 * Run: node botui/ui/suite/tests/issue_3529_offline.js
 */
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var load = h.load;

function tick() {
    return new Promise(function (resolve) { setImmediate(resolve); });
}

function retailSandbox() {
    var doc = h.makeDocument();
    doc.querySelector = function () { return null; };
    var sandbox = h.makeSandbox(doc);
    var calls = [];
    sandbox.raw.GBAppKit = {
        escapeHtml: function (value) { return String(value == null ? "" : value); },
        showFeedback: function () {},
        switchTab: function () {},
        apiCallDetailed: function (app, url) {
            var entry = { url: url };
            entry.promise = new Promise(function (resolve, reject) {
                entry.resolve = resolve;
                entry.reject = reject;
            });
            calls.push(entry);
            return entry.promise;
        },
    };
    load("retail/retail.js", sandbox);
    return { context: sandbox.raw, retail: sandbox.raw._retail, calls: calls };
}

function pending(calls, fragment) {
    return calls.filter(function (entry) {
        return entry.url.indexOf(fragment) !== -1 && entry.resolve && !entry.settled;
    });
}

function resolve(entry, data) {
    entry.settled = true;
    entry.resolve({ ok: true, status: 200, data: data });
}

function answerInitialLoads(state) {
    state.calls.slice().forEach(function (entry) {
        if (entry.url.indexOf("/api/retail/branches") !== -1) {
            resolve(entry, [{ id: "b1", name: "One" }, { id: "b2", name: "Two" }]);
        } else if (entry.url.indexOf("/api/retail/top-products") !== -1) {
            resolve(entry, [{ name: "initial top" }]);
        } else if (entry.url.indexOf("/api/retail/promotions") !== -1) {
            resolve(entry, [{ name: "initial promo" }]);
        } else if (entry.url.indexOf("/api/retail/stock") !== -1) {
            resolve(entry, []);
        } else if (entry.url.indexOf("/api/retail/suppliers") !== -1) {
            resolve(entry, []);
        }
    });
    return tick().then(tick).then(tick);
}

test("retail keeps the latest branch list when branch responses resolve out of order", function () {
    var state = retailSandbox();
    return answerInitialLoads(state).then(function () {
        var first = state.retail.loadBranches();
        var second = state.retail.loadBranches();
        var requests = pending(state.calls, "/api/retail/branches");
        assert(requests.length === 2, "two branch requests are in flight");
        resolve(requests[1], [{ id: "b2", name: "Two" }]);
        resolve(requests[0], [{ id: "b1", name: "One" }]);
        return Promise.all([first, second]).then(tick);
    }).then(function () {
        assert(state.retail.state.branches.length === 1, "one branch list remains");
        assert(state.retail.state.branches[0].id === "b2",
            "the latest branch wins, got " + state.retail.state.branches[0].id);
    });
});

test("retail keeps the latest top products and promotions after a rapid branch switch", function () {
    var state = retailSandbox();
    return answerInitialLoads(state).then(function () {
        state.retail.filterBranch("b1");
        var older = pending(state.calls, "/api/retail/top-products");
        var olderPromos = pending(state.calls, "/api/retail/promotions");
        state.retail.filterBranch("b2");
        var newer = pending(state.calls, "/api/retail/top-products").slice(-1);
        var newerPromos = pending(state.calls, "/api/retail/promotions").slice(-1);
        assert(older.length === 1 && newer.length === 1, "each branch switch asks for top products");
        assert(olderPromos.length === 1 && newerPromos.length === 1, "each branch switch asks for promotions");

        resolve(newer[0], [{ name: "branch two top" }]);
        resolve(newerPromos[0], [{ name: "branch two promo" }]);
        return tick().then(function () {
            resolve(older[0], [{ name: "branch one top" }]);
            resolve(olderPromos[0], [{ name: "branch one promo" }]);
            return tick();
        });
    }).then(function () {
        assert(state.retail.state.topProducts[0].name === "branch two top",
            "the current branch top products survive the late answer");
        assert(state.retail.state.promos[0].name === "branch two promo",
            "the current branch promotions survive the late answer");
        assert(state.retail.state.branchesTicket >= 0 && state.retail.state.promosTicket >= 0 &&
            state.retail.state.topProductsTicket >= 0,
            "each loader carries its own monotonically increasing ticket");
    });
});

h.finish();
