"use strict";

/* #4342 — reconcile passive Run Logger counts from the same scoped, deduped result events.
 * No server, browser, network request, live agent, provider, or cargo is used.
 * Run: node --test botui/ui/suite/tests/issue_4342_run_subcounts_offline.js
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");

const run = path.resolve(__dirname, "../vibe/run");
function sandbox(snapshot = {}) {
    const state = {
        runId: "fixture", viewRevision: 1, run: { run_id: "fixture", project_id: "p", state: "running", ...snapshot },
        phase: "acting", progress: 0, events: [], stageDone: {}, stageStates: {},
    };
    const requests = [], renders = [];
    const ctx = vm.createContext({
        state, console, window: {}, activeProjectId: () => "p", q: () => null,
        vibeT: (_key, fallback) => fallback, vibeStaleReason: () => "",
        api: (endpoint) => { requests.push(endpoint); return Promise.resolve({ success: true }); },
        loadRuns: () => {}, loadPipeline: () => {}, recomputePipelineProgress: () => {},
    });
    for (const file of ["02_render.js", "03_polling.js"]) {
        vm.runInContext(fs.readFileSync(path.join(run, file), "utf8"), ctx, { filename: file });
    }
    // No DOM or execution: render reads only the actual shipped count-label helper.
    ctx.renderRunCard = () => { renders.push(ctx.toolCallCountLabel(state.run)); };
    ctx.syncExecOverlay = () => {};
    const refreshEvents = ctx.refreshRunEvents;
    ctx.refreshRunEvents = () => {};
    ctx.loadPipeline = () => {};
    return { ctx, state, requests, renders, refreshEvents };
}
function event(id, type, tool, call, metadata = {}, extra = {}) {
    return { event_id: id, run_id: "fixture", event_type: type, tool_name: tool,
        timestamp: "2026-12-26T00:00:0" + id.slice(-1) + "Z",
        metadata: { call_id: call, ...metadata }, ...extra };
}
const success = event("e1", "tool_call_completed", "file/list", "c1", {}, { success: true });
const failed = event("e2", "tool_call_failed", "file/read", "c2", { retries: "2" }, { success: false });
const skipped = event("e3", "tool_call_skipped", "file/write", "c3", { outcome: "skipped" });
const fixture = [
    success, failed, skipped, failed, { ...failed, event_id: "dup2" },
    event("e4", "tool_call_started", "file/list", "c4"),
    event("e5", "tool_call_failed", "llm/chat", "c5", { retries: "3" }),
    event("e6", "tool_call_failed", "pipeline/build", "c6", { pipeline_stage_id: "build" }),
    event("e7", "tool_call_failed", "file/read", "c7", { retries: "9" }, { run_id: "other" }),
];
function counts(state) {
    const r = state.run;
    return [r.tool_call_count, r.failed_tool_call_count, r.skipped_tool_call_count, r.retried_tool_call_count];
}
const initial = { tool_call_count: 1, failed_tool_call_count: 0, skipped_tool_call_count: 0, retried_tool_call_count: 0 };

test("result events reconcile all count categories and deduplicate repeated frames", () => {
    const { ctx, state, requests } = sandbox(initial);
    ctx.applyEventsToState(fixture);
    assert.deepEqual(counts(state), [2, 1, 1, 1]);
    assert.equal(ctx.toolCallCountLabel(state.run), "2 tool calls · 1 failed · 1 skipped · 1 retried");
    ctx.applyEventsToState(fixture);
    assert.deepEqual(counts(state), [2, 1, 1, 1]);
    assert.equal(requests.length, 0);
});

test("bounded events never replace larger valid snapshot totals", () => {
    const { ctx, state } = sandbox({ tool_call_count: 20, failed_tool_call_count: 7,
        skipped_tool_call_count: 4, retried_tool_call_count: 5 });
    ctx.applyEventsToState(fixture);
    assert.deepEqual(counts(state), [20, 7, 4, 5]);
});

test("skipped-only evidence cannot invent an executed total or failed count", () => {
    const { ctx, state } = sandbox();
    ctx.applyEventsToState([skipped, skipped]);
    assert.deepEqual(counts(state), [undefined, undefined, 1, undefined]);
    assert.equal(ctx.toolCallCountLabel(state.run), "tool calls — · 1 skipped");
});

test("failed completion and metadata-skipped failure count in their actual categories", () => {
    const { ctx, state } = sandbox(initial);
    ctx.applyEventsToState([
        event("e1", "tool_call_completed", "file/read", "c1", {}, { success: false }),
        event("e2", "tool_call_failed", "file/read", "c2", { skipped: "true" }, { success: false }),
        event("e3", "tool_call_completed", "file/list", "c3", { retries: "3" }, { success: true }),
    ]);
    assert.deepEqual(counts(state), [2, 1, 1, 1]);
});

test("an equal-total delayed same-run poll does not undo already observed subcounts", async () => {
    const { ctx, state, requests, renders } = sandbox(initial);
    ctx.applyEventsToState(fixture);
    ctx.api = (endpoint) => {
        requests.push(endpoint);
        return Promise.resolve(endpoint.startsWith("/api/vibe/run/")
            ? { run_id: "fixture", project_id: "p", state: "running", tool_call_count: 2,
                failed_tool_call_count: 0, skipped_tool_call_count: 0, retried_tool_call_count: 0 }
            : { success: true, metrics: {} });
    };
    ctx.pollRun();
    for (let i = 0; i < 8; i++) await Promise.resolve();
    assert.deepEqual(counts(state), [2, 1, 1, 1]);
    assert.equal(renders.at(-1), "2 tool calls · 1 failed · 1 skipped · 1 retried");
    assert.ok(requests.every(p => p.includes("fixture")));
});

test("a skip-only event refreshes history and card without changing executed total", async () => {
    const { ctx, state, refreshEvents } = sandbox(initial);
    let refreshes = 0;
    ctx.api = () => Promise.resolve({ events: [skipped] });
    ctx.renderSources = () => {};
    ctx.renderEventLog = () => {};
    ctx.loadRuns = () => { refreshes += 1; };
    refreshEvents("fixture", 1, false);
    for (let i = 0; i < 8; i++) await Promise.resolve();
    assert.deepEqual(counts(state), [1, 0, 1, 0]);
    assert.equal(refreshes, 1);
    refreshEvents("fixture", 1, false);
    for (let i = 0; i < 8; i++) await Promise.resolve();
    assert.equal(refreshes, 1, "an identical frame does not refresh history again");
});

test("a different old run cannot contribute its counters to the selected run", async () => {
    const { ctx, state } = sandbox({ run_id: "previous", tool_call_count: 10,
        failed_tool_call_count: 4, skipped_tool_call_count: 3, retried_tool_call_count: 2 });
    ctx.api = (endpoint) => Promise.resolve(endpoint.startsWith("/api/vibe/run/")
        ? { run_id: "fixture", project_id: "p", state: "running", tool_call_count: 0,
            failed_tool_call_count: 0, skipped_tool_call_count: 0, retried_tool_call_count: 0 }
        : { success: true, metrics: {} });
    ctx.pollRun();
    for (let i = 0; i < 8; i++) await Promise.resolve();
    assert.deepEqual(counts(state), [0, 0, 0, 0]);
});
