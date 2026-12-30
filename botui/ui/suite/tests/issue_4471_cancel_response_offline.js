"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const wire = fs.readFileSync(require.resolve("../vibe/run/06_wire.js"), "utf8");
const source = wire.slice(wire.indexOf("var CANCEL_REQUEST_TIMEOUT_MS"), wire.indexOf("function hasActiveRun()"));

function fixture() {
    const timers = new Map(), calls = [], cards = [], messages = [];
    let resolve;
    const response = new Promise(done => { resolve = done; });
    const state = { runId: "one", run: null, cancelRequests: {} };
    const context = {
        state,
        api(path, opts) { calls.push([path, JSON.parse(opts.body).project_id]); return response; },
        cancelInfo: id => state.cancelRequests[id],
        activeProjectId: () => "selected",
        isActiveRunState: s => s === "running",
        isTerminalRunState: s => ["cancelled", "completed"].includes(s),
        setTimeout(fn, delay) { timers.set(delay, fn); return delay; },
        clearTimeout: delay => timers.delete(delay),
        renderRunCard() { cards.push(state.cancelRequests.one.closed ? "active" : "pending"); },
        updateRibbonStatus() {},
        uiMsg: text => messages.push(text),
        vibeT: (_, fallback) => fallback
    };
    vm.runInNewContext(source, context);
    return { context, timers, calls, cards, messages, resolve };
}

for (const mode of ["rejected", "http", "timeout"]) {
    test(mode + " resets the card immediately without waiting for a poll", async () => {
        const f = fixture();
        const first = f.context.runStop();
        assert.equal(first, f.context.runStop());
        assert.deepEqual(f.calls, [["/api/vibe/run/one/cancel", "selected"]]);
        if (mode === "timeout") f.timers.get(15000)();
        else f.resolve(mode === "http" ? { http_status: 503 } : { success: false });
        assert.equal((await first).success, false);
        assert.deepEqual(f.cards, ["pending", "active"]);
        assert.match(f.messages[0], /Could not stop/);
    });
}

test("accepted request waits for terminal observation", async () => {
    const f = fixture();
    const pending = f.context.runStop();
    f.resolve({ success: true });
    assert.equal((await pending).pending, true);
    assert.equal(f.context.state.cancelRequests.one.closed, false);
    f.context.observeRunForCancellation({run_id:"one",project_id:"selected",state:"completed"});
    assert.equal(f.context.state.cancelRequests.one, undefined);
    assert.equal(f.timers.size, 0);
});

test("a late rejection does not repaint a different selection", async () => {
    const f = fixture();
    const pending = f.context.runStop();
    f.context.state.runId = "two";
    f.resolve({ success: false });
    await pending;
    assert.deepEqual(f.cards, ["pending"]);
    assert.deepEqual(f.messages, []);
});

test("focus clears the old terminal ribbon before the first poll", () => {
    const transport = fs.readFileSync(require.resolve("../vibe/run/04_transport.js"), "utf8");
    const noop = () => {};
    const state = { runId: "old", run: { state: "cancelled" }, viewRevision: 1 };
    let ribbon = "CANCELLED";
    const context = {
        state, clearRunCardDisplay: noop, q: () => null, setText: noop,
        shortRunId: id => id, vibeT: (_, fallback) => fallback,
        renderRunCard: noop, renderEventLog: noop, renderTodoBoard: noop,
        updateRibbonStatus: text => { ribbon = text; },
        startPolling() {
            assert.equal(state.runId, "new");
            assert.equal(state.run, null);
            assert.equal(ribbon, "LOADING");
        },
        startTicker: noop
    };
    vm.runInNewContext(transport.slice(0, transport.indexOf("function start(")), context);
    context.runFocus("new", { skipLists: true });
});
