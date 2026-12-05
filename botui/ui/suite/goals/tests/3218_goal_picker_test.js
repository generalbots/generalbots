#!/usr/bin/env node
"use strict";

// #3218 — offline regression for the suite-wide goal picker.
//
// Loads the shipped module in a Node vm with a tiny DOM stub and a scripted
// `fetch`, and proves the picker's contract: it renders exactly the objectives
// the API returned (a private goal the server omitted is never offered), a
// search filters them, attach/detach hit the one link store and round-trip the
// chip, and a caller with no objectives gets the labelled empty state with the
// "create an objective" action.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const MODULES = [
    path.join(__dirname, "..", "modules", "10_goal_picker_model.js"),
    path.join(__dirname, "..", "modules", "11_goal_picker_dom.js")
];
const SOURCES = MODULES.map((file) => ({ name: path.basename(file), source: fs.readFileSync(file, "utf8") }));

const STRINGS = {
    "app-goals-name": "Goals",
    "goals-link-add": "Link to objective",
    "goals-link-picker-label": "Search objectives",
    "goals-link-placeholder": "Search objectives…",
    "goals-link-empty": "No objectives yet.",
    "goals-link-empty-action": "Create an objective",
    "goals-link-empty-search": "No objective matches that search.",
    "goals-link-detach": "Unlink objective",
    "goals-link-load-failed": "Objectives are unavailable right now.",
    "goals-link-saved": "Objective linked.",
    "goals-link-removed": "Objective unlinked.",
    "goals-link-attach-failed": "Could not link the objective.",
    "goals-link-detach-failed": "Could not unlink the objective.",
    "chat-link-goal": "Link to goal"
};

const GOAL_A = {
    id: "11111111-1111-4111-8111-111111111111",
    title: "Grow ARR to 5M",
    visibility: "team",
    period: "q3-2026",
    status: "on_track"
};
const GOAL_B = {
    id: "22222222-2222-4222-8222-222222222222",
    title: "Hire two engineers",
    visibility: "organization",
    period: "q3-2026",
    status: "active"
};
const GOAL_PRIVATE = {
    id: "33333333-3333-4333-8333-333333333333",
    title: "Private: my own objective",
    visibility: "private"
};

class FakeNode {
    constructor(tag) {
        this.tagName = String(tag || "div").toUpperCase();
        this.className = "";
        this.attributes = {};
        this.children = [];
        this.parentNode = null;
        this.dataset = {};
        this.hidden = false;
        this._text = "";
        this._listeners = {};
    }

    set textContent(value) {
        this._text = String(value == null ? "" : value);
        this.children.forEach((child) => { child.parentNode = null; });
        this.children = [];
    }

    get firstChild() {
        return this.children.length ? this.children[0] : null;
    }

    get textContent() {
        if (this.children.length === 0) return this._text;
        return this.children.map((child) => child.textContent).join("");
    }

    setAttribute(name, value) {
        this.attributes[name] = String(value);
        if (name === "hidden") this.hidden = true;
    }

    getAttribute(name) {
        return Object.prototype.hasOwnProperty.call(this.attributes, name)
            ? this.attributes[name] : null;
    }

    appendChild(child) {
        child.parentNode = this;
        this.children.push(child);
        return child;
    }

    removeChild(child) {
        const index = this.children.indexOf(child);
        if (index >= 0) this.children.splice(index, 1);
        child.parentNode = null;
        return child;
    }

    remove() {
        if (this.parentNode) this.parentNode.removeChild(this);
    }

    addEventListener(type, handler) {
        (this._listeners[type] = this._listeners[type] || []).push(handler);
    }

    fire(type, event) {
        const handlers = this._listeners[type] || [];
        handlers.forEach((handler) => handler(event || { preventDefault() {}, stopPropagation() {} }));
    }

    click() {
        this.fire("click");
    }

    focus() {}

    all() {
        const out = [];
        const walk = (node) => {
            node.children.forEach((child) => { out.push(child); walk(child); });
        };
        walk(this);
        return out;
    }

    querySelectorAll(selector) {
        const nodes = this.all();
        if (selector === "[data-gb-goal-option]") {
            return nodes.filter((node) => node.getAttribute("data-gb-goal-option") !== null);
        }
        if (selector === "[data-gb-goal-picker]") {
            return nodes.filter((node) => node.getAttribute("data-gb-goal-picker") !== null);
        }
        if (selector.charAt(0) === ".") {
            const name = selector.slice(1);
            return nodes.filter((node) => String(node.className).split(/\s+/).indexOf(name) !== -1);
        }
        if (selector.charAt(0) === "[") {
            const name = selector.slice(1, -1);
            return nodes.filter((node) => node.getAttribute(name) !== null);
        }
        return nodes.filter((node) => node.tagName === selector.toUpperCase());
    }

    querySelector(selector) {
        const found = this.querySelectorAll(selector);
        return found.length ? found[0] : null;
    }
}

