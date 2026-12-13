#!/usr/bin/env node
"use strict";

// #3372 — offline regression: an AutoTask consent belongs to the exact key
// result selected when it was drafted. This drives the shipped Goals wizard
// through a small DOM, so it covers the real select/switch/approve path rather
// than only the pure helpers. No server, fetch, or browser is involved.

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULES = path.join(__dirname, "..", "goals", "modules");

function matchSelector(node, selector) {
    if (selector === "form") return node.tag === "form";
    if (selector === "button[type=submit]") return node.tag === "button";
    if (selector.startsWith(".")) {
        return String(node.className || "").split(/\s+/).includes(selector.slice(1));
    }
    const attribute = /^\[data-i18n=['"]([^'"]+)['"]\]$/.exec(selector);
    if (attribute) return node.attributes["data-i18n"] === attribute[1];
    return false;
}

class FakeElement {
    constructor(tag) {
        this.tag = tag || "div";
        this.className = "";
        this.attributes = {};
        this.dataset = {};
        this.listeners = {};
        this.children = [];
        this.parentNode = null;
        this.textContent = "";
        this.value = "";
        this.checked = false;
        this.disabled = false;
        this.isConnected = true;
        this._html = "";
        this._lazy = {};
    }

    setAttribute(name, value) {
        this.attributes[name] = String(value);
        if (name.startsWith("data-")) {
            const key = name.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase());
            this.dataset[key] = String(value);
        }
    }

    getAttribute(name) {
        return Object.prototype.hasOwnProperty.call(this.attributes, name)
            ? this.attributes[name]
            : null;
    }

    addEventListener(type, handler) {
        (this.listeners[type] = this.listeners[type] || []).push(handler);
    }

    emit(type, event) {
        const handlers = this.listeners[type] || [];
        return Promise.all(handlers.map((handler) => handler(event)));
    }

    appendChild(child) {
        child.parentNode = this;
        this.children.push(child);
        return child;
    }

    replaceChildren(...nodes) {
        this.children.forEach((child) => { child.parentNode = null; });
        this.children = [];
        nodes.forEach((node) => this.appendChild(node));
    }

    querySelector(selector) {
        const direct = this.children.find((child) => matchSelector(child, selector));
        if (direct) return direct;
        if (selector.startsWith(".")) {
            const key = selector.slice(1);
            if (!this._lazy[key]) {
                const child = new FakeElement(key === "goals-autotask-result-card" ? "div" : "p");
                child.className = key;
                this.appendChild(child);
                this._lazy[key] = child;
            }
            return this._lazy[key];
        }
        return null;
    }

    querySelectorAll() {
        return [];
    }

    closest(selector) {
        let node = this;
        while (node) {
            if (matchSelector(node, selector)) return node;
            node = node.parentNode;
        }
        return null;
    }

    set innerHTML(value) {
        this._html = String(value);
        if (this.tag === "select") {
            const options = [];
            const pattern = /<option value="([^"]*)"/g;
            let match = pattern.exec(this._html);
            while (match) {
                options.push(match[1]);
                match = pattern.exec(this._html);
            }
            this.options = options;
            const selected = /<option value="([^"]*)" selected/.exec(this._html);
            this.value = selected ? selected[1] : "";
        }
    }

    get innerHTML() {
        return this._html;
    }
}

function makeSelect(value) {
    const select = new FakeElement("select");
    select.options = value ? [value] : [];
    select.value = value || "";
    return select;
}

function makeHost() {
    const host = new FakeElement("div");
    host.id = "goals-autotask-wizard";

    function buildControls() {
        const form = new FakeElement("form");
        form.elements = {
            objective_id: makeSelect(),
            key_result_id: makeSelect(),
            description: new FakeElement("textarea"),
            interval_seconds: makeSelect("3600"),
            auto_check_in: Object.assign(new FakeElement("input"), { checked: false }),
        };
        form._button = Object.assign(new FakeElement("button"), { disabled: false });
        form._policyHint = Object.assign(new FakeElement("span"), { className: "goals-autotask-policy-hint" });
        form.querySelector = function (selector) {
            if (selector === "button[type=submit]") return this._button;
            if (selector === ".goals-autotask-policy-hint") return this._policyHint;
            return FakeElement.prototype.querySelector.call(this, selector);
        };
        return form;
    }

    Object.defineProperty(host, "innerHTML", {
        get() { return this._html; },
        set(value) {
            this._html = String(value);
            this._form = buildControls();
            this._form.parentNode = this;
            this._result = new FakeElement("div");
            this._result.className = "goals-autotask-result";
            this._result.parentNode = this;
            this._status = new FakeElement("div");
            this._status.className = "goals-autotask-status";
            this._status.parentNode = this;
            this.children = [this._form, this._status, this._result];
            this._lazy = {};
        },
    });

    host.querySelector = function (selector) {
        if (selector === "form") return this._form || null;
        if (selector === ".goals-autotask-result") return this._result || null;
        if (selector === ".goals-autotask-status") return this._status || null;
        return null;
    };

    return host;
}

