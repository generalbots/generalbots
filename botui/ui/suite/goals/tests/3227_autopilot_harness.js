#!/usr/bin/env node
"use strict";

// #3227 — shared harness for the offline autopilot regression tests.
//
// Loads the shipped Goals modules in a Node vm with a DOM stub and a scripted
// translator, so the tests can assert the state machine, the accessible names
// and the legend popover without a browser.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const MODULES = [
    path.join(__dirname, "..", "modules", "01_state_utils.js"),
    path.join(__dirname, "..", "modules", "13_autopilot_state.js"),
    path.join(__dirname, "..", "modules", "13b_autopilot_render.js"),
    path.join(__dirname, "..", "modules", "13_autopilot.js")
];
const SOURCES = MODULES.map((file) => ({
    name: path.basename(file),
    source: fs.readFileSync(file, "utf8")
}));

const STRINGS = {
    "goals-autopilot-state-manual": "Manual",
    "goals-autopilot-state-running": "Running",
    "goals-autopilot-state-paused": "Paused",
    "goals-autopilot-state-failed": "Failed",
    "goals-autopilot-state-done": "Done",
    "goals-autopilot-a11y": "Autopilot: { $state }",
    "goals-autopilot-open-runs": "Open in the Runs tab",
    "goals-autopilot-last-run": "Last run: { $when }",
    "goals-autopilot-failure-ratio": "Failures: { $count } of { $max }",
    "goals-autopilot-failure-count": "Failures: { $count }",
    "goals-autopilot-program-none": "Metric source",
    "goals-autopilot-reason-owner": "Paused by the owner",
    "goals-autopilot-reason-failure": "Paused after repeated failures",
    "goals-autopilot-reason-archived": "Paused because the objective is archived",
    "goals-autopilot-reason-budget": "Paused at the checkpoint budget",
    "goals-autopilot-reason-stopped": "Run stopped",
    "goals-autopilot-reason-generic": "Reason: { $reason }",
    "goals-autopilot-unknown": "Unknown run status: { $status }",
    "goals-autopilot-last-output": "Last output: { $text }",
    "goals-autopilot-api-status": "API status: { $status }",
    "goals-autopilot-objective-summary": "Autopilot: { $states }",
    "goals-autopilot-label": "Autopilot",
    "goals-autopilot-legend-title": "Autopilot states",
    "goals-autopilot-legend-hint": "The state comes from the goal-run API.",
    "goals-autopilot-binding-note": "A key result without a run stays manual.",
    "goals-autopilot-filter-label": "Filtered by key result: { $title }",
    "goals-autopilot-filter-clear": "Clear filter"
};

const OBJ = "11111111-1111-4111-8111-111111111111";
const KR_MANUAL = { id: "kr-manual", title: "Manual KR", target_value: 100 };
const KR_RUNNING = { id: "kr-running", title: "Running KR", target_value: 40 };
const KR_PAUSED = { id: "kr-paused", title: "Paused KR", target_value: 55 };
const KR_FAILED = { id: "kr-failed", title: "Failed KR", target_value: 70 };
const KR_DONE = { id: "kr-done", title: "Done KR", target_value: 90 };
const KEY_RESULTS = [KR_MANUAL, KR_RUNNING, KR_PAUSED, KR_FAILED, KR_DONE];

function run(id, status, target, extra) {
    return Object.assign({
        id: id,
        status: status,
        target_value: target,
        failure_count: 0,
        max_failures: 3,
        program_ref: "tool:check_sales",
        reason: null,
        last_output: null,
        last_run_at: "2026-12-05T09:00:00Z"
    }, extra || {});
}

const RUNS = [
    run("run-manual", "stopped", 100, { reason: "stopped" }),
    run("run-running", "running", 40),
    run("run-paused", "paused", 55, { reason: "failure_limit", failure_count: 3 }),
    run("run-failed", "failed", 70, {
        reason: "program_failed", failure_count: 1, last_output: "tool exited 1"
    }),
    run("run-done", "completed", 90)
];