function makeDocument() {
    const listeners = {};
    return {
        readyState: "complete",
        createElement(tag) { return new FakeNode(tag); },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        getElementById() { return null; },
        addEventListener(type, handler) {
            (listeners[type] = listeners[type] || []).push(handler);
        },
        dispatch(type, detail) {
            (listeners[type] || []).forEach((handler) => handler({ detail: detail || {} }));
        }
    };
}

/* One picker instance per scenario: a fresh module, DOM and scripted fetch. */
function scenario(options) {
    const doc = makeDocument();
    const calls = [];
    const fetch = (url, init) => {
        const method = (init && init.method) || "GET";
        calls.push({ url: url, method: method, body: init && init.body ? JSON.parse(init.body) : null });
        let payload = null;
        if (url.indexOf("/api/goals/objectives") === 0) {
            payload = options.objectives || [];
        } else if (url.indexOf("/api/goals/links") === 0 && method === "GET") {
            payload = { subject: "ticket:T-1", goals: options.attached || [] };
        } else if (url.indexOf("/api/goals/links") === 0 && method === "POST") {
            payload = { subject: "ticket:T-1", goals: [GOAL_A] };
        } else if (url.indexOf("/api/goals/links") === 0 && method === "DELETE") {
            payload = { subject: "ticket:T-1", goals: [] };
        }
        return Promise.resolve({
            ok: true,
            status: 200,
            json: () => Promise.resolve(payload)
        });
    };
    const window = {
        gbT: (key, fallback) => STRINGS[key] || fallback,
        localStorage: { getItem: () => "" },
        sessionStorage: { getItem: () => "" },
        setTimeout: (fn) => { fn(); return 0; },
        requestAnimationFrame: (fn) => { fn(); return 0; }
    };
    const sandbox = {
        window: window,
        document: doc,
        fetch: fetch,
        console: console,
        Promise: Promise,
        JSON: JSON,
        Date: Date,
        Object: Object,
        Array: Array,
        String: String,
        RegExp: RegExp,
        encodeURIComponent: encodeURIComponent
    };
    vm.createContext(sandbox);
    SOURCES.forEach((entry) => vm.runInContext(entry.source, sandbox, { filename: entry.name }));
    const picker = window.GBGoalPicker;
    assert(picker, "GBGoalPicker must be exposed on window");
    return { picker: picker, doc: doc, calls: calls, window: window };
}

const flush = () => new Promise((resolve) => setImmediate(resolve));
const nodeWith = (root, attribute) =>
    root.all().filter((node) => node.getAttribute(attribute) !== null);

async function testPickerListsOnlyVisibleGoals() {
    const run = scenario({ objectives: [GOAL_A, GOAL_B] });
    const container = new FakeNode("div");
    const root = run.picker.mount(container, "ticket:T-1");
    assert(root, "mount returns a picker");
    await flush();

    const add = root.all().filter((node) => node.className === "gb-goal-add")[0];
    assert(add, "picker exposes the add button");
    add.click();
    await flush();
    await flush();

    const options = nodeWith(root, "data-gb-goal-option");
    assert.strictEqual(options.length, 2, "both visible goals are offered");
    assert.deepStrictEqual(
        options.map((node) => node.getAttribute("data-gb-goal-option")),
        [GOAL_A.id, GOAL_B.id],
        "the picker offers exactly the API result"
    );
    assert.ok(!options.some((node) => node.textContent.indexOf("Private") !== -1),
        "a goal the server did not return is never offered");
    assert.strictEqual(root.getAttribute("data-subject"),
        "ticket:T-1", "the picker is bound to the activity");
}

async function testSearchFiltersObjectives() {
    const run = scenario({ objectives: [GOAL_A, GOAL_B] });
    const container = new FakeNode("div");
    const root = run.picker.mount(container, "ticket:T-1");
    await flush();
    root.all().filter((node) => node.className === "gb-goal-add")[0].click();
    await flush();
    await flush();
    const input = root.all().filter((node) => node.className === "gb-goal-search")[0];
    assert(input, "combobox input exists");
    input.value = "hire";
    input.fire("input", {});

    const options = nodeWith(root, "data-gb-goal-option");
    assert.strictEqual(options.length, 1, "search narrows the list");
    assert.strictEqual(options[0].getAttribute("data-gb-goal-option"), GOAL_B.id);

    const model = run.picker.filterObjectives([GOAL_A, GOAL_B], "arr");
    assert.strictEqual(model.length, 1, "filterObjectives is case-insensitive");
    assert.strictEqual(run.picker.filterObjectives([GOAL_A, GOAL_B], "zzz").length, 0,
        "no match yields an empty list");
}

