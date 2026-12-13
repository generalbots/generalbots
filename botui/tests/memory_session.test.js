"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const path = require("node:path");

function fixture() {
    const calls = [];
    const window = {};
    const document = { cookie: "csrf_token=fallback", getElementById: () => null };
    const fetch = async (url, options) => {
        calls.push({ url, options });
        return { ok: true, json: async () => ({ items: [] }) };
    };
    const context = vm.createContext({ window, document, Headers, fetch });
    function open() {
        for (const file of ["memory-state.js", "memory-modals.js"]) {
            const script = path.join(__dirname, "..", "ui", "suite", "memory", file);
            vm.runInContext(fs.readFileSync(script, "utf8"), context);
        }
    }
    open();
    return { calls, context, open, window };
}

test("Memory opens twice and uses the cookie session for reads and CSRF-protected writes", async () => {
    const { calls, context, open, window } = fixture();
    open();
    window.GBSession = { fetch: context.fetch };
    context.fetch = () => assert.fail("must use suite session");
    window.GBSecurity = { getCsrfToken: () => "current" };
    for (const method of ["GET", "POST", "PUT", "DELETE"]) {
        await context.memApi("/api/memory/items", { method });
        const { options } = calls.at(-1);
        assert.equal(options.credentials, "same-origin");
        assert.equal(options.mode, "same-origin");
        assert.equal(options.headers.get("Authorization"), null);
        assert.equal(options.headers.get("X-CSRF-Token"), method === "GET" ? null : "current");
    }
    assert.equal(calls.length, 4);
});

test("Memory uses the current CSRF cookie without the suite helper and propagates 401", async () => {
    const { calls, context, window } = fixture();
    await context.memApi("/api/memory/import", { method: "POST", body: "{}" });
    assert.equal(calls[0].options.headers.get("X-CSRF-Token"), "fallback");
    assert.equal(calls[0].options.headers.get("Content-Type"), "application/json");
    window.GBSession = { fetch: async () => ({ ok: false, status: 401, json: async () => ({}) }) };
    await assert.rejects(context.memApi("/api/memory/items"), /401/);
});

test("Cancelling a Memory deletion never sends a write", async () => {
    const { calls, context, window } = fixture();
    window.GBModal = { confirm: async () => false };
    await context.deleteItem("item");
    assert.equal(calls.length, 0);
});