function makeDraftCard() {
    const card = new FakeElement("div");
    card.setAttribute("data-state", "draft");
    return card;
}

function loadWizard(objectives) {
    const host = makeHost();
    const document = {
        readyState: "complete",
        getElementById(id) { return id === "goals-autotask-wizard" ? host : null; },
        createElement(tag) { return new FakeElement(tag); },
        addEventListener() {},
        querySelector() { return null; },
    };
    const window = {
        location: { search: "" },
        __gbAppParams__: {},
        GBChatGoals: { buildDraftCard: makeDraftCard },
        gbT(key, fallback, params) {
            let text = fallback === undefined ? key : String(fallback);
            Object.keys(params || {}).forEach((name) => {
                text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
            });
            return text;
        },
        addEventListener() {},
        setTimeout() { return 0; },
    };
    const sandbox = {
        window,
        document,
        fetch: null,
        console: { log() {}, debug() {}, warn() {}, error() {} },
        FormData: class FormData {
            constructor(form) { this.form = form; }
            get(name) {
                const field = this.form && this.form.elements[name];
                if (!field) return null;
                if (name === "auto_check_in") return field.checked ? "on" : null;
                return field.value || "";
            }
        },
        MutationObserver: class MutationObserver {
            observe() {}
            disconnect() {}
        },
        URLSearchParams,
        encodeURIComponent,
        decodeURIComponent,
    };
    vm.createContext(sandbox);
    ["01_state_utils.js", "15a_autotask_consent.js", "15_autotask_wizard.js"].forEach((file) => {
        vm.runInContext(fs.readFileSync(path.join(MODULES, file), "utf8"), sandbox, { filename: file });
    });
    const app = window.__gbGoals;
    app.state.objectives = objectives;
    app.render = null;
    // Re-run the wizard's boot render now that objectives exist.
    vm.runInContext(fs.readFileSync(path.join(MODULES, "15_autotask_wizard.js"), "utf8"), sandbox, {
        filename: "15_autotask_wizard-boot.js",
    });
    return { app, host, document, sandbox };
}

function respond(body) {
    return {
        ok: true,
        json: async () => ({ success: true, basic_program: "TALK \"ok\"", draft: {
            hash: "hash-" + body.key_result_id,
            description: body.description,
            objective: "Objective one",
            key_result: body.key_result_id,
        } }),
    };
}

async function flush() {
    for (let step = 0; step < 8; step += 1) await Promise.resolve();
}