async function testAttachThenDetachRoundTrip() {
    const run = scenario({ objectives: [GOAL_A], attached: [] });
    const container = new FakeNode("div");
    const root = run.picker.mount(container, "ticket:T-1");
    await flush();

    root.all().filter((node) => node.className === "gb-goal-add")[0].click();
    await flush();
    await flush();

    const option = nodeWith(root, "data-gb-goal-option")[0];
    assert(option, "the objective is offered before attaching");
    option.fire("mousedown", { preventDefault() {} }); // the option handler is mousedown, not click
    await flush();
    await flush();

    const post = run.calls.filter((call) => call.method === "POST")[0];
    assert(post, "choosing an objective performs the attach POST");
    assert.strictEqual(post.url, "/api/goals/links");
    assert.strictEqual(post.body.subject, "ticket:T-1");
    assert.strictEqual(post.body.objective_id, GOAL_A.id);

    const chips = nodeWith(root, "data-gb-link");
    assert.strictEqual(chips.length, 1, "the attached objective renders as one chip");
    assert.strictEqual(chips[0].getAttribute("data-gb-link"), "gb://goal/" + GOAL_A.id);
    assert.strictEqual(chips[0].textContent.indexOf("Grow ARR to 5M") !== -1, true,
        "the chip carries the objective title");

    const popover = root.all().filter((node) => node.className === "gb-goal-popover")[0];
    assert(popover && popover.hidden === true, "the combobox closes after attaching");

    const detach = nodeWith(root, "data-gb-goal-detach")[0];
    assert(detach, "the chip offers a detach control");
    detach.click();
    await flush();
    await flush();

    const remove = run.calls.filter((call) => call.method === "DELETE")[0];
    assert(remove, "detach performs the DELETE");
    assert(remove.url.indexOf("subject=ticket%3AT-1") !== -1, "detach names the activity");
    assert(remove.url.indexOf("objective_id=" + GOAL_A.id) !== -1, "detach names the goal");
    assert.strictEqual(nodeWith(root, "data-gb-link").length, 0, "the chip disappears after detach");

    const store = run.calls.filter((call) => call.url.indexOf("/api/goals/links") === 0);
    assert.strictEqual(store.length, 3, "GET, POST and DELETE all use the one link store");
}

async function testEmptyStateOffersCreate() {
    const run = scenario({ objectives: [], attached: [] });
    const container = new FakeNode("div");
    const root = run.picker.mount(container, "ticket:T-1");
    await flush();
    root.all().filter((node) => node.className === "gb-goal-add")[0].click();
    await flush();
    await flush();

    const empty = root.all().filter((node) => node.className === "gb-goal-empty")[0];
    assert(empty, "empty state is part of the picker");
    assert.strictEqual(empty.hidden, false, "empty state is visible for a caller with no goals");
    assert(empty.textContent.indexOf("No objectives yet.") !== -1, "empty state is labelled");

    const create = root.all().filter((node) => node.className === "gb-goal-create")[0];
    assert(create, "the empty state links to creating an objective");
    assert.strictEqual(create.hidden, false, "the create action is visible");
    assert.strictEqual(nodeWith(root, "data-gb-goal-option").length, 0,
        "no options are invented for an empty catalog");
}

async function testAttachedChipLoadsFromTheStore() {
    const run = scenario({ objectives: [GOAL_A], attached: [{ id: GOAL_B.id, title: GOAL_B.title }] });
    const container = new FakeNode("div");
    const root = run.picker.mount(container, "ticket:T-1");
    await flush();
    await flush();

    const chips = nodeWith(root, "data-gb-link");
    assert.strictEqual(chips.length, 1, "a stored link is a chip on first paint");
    assert.strictEqual(chips[0].getAttribute("data-gb-link"), "gb://goal/" + GOAL_B.id);
    assert.strictEqual(chips[0].textContent.indexOf("Hire two engineers") !== -1, true,
        "the stored link survives a reload");
}

async function testSubjectValidation() {
    const run = scenario({ objectives: [], attached: [] });
    const container = new FakeNode("div");
    assert.strictEqual(run.picker.mount(container, "goal:abc"), null,
        "a goal is not an activity");
    assert.strictEqual(run.picker.mount(container, "http://example.test/x"), null,
        "a bare URL is refused");
    assert.deepStrictEqual(run.picker.parseSubject("gb://ticket/T-1"),
        run.picker.parseSubject("ticket:T-1"), "both subject spellings agree");
    assert(run.picker.attachRequest("ticket:T-1", GOAL_A.id).body.subject === "ticket:T-1");
    assert(run.picker.detachRequest("ticket:T-1", GOAL_A.id).method === "DELETE");
}

(async function main() {
    await testPickerListsOnlyVisibleGoals();
    await testSearchFiltersObjectives();
    await testAttachThenDetachRoundTrip();
    await testEmptyStateOffersCreate();
    await testAttachedChipLoadsFromTheStore();
    await testSubjectValidation();
    console.log("PASS: 3218 goal picker contract");
})().catch((error) => {
    console.error("FAIL:", error && error.message ? error.message : error);
    console.error(error && error.stack);
    process.exit(1);
});
