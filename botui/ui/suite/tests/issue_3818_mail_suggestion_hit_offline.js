#!/usr/bin/env node
"use strict";

/*
 * #3818 — a mobile tap on a Mail address suggestion hit the composer beneath.
 * A modal <dialog> lives in the browser top layer, so a panel on <body> can
 * never paint or receive taps above it. This regression runs the shipped module
 * in a tiny DOM whose suggestion rows and compose body have overlapping rects,
 * then taps like a phone: (1) the panel is a dialog child with stacking,
 * pointer events and 44px rows; (2) tapping a suggestion selects it, keeps
 * every event of the tap on the list and never focuses the body; (3) an
 * outside tap dismisses; (4) Escape dismisses; (5) a click escaping after an
 * early hide is still swallowed.
 * Run: node botui/ui/suite/tests/issue_3818_mail_suggestion_hit_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/mail/modules/06_recipient_suggest.js";
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function El(tag, doc) {
    this.tagName = String(tag || "div").toUpperCase();
    this.ownerDocument = doc;
    this.id = "";
    this.className = "";
    this.name = "";
    this.value = "";
    this.dataset = {};
    this.attributes = {};
    this.children = [];
    this.parentNode = null;
    this._listeners = {};
    this._html = "";
    this._text = "";
    this.style = {};
    this._rect = { left: 0, top: 0, right: 0, bottom: 0 };
    this.classList = {
        toggle: (name, force) => {
            const has = this.className.split(/\s+/).indexOf(name) >= 0;
            if (force === undefined ? !has : force) this.className += " " + name;
            else this.className = this.className.split(/\s+/).filter((part) => part !== name).join(" ");
        },
    };
}
Object.defineProperty(El.prototype, "textContent", {
    get() { return this._text; },
    set(value) { this._text = String(value); this.children = []; },
});
Object.defineProperty(El.prototype, "innerHTML", {
    get() { return this._html; },
    set(value) {
        this._html = String(value);
        this.children = [];
        // Only the option rows matter to the module after innerHTML.
        this._html.split('<div class="recipient-suggestion"').slice(1).forEach((chunk) => {
            const index = /data-index="(\d+)"/.exec(chunk);
            const email = /data-email="([^"]*)"/.exec(chunk);
            const name = /data-name="([^"]*)"/.exec(chunk);
            const row = new El("div", this.ownerDocument);
            row.className = "recipient-suggestion";
            row.dataset.index = index ? index[1] : "0";
            row.setAttribute("data-email", email ? email[1] : "");
            row.setAttribute("data-name", name ? name[1] : "");
            row.parentNode = this;
            this.children.push(row);
        });
    },
});
El.prototype.setAttribute = function (key, value) {
    this.attributes[key] = String(value);
    if (key === "id") this.id = String(value);
    if (key === "class") this.className = String(value);
};
El.prototype.getAttribute = function (key) {
    return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
};
El.prototype.removeAttribute = function (key) { delete this.attributes[key]; };
El.prototype.appendChild = function (child) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    this.children.push(child);
    if (child.id && this.ownerDocument) this.ownerDocument._ids[child.id] = child;
    return child;
};
El.prototype.removeChild = function (child) {
    const index = this.children.indexOf(child);
    if (index >= 0) this.children.splice(index, 1);
    child.parentNode = null;
};
El.prototype.replaceChildren = function () {
    this.children.forEach((child) => { child.parentNode = null; });
    this.children = [];
};
El.prototype.contains = function (node) {
    if (node === this) return true;
    return this.children.some((child) => child.contains && child.contains(node));
};
El.prototype.addEventListener = function (type, handler, capture) {
    this._listeners[type] = this._listeners[type] || [];
    this._listeners[type].push({ handler, capture: !!capture });
};
El.prototype.removeEventListener = function (type, handler, capture) {
    this._listeners[type] = (this._listeners[type] || []).filter(
        (entry) => entry.handler !== handler || entry.capture !== !!capture
    );
};
El.prototype.getBoundingClientRect = function () { return this._rect; };
El.prototype.focus = function () {
    if (this.ownerDocument) this.ownerDocument.activeElement = this;
    this.focusCount = (this.focusCount || 0) + 1;
};
El.prototype.scrollIntoView = function () {};
El.prototype.querySelectorAll = function (selector) {
    if (selector !== ".recipient-suggestion") return [];
    const found = [];
    const walk = (node) => node.children.forEach((child) => {
        if (child.className === "recipient-suggestion") found.push(child);
        walk(child);
    });
    walk(this);
    return found;
};
function makeDocument() {
    const doc = {
        _ids: {},
        _listeners: {},
        activeElement: null,
        readyState: "complete",
        documentElement: { clientWidth: 390, clientHeight: 844 },
        body: null,
    };
    doc.createElement = (tag) => new El(tag, doc);
    doc.createTextNode = (text) => ({ nodeType: 3, textContent: String(text), parentNode: null, children: [] });
    doc.getElementById = (id) => doc._ids[id] || null;
    doc.addEventListener = (type, handler, capture) => {
        doc._listeners[type] = doc._listeners[type] || [];
        doc._listeners[type].push({ handler, capture: !!capture });
    };
    doc.removeEventListener = (type, handler, capture) => {
        doc._listeners[type] = (doc._listeners[type] || []).filter(
            (entry) => entry.handler !== handler || entry.capture !== !!capture
        );
    };
    doc.body = new El("body", doc);
    return doc;
}
function visible(node) {
    for (let current = node; current; current = current.parentNode) {
        if (current.style && current.style.display === "none") return false;
        if (current.hidden) return false;
    }
    return true;
}
function effectiveZ(node) {
    let z = 0;
    for (let current = node; current; current = current.parentNode) {
        const value = parseInt(current.style && current.style.zIndex, 10);
        if (!isNaN(value)) z = Math.max(z, value);
    }
    return z;
}
function depthOf(node) {
    let depth = 0;
    for (let current = node; current; current = current.parentNode) depth += 1;
    return depth;
}
function collect(node, out) {
    out.push(node);
    node.children.forEach((child) => collect(child, out));
}
function makeWorld() {
    const doc = makeDocument();
    const sandbox = {
        console,
        Promise,
        Date,
        Math,
        JSON,
        String,
        Object,
        Array,
        RegExp,
        document: doc,
        innerWidth: 390,
        innerHeight: 844,
        scrollX: 0,
        scrollY: 0,
        _timers: new Map(),
        _timerSeq: 0,
    };
    sandbox.setTimeout = (fn) => {
        sandbox._timerSeq += 1;
        sandbox._timers.set(sandbox._timerSeq, fn);
        return sandbox._timerSeq;
    };
    sandbox.clearTimeout = (id) => { sandbox._timers.delete(id); };
    sandbox.window = sandbox;
    sandbox.addEventListener = () => {};
    sandbox.gbT = (key, fallback) => (fallback == null ? key : fallback);
    sandbox.MailAccounts = [];
    sandbox.getSelectedMailAccountId = () => "";
    const selected = [];
    sandbox.GBRecipientChips = {
        addToken(input, email) {
            selected.push(email);
            input.value = input.value.replace(/[^,]*$/, "") + email + ", ";
        },
    };
    sandbox.mailFetch = () => Promise.resolve({
        ok: true,
        json: () => Promise.resolve([
            { email: "ana@x.com", name: "Ana Lima", source: "recent" },
            { email: "bia@y.com", name: "Bia Souza", source: "directory" },
        ]),
    });
    const modal = new El("dialog", doc);
    modal.id = "compose-modal";
    modal._rect = { left: 0, top: 0, right: 390, bottom: 844 };
    doc.body.appendChild(modal);
    doc._ids["compose-modal"] = modal;
    const composeBody = new El("div", doc);
    composeBody.id = "compose-body";
    composeBody.setAttribute("contenteditable", "true");
    composeBody._rect = { left: 0, top: 0, right: 390, bottom: 844 };
    composeBody.addEventListener("mousedown", () => composeBody.focus());
    composeBody.addEventListener("click", () => composeBody.focus());
    modal.appendChild(composeBody);
    doc._ids["compose-body"] = composeBody;
    const input = new El("input", doc);
    input.id = "compose-to";
    input.name = "to";
    input._rect = { left: 8, top: 56, right: 382, bottom: 100 };
    modal.appendChild(input);
    doc._ids["compose-to"] = input;
    input.focus();
    sandbox.document = doc;
    const context = vm.createContext(sandbox);
    vm.runInContext(read(MODULE), context, { filename: MODULE });
    return { doc, sandbox, modal, composeBody, input, selected, context };
}
function fire(doc, target, type, extra) {
    const event = Object.assign({
        type,
        target,
        defaultPrevented: false,
        _stop: false,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() { this._stop = true; },
        stopImmediatePropagation() { this._stop = true; this._immediate = true; },
    }, extra || {});
    const invoke = (node, capture) => {
        (node._listeners[type] || []).forEach((entry) => {
            if (entry.capture !== capture || event._immediate) return;
            entry.handler(event);
        });
    };
    invoke(doc, true);
    if (!event._stop) {
        for (let node = target; node && !event._stop; node = node.parentNode) invoke(node, false);
    }
    return event;
}
function hitTest(doc, x, y) {
    const nodes = [];
    collect(doc.body, nodes);
    let best = null;
    let bestZ = -Infinity;
    let bestDepth = -1;
    nodes.forEach((node) => {
        if (!node.getBoundingClientRect || !visible(node)) return;
        const rect = node.getBoundingClientRect();
        if (x < rect.left || x > rect.right || y < rect.top || y > rect.bottom) return;
        const z = effectiveZ(node);
        const depth = depthOf(node);
        if (z > bestZ || (z === bestZ && depth > bestDepth)) {
            best = node;
            bestZ = z;
            bestDepth = depth;
        }
    });
    return best;
}
function tap(doc, x, y) {
    const seen = [];
    ["pointerdown", "mousedown", "pointerup", "mouseup", "click"].forEach((type) => {
        const target = hitTest(doc, x, y);
        seen.push({ type, target });
        fire(doc, target, type, { clientX: x, clientY: y });
    });
    return seen;
}
async function tick(rounds) {
    let promise = Promise.resolve();
    for (let i = 0; i < (rounds || 5); i += 1) promise = promise.then(() => {});
    await promise;
}
function flushTimers(sandbox) {
    for (let round = 0; round < 10; round += 1) {
        const pending = Array.from(sandbox._timers.values());
        sandbox._timers.clear();
        if (!pending.length) return;
        pending.forEach((fn) => fn());
    }
}

function suggestionRows(world) {
    const panel = world.doc.getElementById("compose-recipient-suggestions");
    const rows = panel.querySelectorAll(".recipient-suggestion");
    const left = parseFloat(panel.style.left);
    const top = parseFloat(panel.style.top);
    const width = parseFloat(panel.style.minWidth);
    panel._rect = { left, top, right: left + width, bottom: top + rows.length * 44 + 8 };
    rows.forEach((row, index) => {
        row._rect = {
            left: left + 4,
            top: top + 4 + index * 44,
            right: left + width - 4,
            bottom: top + 4 + (index + 1) * 44,
        };
    });
    return { panel, rows };
}

async function openSuggestions(world) {
    world.input.focus();
    world.input.value = "an";
    fire(world.doc, world.input, "input");
    flushTimers(world.sandbox);
    await tick(8);
    return suggestionRows(world);
}

function closePanel(world) {
    world.context.GBMailRecipientSuggest.close(world.input);
}

async function main() {
    const source = read(MODULE);
    assert(source.includes('document.getElementById("compose-modal")'),
        "the panel host is the composer dialog, not <body>");
    assert(source.includes('panel.style.zIndex = "2147483000"'),
        "the panel declares its own stacking z-index");
    assert(source.includes('panel.style.isolation = "isolate"'),
        "the panel creates a stacking context");
    assert(source.includes('panel.style.pointerEvents = "auto"'),
        "the list itself receives pointer events");
    assert(source.includes('node.style.minHeight = "44px"'),
        "suggestion rows are 44px touch targets");
    assert(source.includes('document.addEventListener("pointerdown", onOutsidePress, true)'),
        "an outside pointer press dismisses the list");
    assert(source.includes("deferClose(input)") && source.includes("swallowNextClick()"),
        "selection keeps the row under the tap and swallows the click");
    console.log("[PASS] source contract: dialog host, stacking context, 44px rows, dismiss paths");

    const world = makeWorld();
    const opened = await openSuggestions(world);
    assert.strictEqual(opened.rows.length, 2, "two suggestions are rendered");
    assert.strictEqual(opened.panel.parentNode, world.modal, "the list lives inside the modal dialog");
    assert.strictEqual(opened.panel.style.position, "fixed", "the list is positioned against the viewport");
    assert(Number(opened.panel.style.zIndex) > 1000, "the list paints above normal composer layers");
    assert.strictEqual(opened.panel.style.isolation, "isolate", "the list owns a stacking context");
    assert.strictEqual(opened.panel.style.pointerEvents, "auto", "the list receives the tap");
    opened.rows.forEach((row) => {
        assert.strictEqual(row.style.minHeight, "44px", "each row is a 44px touch target");
        assert.strictEqual(row.style.pointerEvents, "auto", "each row receives the tap");
    });
    assert.strictEqual(world.input.getAttribute("aria-expanded"), "true", "the combobox is expanded");
    console.log("[PASS] rendered list: dialog child, stacking context, pointer events, 44px rows");

    const row = opened.rows[0];
    const point = {
        x: (row._rect.left + row._rect.right) / 2,
        y: (row._rect.top + row._rect.bottom) / 2,
    };
    const bodyRect = world.composeBody.getBoundingClientRect();
    assert(point.x >= bodyRect.left && point.x <= bodyRect.right &&
        point.y >= bodyRect.top && point.y <= bodyRect.bottom,
        "the tap point is inside the overlapping compose body");
    assert.strictEqual(hitTest(world.doc, point.x, point.y), row,
        "the topmost element under the finger is the suggestion row, not the body");

    const bodyFocusBefore = world.composeBody.focusCount || 0;
    const tapEvents = tap(world.doc, point.x, point.y);
    tapEvents.forEach((entry) => {
        assert(entry.target === row || opened.panel.contains(entry.target),
            `the ${entry.type} of the tap stayed on the suggestion list`);
    });
    assert.strictEqual(world.selected.length, 1, "the tapped suggestion was selected once");
    assert.strictEqual(world.selected[0], "ana@x.com", "the right address was selected");
    assert.strictEqual(world.composeBody.focusCount || 0, bodyFocusBefore,
        "the compose body beneath was never focused");
    assert.strictEqual(world.doc.activeElement, world.input, "focus returned to the recipient field");

    flushTimers(world.sandbox);
    assert.strictEqual(world.doc.getElementById("compose-recipient-suggestions").style.display, "none",
        "the list dismisses after the selection tap");
    assert.strictEqual(world.input.getAttribute("aria-expanded"), "false", "the combobox collapses");
    console.log("[PASS] tap on a suggestion: selects it, list only, compose body never focused");

    const reopened = await openSuggestions(world);
    assert.strictEqual(reopened.rows.length, 2, "the list can be opened again");
    const outsideY = reopened.panel._rect.bottom + 60;
    assert(outsideY < 844, "the outside tap point is inside the viewport");
    assert.strictEqual(hitTest(world.doc, 200, outsideY), world.composeBody,
        "the outside point overlaps only the compose body");
    tap(world.doc, 200, outsideY);
    assert.strictEqual(world.doc.getElementById("compose-recipient-suggestions").style.display, "none",
        "a tap outside dismisses the list");
    assert.strictEqual(world.input.getAttribute("aria-expanded"), "false",
        "the combobox collapses on an outside tap");
    assert.strictEqual(world.selected.length, 1, "an outside tap selects nothing");
    console.log("[PASS] outside tap dismisses the list and selects nothing");

    const third = await openSuggestions(world);
    assert.strictEqual(third.rows.length, 2, "the list opens for the Escape case");
    fire(world.doc, world.input, "keydown", { key: "Escape" });
    assert.strictEqual(world.doc.getElementById("compose-recipient-suggestions").style.display, "none",
        "Escape dismisses the list");
    assert.strictEqual(world.input.getAttribute("aria-expanded"), "false", "Escape collapses the combobox");
    console.log("[PASS] Escape dismisses the list");

    const fourth = await openSuggestions(world);
    const guardPoint = {
        x: (fourth.rows[0]._rect.left + fourth.rows[0]._rect.right) / 2,
        y: (fourth.rows[0]._rect.top + fourth.rows[0]._rect.bottom) / 2,
    };
    fire(world.doc, hitTest(world.doc, guardPoint.x, guardPoint.y), "pointerdown",
        { clientX: guardPoint.x, clientY: guardPoint.y });
    closePanel(world);
    const guardFocusBefore = world.composeBody.focusCount || 0;
    const stray = hitTest(world.doc, guardPoint.x, guardPoint.y);
    assert.strictEqual(stray, world.composeBody, "the stray click now hits the body underneath");
    fire(world.doc, stray, "click", { clientX: guardPoint.x, clientY: guardPoint.y });
    assert.strictEqual(world.composeBody.focusCount || 0, guardFocusBefore,
        "the post-selection click is swallowed instead of reaching the body");
    console.log("[PASS] a click escaping after an early hide is swallowed");

    console.log("issue #3818 offline: PASS (mobile suggestion tap stays above the composer)");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
