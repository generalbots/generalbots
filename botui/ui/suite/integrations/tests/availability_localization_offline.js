#!/usr/bin/env node
"use strict";
// Offline regression checks for integration availability labels when action
// details are partial and localization is absent or returns raw Fluent tokens.

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var sourcePath = path.resolve(__dirname, "../modules/02_source_kind.js");
var source = fs.readFileSync(sourcePath, "utf8");

function load(gbT) {
    var sandbox = { window: {} };
    if (gbT) sandbox.window.gbT = gbT;
    sandbox.window.GBIntegrationsCatalog = {};
    vm.createContext(sandbox);
    vm.runInContext(source, sandbox, { filename: "02_source_kind.js" });
    return sandbox.window.GBIntegrationsCatalog;
}

(function testPartialAvailabilityUsesActionCountFallback() {
    var ns = load();
    var result = ns.availability({
        status: "ready",
        action_count: 4,
        actions: [{ implemented: true }, { implemented: true }]
    });
    assert.strictEqual(result.className, "is-partial");
    assert.strictEqual(result.label, "Partial: 2 of 4 actions implemented");
})();

(function testMissingGbTUsesInterpolatedFallback() {
    var result = load().availability({
        status: "ready",
        actions: [{ implemented: true }, { implemented: false }]
    });
    assert.strictEqual(result.label, "Partial: 1 of 2 actions implemented");
})();

(function testRawFluentTokensAreInterpolated() {
    var ns = load(function (key, fallback) {
        return key === "integrations-availability-partial"
            ? "Partial: { $implemented } of { $total } actions implemented"
            : fallback;
    });
    var result = ns.availability({
        status: "ready",
        action_count: 5,
        actions: [{ implemented: true }, { implemented: true }, { implemented: false }]
    });
    assert.strictEqual(result.className, "is-partial");
    assert.strictEqual(result.label, "Partial: 2 of 5 actions implemented");
    assert.ok(!/[{}]/.test(result.label), "raw Fluent variables are not exposed");
})();
