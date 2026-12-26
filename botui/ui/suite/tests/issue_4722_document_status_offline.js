"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");

const controller = fs.readFileSync(path.join(__dirname, "../analytics/analytics-docs-06-controller.js"), "utf8");

function fixture() {
    const listeners = {};
    const calls = [];
    let reply;
    const ns = {
        ENDPOINT: "/api/analytics/documents/summary",
        RANGES: { "24h": 24 },
        SCOPE_FIELDS: [],
        lastModel: null,
        lastDisplay: {},
        setStatus: kind => calls.push(["status", kind]),
        markAllTables: kind => calls.push(["tables", kind]),
        renderFreshness: () => {},
        normalize: payload => payload && payload.sections && payload.sections.length ? payload : null,
        render(model) {
            this.lastModel = model;
            this.lastDisplay = { synthetic: true };
            this.setStatus("ready");
            calls.push(["render", model]);
        },
    };
    let visible = false; const activePane = { classList: { contains: name => name === "active" && visible } };
    const document = {
        readyState: "complete",
        getElementById: id => id === "analytics-documents-pane" ? activePane : null,
        addEventListener: () => {},
    };
    const window = {
        AnalyticsDocs: ns,
        addEventListener: (name, fn) => { listeners[name] = fn; },
    };
    const context = vm.createContext({
        window, document,
        fetch: () => reply,
    });
    vm.runInContext(controller, context); visible = true;
    return {
        ns, calls,
        load(response) { reply = Promise.resolve(response); ns.load(); },
        pending(promise) { reply = promise; ns.load(); },
        settle: () => new Promise(resolve => setImmediate(resolve)),
        locale: () => listeners.localeChanged(),
        listeners,
    };
}

function response(status, payload) {
    return { status, ok: status >= 200 && status < 300, json: async () => payload };
}

function state(f, kind) {
    assert.deepEqual(f.calls.slice(-2), [["status", kind], ["tables", kind]]);
}

test("404 is unavailable, not an empty document report", async () => {
    const f = fixture();
    f.load(response(404)); await f.settle();
    state(f, "error");
});

test("204 remains legitimate empty even after locale changed", async () => {
    const f = fixture();
    f.load(response(204)); await f.settle();
    state(f, "empty");
    f.locale(); state(f, "empty");
});

test("successful empty response remains empty", async () => {
    const f = fixture();
    f.load(response(200, { sections: [] })); await f.settle();
    state(f, "empty");
});

test("locale refresh preserves error rather than showing empty", async () => {
    const f = fixture();
    f.load(response(500)); await f.settle();
    state(f, "error");
    f.locale(); state(f, "error");
});

test("locale refresh preserves loading while a response is pending", async () => {
    const f = fixture();
    let resolve;
    f.pending(new Promise(r => { resolve = r; }));
    state(f, "loading");
    f.locale(); state(f, "loading");
    resolve(response(204)); await f.settle(); state(f, "empty");
});

test("successful nonempty report renders and relocalizes the model", async () => {
    const f = fixture();
    const payload = { sections: [1] };
    f.load(response(200, payload)); await f.settle();
    assert.deepEqual(f.calls.at(-1), ["render", payload]);
    f.locale();
    assert.deepEqual(f.calls.at(-1), ["render", payload]);
});

test("successful refresh after an error restores report state", async () => {
    const f = fixture();
    f.load(response(404)); await f.settle();
    state(f, "error");
    const payload = { sections: [1] };
    f.load(response(200, payload)); await f.settle();
    assert.deepEqual(f.calls.at(-1), ["render", payload]);
});
