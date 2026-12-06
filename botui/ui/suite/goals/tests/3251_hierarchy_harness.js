#!/usr/bin/env node
"use strict";

// #3251 — shared harness for the offline hierarchy regression tests.
//
// Loads the shipped Goals hierarchy modules in a Node vm with a DOM stub and a
// scripted translator, so the tests can assert the level contract, the payload
// of a write, the filter query and the by-level rendering without a browser or
// a server.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const MODULES = [
    path.join(__dirname, "..", "modules", "01_state_utils.js"),
    path.join(__dirname, "..", "modules", "14_hierarchy_model.js"),
    path.join(__dirname, "..", "modules", "14b_hierarchy_view.js"),
    path.join(__dirname, "..", "modules", "14c_hierarchy_boot.js"),
    path.join(__dirname, "..", "modules", "14d_objective_form.js")
];
const SOURCES = MODULES.map(function (file) {
    return { name: path.basename(file), source: fs.readFileSync(file, "utf8") };
});

const STRINGS = {
    "goals-level-label": "Level",
    "goals-level-all": "All levels",
    "goals-level-company": "Company",
    "goals-level-department": "Department",
    "goals-level-team": "Team",
    "goals-level-individual": "Individual",
    "goals-level-unknown": "Unknown level",
    "goals-level-help-company": "Aligned with the whole organization. It cannot carry a department or a team.",
    "goals-level-help-department": "Belongs to one department. A team must not be set.",
    "goals-level-help-team": "Belongs to one department and one team.",
    "goals-level-help-individual": "Personal objective. The units are optional context.",
    "goals-level-empty-company": "No company objectives yet.",
    "goals-level-empty-department": "No department objectives yet.",
    "goals-level-empty-team": "No team objectives yet.",
    "goals-level-empty-individual": "No individual objectives yet.",
    "goals-level-filter-applied": "Objectives filtered by { $level }.",
    "goals-level-field-department": "Department",
    "goals-level-field-team": "Team",
    "goals-level-unit-hint": "Paste the id from your organization directory. A company objective carries no unit.",
    "goals-level-error-unit-required": "This level needs its unit.",
    "goals-level-error-unit-not-allowed": "This level cannot carry a department or a team.",
    "goals-level-error-unknown": "That hierarchy level is not one of the four levels.",
    "goals-level-error-generic": "The hierarchy change was refused.",
    "goals-hierarchy-unavailable": "Hierarchy unavailable.",
    "goals-hierarchy-unavailable-hint": "The hierarchy could not be loaded.",
    "goals-hierarchy-retry": "Try again",
    "goals-hierarchy-loading": "Loading hierarchy…",
    "goals-hierarchy-loaded": "Hierarchy loaded: { $count } objectives.",
    "goals-hierarchy-no-objectives": "This hierarchy has no objectives yet.",
    "goals-hierarchy-node-label": "{ $title }, { $status }, { $level }, score { $score }%",
    "goals-alignment-list": "Alignment list",
    "goals-objective-title-required": "An objective needs a title."
};

function translate(key, fallback, params) {
    let text = Object.prototype.hasOwnProperty.call(STRINGS, key)
        ? STRINGS[key]
        : (fallback === undefined ? key : String(fallback));
    if (params && typeof params === "object") {
        Object.keys(params).forEach(function (name) {
            text = text.replace(
                new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"),
                String(params[name])
            );
        });
    }
    return text;
}

function makeDocument(mounted) {
    const listeners = {};
    const elements = mounted || {};
    return {
        readyState: "complete",
        body: {
            addEventListener: function (type, handler) {
                (listeners[type] = listeners[type] || []).push(handler);
            }
        },
        getElementById: function (id) { return elements[id] || null; },
        querySelector: function () { return null; },
        querySelectorAll: function () { return []; },
        addEventListener: function (type, handler) {
            (listeners[type] = listeners[type] || []).push(handler);
        },
        removeEventListener: function () {},
        emit: function (type, event) {
            (listeners[type] || []).forEach(function (handler) { handler(event); });
        }
    };
}

function scenario(options) {
    const opt = options || {};
    const doc = makeDocument(opt.elements);
    const net = { url: "", handler: null };
    const window = {
        gbT: translate,
        setTimeout: function (fn) { fn(); return 0; },
        addEventListener: function () {},
        removeEventListener: function () {},
        location: { search: "" }
    };
    const sandbox = {
        window: window,
        document: doc,
        fetch: function (url) {
            net.url = String(url);
            if (net.handler) return net.handler(url);
            return Promise.reject(new Error("no network in tests"));
        },
        console: { warn: function () {}, debug: function () {}, log: function () {}, error: function () {} },
        Promise: Promise,
        JSON: JSON,
        Date: Date,
        Object: Object,
        Array: Array,
        String: String,
        Number: Number,
        RegExp: RegExp,
        encodeURIComponent: encodeURIComponent
    };
    vm.createContext(sandbox);
    SOURCES.forEach(function (entry) {
        vm.runInContext(entry.source, sandbox, { filename: entry.name });
    });
    const app = window.__gbGoals;
    assert(app && app.normalizeLevel, "the hierarchy modules load and expose the model");
    return { app: app, doc: doc, window: window, net: net };
}

// A form stub with the named controls the payload readers look up.
function formStub(values) {
    return {
        querySelector: function (selector) {
            const match = /\[name="([^"]+)"\]/.exec(selector);
            if (!match) return null;
            const value = values[match[1]];
            return { value: value === undefined || value === null ? "" : String(value) };
        }
    };
}

const GOALS_HTML = fs.readFileSync(path.join(__dirname, "..", "goals.html"), "utf8");

const COMPANY_GOAL = {
    id: "obj-company",
    title: "Reach every city",
    status: "on_track",
    score: 0.5,
    level: "company"
};
const CHILD_GOAL = {
    id: "obj-department",
    title: "Open the north depot",
    status: "at_risk",
    score: 0.25,
    level: "department",
    department_id: "dept-north"
};
const BY_LEVEL_PAYLOAD = {
    levels: [
        { level: "team", objectives: [] },
        {
            level: "company",
            objectives: [{
                objective: COMPANY_GOAL,
                key_results: [],
                children: [{ objective: CHILD_GOAL, key_results: [], children: [] }]
            }]
        },
        { level: "department", objectives: [] },
        { level: "individual", objectives: [] }
    ]
};

module.exports = {
    assert,
    scenario,
    formStub,
    translate,
    GOALS_HTML,
    COMPANY_GOAL,
    CHILD_GOAL,
    BY_LEVEL_PAYLOAD
};
