"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const moduleDir = path.join(__dirname, "../retail");

function fixture(shared = true) {
    const host = { innerHTML: "" };
    const calls = [];
    const window = {};
    if (shared) window.gbStates = {
        error: (target, options) => calls.push([target, "error", options]),
        skeleton: (target, shape) => calls.push([target, "loading", shape]),
        empty: (target, options) => calls.push([target, "empty", options]),
    };
    const ctx = vm.createContext({ window, document: { getElementById: id => id === "stock-alerts" ? host : null } });
    for (const file of ["retail-states.js", "retail-dashboard.js"]) {
        vm.runInContext(fs.readFileSync(path.join(moduleDir, file), "utf8"), ctx);
    }
    const retry = () => { throw new Error("no request permitted"); };
    return {
        host, retry,
        render(state, assessmentState = "unloaded") {
            calls.length = 0;
            window.GBRetailDashboard.render({
                state: { stockLoaded: false, ...state },
                assessment: { state: assessmentState },
                states: window.GBRetailStates,
                reload: { stock: retry },
                stock: [], branches: [],
            });
            return calls.at(-1);
        },
    };
}

test("stock-only denial displays generic permission error, not indefinite loading", () => {
    const f = fixture();
    const result = f.render({ branchDenied: false, stockDenied: true, stockError: false });
    assert.equal(result[1], "error");
    assert.equal(result[2].errorTitleKey, "error-permission-denied");
    assert.equal(result[2].retry, f.retry);
    assert.equal(result[2].shape, "list");
});

test("stock denial fallback renders an alert even without shared renderer", () => {
    const f = fixture(false);
    f.render({ branchDenied: false, stockDenied: true });
    const markup = f.host.innerHTML;
    assert.match(markup, /role="alert"/);
    assert.match(markup, /permission/i);
    assert.doesNotMatch(markup, /Loading|filter stays empty/);
});

test("branch denial retains existing branch-specific explanation", () => {
    const f = fixture();
    const result = f.render({ branchDenied: true, stockDenied: true });
    assert.equal(result[1], "error");
    assert.equal(result[2].errorTitleKey, "retail-branches-denied");
    assert.equal(result[2].retry, f.retry);
});

test("real pending load remains loading and general failure remains error", () => {
    const f = fixture();
    assert.equal(f.render({})[1], "loading");
    const error = f.render({ stockError: true });
    assert.equal(error[1], "error");
    assert.equal(error[2].retry, f.retry);
    assert.notEqual(error[2].errorTitleKey, "error-permission-denied");
});

test("successful empty or healthy reading after denial uses matching state", () => {
    const f = fixture();
    f.render({ stockDenied: true });
    const empty = f.render({ stockLoaded: true }, "empty");
    assert.equal(empty[1], "empty");
    assert.equal(empty[2].titleKey, "retail-no-stock");
    const healthy = f.render({ stockLoaded: true }, "healthy");
    assert.equal(healthy[1], "empty");
    assert.equal(healthy[2].titleKey, "retail-no-alerts");
});