async function main() {
    const objective = {
        id: "obj-1",
        title: "Objective one",
        key_results: [
            { id: "kr-1", title: "KR one" },
            { id: "kr-2", title: "KR two" },
        ],
    };
    const { app, host, sandbox } = loadWizard([objective]);
    const form = host.querySelector("form");
    const objectiveSelect = form.elements.objective_id;
    const krSelect = form.elements.key_result_id;

    const requests = [];
    const pending = [];
    let deferDrafts = false;
    global.fetch = window.fetch = async (url, options) => {
        if (url === "/api/autotask/compile") {
            return {
                ok: true,
                json: async () => ({ success: true, basic_program: "TALK \"compiled\"" }),
            };
        }
        const body = JSON.parse(options.body);
        requests.push(body);
        if (!deferDrafts) return respond(body);
        const response = respond(body);
        return new Promise((resolve) => pending.push(() => resolve(response)));
    };
    app.fetch = global.fetch;

    // The helpers agree that the target is the (objective, key result) pair.
    const kr1 = app.autotaskConsentTarget("obj-1", "kr-1");
    const kr2 = app.autotaskConsentTarget("obj-1", "kr-2");
    assert.strictEqual(kr1.key, "obj-1::kr-1");
    assert.notStrictEqual(kr1.key, kr2.key);
    assert(app.autotaskConsentMatches(kr1, kr1));
    assert(!app.autotaskConsentMatches(kr1, kr2));

    objectiveSelect.value = "obj-1";
    await objectiveSelect.emit("change");
    krSelect.value = "kr-1";
    await krSelect.emit("change");

    form.elements.description.value = "Review invoices for KR one";
    await form.listeners.submit[0]({ preventDefault() {}, currentTarget: form });
    assert.strictEqual(requests.length, 1);
    assert.strictEqual(requests[0].key_result_id, "kr-1");
    assert.strictEqual(app.autotaskStoredDraft("obj-1", "kr-1").hash, "hash-kr-1");

    const result = host.querySelector(".goals-autotask-result");
    assert.strictEqual(result.children.length, 1, "the kr-1 draft is mounted");
    const kr1Wrapper = result.children[0];
    assert.strictEqual(kr1Wrapper.getAttribute("data-target-objective"), "obj-1");
    assert.strictEqual(kr1Wrapper.getAttribute("data-target-kr"), "kr-1");

    // Selecting the sibling key result hides the kr-1 consent card.
    krSelect.value = "kr-2";
    await krSelect.emit("change");
    assert.strictEqual(result.children.length, 0, "kr-1 consent is not shown for kr-2");

    // A stale approval click for kr-1 is stopped before any card handler runs.
    const approve = new FakeElement("button");
    approve.setAttribute("data-i18n", "chat-autotask-draft-approve");
    kr1Wrapper.appendChild(approve);
    const stale = { target: approve, prevented: false, stopped: false };
    stale.preventDefault = () => { stale.prevented = true; };
    stale.stopPropagation = () => { stale.stopped = true; };
    await host.emit("click", stale);
    assert(stale.prevented, "the stale approval is prevented");
    assert(stale.stopped, "the stale approval never reaches the card");
    assert.strictEqual(
        kr1Wrapper.querySelector(".goals-autotask-consent-status").textContent,
        "The target changed. Generate a draft for this key result before approving.",
    );

    // Returning to kr-1 restores its own card, still bound to kr-1.
    krSelect.value = "kr-1";
    await krSelect.emit("change");
    assert.strictEqual(result.children.length, 1, "kr-1 card returns with kr-1");
    assert.strictEqual(result.children[0], kr1Wrapper);

    // A late draft for kr-2 cannot replace the kr-1 card on screen.
    deferDrafts = true;
    krSelect.value = "kr-2";
    await krSelect.emit("change");
    form.elements.description.value = "Review invoices for KR two";
    const lateSubmit = form.listeners.submit[0]({ preventDefault() {}, currentTarget: form });
    await flush();
    assert.strictEqual(pending.length, 1, "the kr-2 draft response is pending");
    krSelect.value = "kr-1";
    await krSelect.emit("change");
    pending[0]();
    await lateSubmit;
    assert.strictEqual(requests[1].key_result_id, "kr-2");
    assert.strictEqual(app.autotaskStoredDraft("obj-1", "kr-2").hash, "hash-kr-2");
    assert.strictEqual(result.children.length, 1, "the kr-1 card stays on screen");
    assert.strictEqual(result.children[0], kr1Wrapper);
    assert.strictEqual(
        kr1Wrapper.getAttribute("data-target-kr"),
        "kr-1",
        "the late kr-2 draft did not move the card",
    );
    assert(
        host.querySelector(".goals-autotask-status").textContent.includes("KR two"),
        "the user is told which key result now has a draft",
    );

    // Selecting kr-2 later shows its own card; a matching approval is allowed.
    krSelect.value = "kr-2";
    await krSelect.emit("change");
    assert.strictEqual(result.children.length, 1);
    const kr2Wrapper = result.children[0];
    assert.strictEqual(kr2Wrapper.getAttribute("data-target-kr"), "kr-2");
    const currentApprove = new FakeElement("button");
    currentApprove.setAttribute("data-i18n", "chat-autotask-draft-approve");
    kr2Wrapper.appendChild(currentApprove);
    const live = { target: currentApprove, prevented: false, stopped: false };
    live.preventDefault = () => { live.prevented = true; };
    live.stopPropagation = () => { live.stopped = true; };
    await host.emit("click", live);
    assert(!live.prevented && !live.stopped, "the matching kr-2 approval is not blocked");

    // Clearing the key result clears the consent and the stored target.
    krSelect.value = "";
    await krSelect.emit("change");
    assert.strictEqual(result.children.length, 0, "no key result means no consent");
    assert.strictEqual(app.autotaskConsentTarget("obj-1", ""), null);

    console.log("issue #3372 offline: PASS (consent bound to selected KR)");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