function makeDocument(elements) {
    const listeners = {};
    const mounted = elements || {};
    return {
        readyState: "complete",
        activeElement: null,
        querySelector() { return null; },
        querySelectorAll() { return []; },
        getElementById(id) { return mounted[id] || null; },
        addEventListener(type, handler) {
            (listeners[type] = listeners[type] || []).push(handler);
        },
        removeEventListener(type, handler) {
            listeners[type] = (listeners[type] || []).filter((entry) => entry !== handler);
        },
        dispatch(type, detail) {
            (listeners[type] || []).forEach((handler) => handler({ detail: detail || {} }));
        },
        // Full event (click target, key) for the legend/popover handlers.
        emit(type, event) {
            (listeners[type] || []).forEach((handler) => handler(event));
        }
    };
}

/* Minimal element for the header legend: attributes, hidden and the closest()
   lookup the delegated handlers use. */
function fakeElement(id) {
    const attributes = {};
    return {
        id: id,
        hidden: false,
        innerHTML: "",
        setAttribute(name, value) { attributes[name] = String(value); },
        getAttribute(name) {
            return Object.prototype.hasOwnProperty.call(attributes, name)
                ? attributes[name] : null;
        },
        removeAttribute(name) { delete attributes[name]; },
        contains() { return false; },
        closest(selector) { return selector === "#" + id ? this : null; },
        querySelector() { return null; }
    };
}

/* One fresh module instance: the module polls on load, so each scenario owns
   its own timer table and translator. */
function scenario(options) {
    const opt = options || {};
    const doc = makeDocument(opt.elements || null);
    const timers = { intervals: [], cleared: [], nextId: 1 };
    const warnings = [];
    const window = {
        // `emptyI18n` simulates a catalogue that answers with an empty string,
        // which is what emptied the production aria-label (#3227 UAT).
        gbT: opt.emptyI18n ? () => "" : (key, fallback, params) => {
            let text = Object.prototype.hasOwnProperty.call(STRINGS, key)
                ? STRINGS[key]
                : (fallback === undefined ? key : String(fallback));
            if (params && typeof params === "object") {
                Object.keys(params).forEach((name) => {
                    text = text.replace(
                        new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"),
                        String(params[name])
                    );
                });
            }
            return text;
        },
        setInterval: (fn, ms) => {
            const id = timers.nextId++;
            timers.intervals.push({ id: id, fn: fn, ms: ms });
            return id;
        },
        clearInterval: (id) => { timers.cleared.push(id); },
        setTimeout: (fn) => { fn(); return 0; },
        addEventListener() {},
        removeEventListener() {},
        location: { search: "" }
    };
    const sandbox = {
        window: window,
        document: doc,
        fetch: () => Promise.resolve({ ok: true, json: () => Promise.resolve({ runs: [] }) }),
        console: {
            warn: (message) => warnings.push(String(message)),
            debug: () => {},
            log: () => {},
            error: (message) => { throw new Error(String(message)); }
        },
        Promise: Promise,
        JSON: JSON,
        Date: Date,
        Object: Object,
        Array: Array,
        String: String,
        Number: Number,
        RegExp: RegExp,
        URLSearchParams: URLSearchParams,
        encodeURIComponent: encodeURIComponent
    };
    vm.createContext(sandbox);
    SOURCES.forEach((entry) => vm.runInContext(entry.source, sandbox, { filename: entry.name }));
    const app = window.__gbGoals;
    assert(app && app.autopilotState, "the module exposes autopilotState");
    assert(window.__gbGoalsAutopilot, "the module exposes its lifecycle");
    return { app: app, window: window, doc: doc, timers: timers, warnings: warnings };
}

const GOALS_HTML = fs.readFileSync(path.join(__dirname, "..", "goals.html"), "utf8");

/* A sparse run: only `status` set (no date, no program, no output). */
function bindSparseRun(options) {
    const instance = scenario(options);
    const { app } = instance;
    app.state.selectedObjective = {
        id: OBJ,
        key_results: [{ id: "kr-sparse", title: "Sparse", target_value: 40 }],
    };
    app.state.runsByObjective = {
        [OBJ]: [{ id: "run-sparse", status: "running", target_value: 40 }],
    };
    app.bindForObjective(app.state.selectedObjective);
    instance.kr = { id: "kr-sparse", target_value: 40 };
    return instance;
}

module.exports = {
    assert,
    OBJ,
    KEY_RESULTS,
    KR_MANUAL,
    KR_RUNNING,
    KR_FAILED,
    RUNS,
    run,
    fakeElement,
    scenario,
    GOALS_HTML,
    bindSparseRun,
};
