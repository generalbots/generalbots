"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const path = require("node:path");

test("standalone Handoff sends CSRF only on local mutations", async () => {
    const window = {};
    const sent = [];
    vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../modules/01_core.js"), "utf8"), {
        window,
        document: { cookie: "other=1; csrf_token=test%2Bvalue" },
        fetch: async (_, options) => {
            sent.push(options.headers["X-CSRF-Token"]);
            return { ok: true, status: 204 };
        }
    });
    const app = window.HandoffApp;
    await app.api("/api/handoff/agents/self", { method: "POST" });
    await app.api("/api/handoff/queue");
    await app.api("https://example.invalid/api/handoff/queue", { method: "POST" });
    assert.deepEqual(sent, ["test+value", undefined, undefined]);
    assert.equal((app.t || app["t"])("failure", "Failed {error}", { error: "HTTP 403" }), "Failed HTTP 403");
});
