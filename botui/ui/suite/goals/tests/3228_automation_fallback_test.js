#!/usr/bin/env node
"use strict";

// #3228 — the chat consent fallback must land on the real Runs tab and retain
// the key-result context carried by the command-catalog deep link.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const source = fs.readFileSync(
    path.join(__dirname, "..", "modules", "07_links.js"),
    "utf8"
);
const listeners = {};
const calls = [];
const objectiveId = "objective-3228";
const keyResultId = "kr-3228";
const window = {
    __gbGoals: {
        state: {
            objectives: [{
                id: objectiveId,
                key_results: [{ id: keyResultId, title: "Automate the report" }]
            }],
            selectedObjective: null
        },
        selectObjective(id) {
            this.state.selectedObjective = this.state.objectives.find((item) => item.id === id);
            calls.push(["selectObjective", id]);
        },
        switchGoalsView(view, options) {
            calls.push(["switchGoalsView", view, options]);
        },
        openRunsForKeyResult(id) {
            calls.push(["openRunsForKeyResult", id]);
        }
    },
    __gbAppParams__: {
        okr_id: objectiveId,
        tab: "runs",
        kr_id: keyResultId
    },
    setTimeout(fn) { fn(); return 0; }
};
const document = {
    readyState: "complete",
    addEventListener(type, handler) { (listeners[type] ||= []).push(handler); }
};
const sandbox = {
    window,
    document,
    URLSearchParams,
    String,
    Object,
    Array,
    Promise,
    console: { warn() {}, error() {} }
};
vm.createContext(sandbox);
vm.runInContext(source, sandbox, { filename: "07_links.js" });

assert.strictEqual(JSON.stringify(calls), JSON.stringify([
    ["selectObjective", objectiveId],
    ["switchGoalsView", "runs", { keepFilter: true }],
    ["openRunsForKeyResult", keyResultId]
]));
assert.strictEqual((listeners["gb:deep-link"] || []).length, 1);
console.log("#3228 Runs-tab fallback passed");
