#!/usr/bin/env node
"use strict";

/*
 * #3818 — a phone tap on a Mail address suggestion hit the composer beneath.
 *
 * A modal <dialog> lives in the browser top layer, so a suggestion panel on
 * <body> can never paint above it or receive its tap. This regression runs the
 * shipped module in a tiny DOM at both phone sizes named by the issue
 * (320x568 and 390x844), using the reported geometry (the option starts at
 * x=26, y=250 and the centre hit used to be #compose-recipient-status). The
 * point where the list overlaps the composer must resolve to the row, select
 * one address, leave the composer unfocused and then close the list.
 *
 * Run: node botui/ui/suite/tests/issue_3818_mail_suggestion_hit_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/mail/modules/06_recipient_suggest.js";
const CSS = "botui/ui/suite/mail/mail/09_recipients.css";
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function El(tag, doc) {
    this.tagName = String(tag || "div").toUpperCase();
    this.nodeType = 1;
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

function makeDocument(width, height) {
    const doc = {
        _ids: {},
        _listeners: {},
        activeElement: null,
        readyState: "complete",
        documentElement: { clientWidth: width, clientHeight: height },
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
        // Later paint (higher z, then deeper in the same stacking context)
        // owns the hit point, as the browser resolves it.
        if (z > bestZ || (z === bestZ && depth > bestDepth)) {
            best = node;
            bestZ = z;
            bestDepth = depth;
        }
    });
    return best;
}

function makeWorld(width, height) {
    const doc = makeDocument(width, height);
    const sandbox = {
        console, Promise, Date, Math, JSON, String, Object, Array, RegExp,
        document: doc, innerWidth: width, innerHeight: height,
        scrollX: 0, scrollY: 0, _timers: new Map(), _timerSeq: 0,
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

    const dialog = new El("dialog", doc);
    dialog.id = "compose-modal";
    dialog._rect = { left: 8, top: 8, right: width - 8, bottom: height - 8 };
    doc.body.appendChild(dialog);
    doc._ids["compose-modal"] = dialog;

    const field = new El("div", doc);
    field.className = "recipient-field";
    field._rect = { left: 16, top: 186, right: width - 16, bottom: 246 };
    dialog.appendChild(field);

    const input = new El("input", doc);
    input.id = "compose-to";
    input.name = "to";
    input._rect = { left: 26, top: 194, right: 26 + (width - 47), bottom: 242 };
    field.appendChild(input);
    doc._ids["compose-to"] = input;

    // The control the reported centre hit test resolved to before the fix.
    const status = new El("div", doc);
    status.id = "compose-recipient-status";
    status.className = "recipient-status";
    status._rect = { left: 8, top: 250, right: width - 8, bottom: 298 };
    status.addEventListener("mousedown", () => status.focus());
    status.addEventListener("click", () => status.focus());
    dialog.appendChild(status);
    doc._ids["compose-recipient-status"] = status;

    const composeBody = new El("div", doc);
    composeBody.id = "compose-body";
    composeBody.setAttribute("contenteditable", "true");
    composeBody._rect = { left: 8, top: 150, right: width - 8, bottom: height - 8 };
    composeBody.addEventListener("mousedown", () => composeBody.focus());
    composeBody.addEventListener("click", () => composeBody.focus());
    dialog.appendChild(composeBody);
    doc._ids["compose-body"] = composeBody;

    input.focus();
    const context = vm.createContext(sandbox);
    vm.runInContext(read(MODULE), context, { filename: MODULE });
    return { doc, sandbox, dialog, field, input, status, composeBody, selected, context, width, height };
}

function fire(doc, target, type, extra) {
    const event = Object.assign({
        type, target, defaultPrevented: false, _stop: false,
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
function panelDisplay(world) {
    return world.doc.getElementById("compose-recipient-suggestions").style.display;
}

async function runViewport(width, height) {
    const world = makeWorld(width, height);
    const opened = await openSuggestions(world);
    assert.strictEqual(opened.rows.length, 2, `${width}px: two suggestions render`);
    assert.strictEqual(opened.panel.parentNode, world.dialog,
        `${width}px: the list belongs to the composer dialog`);
    assert(opened.panel.style.zIndex && Number(opened.panel.style.zIndex) > 1000,
        `${width}px: the list declares its own stacking order`);
    assert.strictEqual(opened.panel.style.pointerEvents, "auto",
        `${width}px: the list receives pointer events`);

    const frame = world.dialog.getBoundingClientRect();
    const panelRect = opened.panel.getBoundingClientRect();
    assert(panelRect.left >= frame.left && panelRect.right <= frame.right,
        `${width}px: the list is clamped inside the composer frame`);
    assert(opened.rows[0]._rect.top >= 250 && opened.rows[0]._rect.left >= 26,
        `${width}px: the row keeps the reported phone geometry`);
    assert.strictEqual(world.input.getAttribute("aria-expanded"), "true",
        `${width}px: the combobox is expanded`);

    const row = opened.rows[0];
    const point = {
        x: (row._rect.left + row._rect.right) / 2,
        y: (row._rect.top + row._rect.bottom) / 2,
    };
    assert(point.x >= world.status._rect.left && point.x <= world.status._rect.right &&
        point.y >= world.status._rect.top && point.y <= world.status._rect.bottom,
        `${width}px: the tap point overlaps the composer status control`);
    assert.strictEqual(hitTest(world.doc, point.x, point.y), row,
        `${width}px: the overlapping hit test resolves to the suggestion row`);
    assert.notStrictEqual(hitTest(world.doc, point.x, point.y), world.status,
        `${width}px: the hit is not #compose-recipient-status`);

    const bodyFocus = world.composeBody.focusCount || 0;
    const statusFocus = world.status.focusCount || 0;
    const events = tap(world.doc, point.x, point.y);
    events.forEach((entry) => {
        assert(entry.target === row || opened.panel.contains(entry.target),
            `${width}px: the ${entry.type} of the tap stayed on the list`);
    });
    assert.strictEqual(world.selected.length, 1, `${width}px: one address is selected`);
    assert.strictEqual(world.selected[0], "ana@x.com", `${width}px: the tapped address wins`);
    assert.strictEqual(world.composeBody.focusCount || 0, bodyFocus,
        `${width}px: the composer body beneath is never focused`);
    assert.strictEqual(world.status.focusCount || 0, statusFocus,
        `${width}px: the status control beneath is never focused`);
    assert.strictEqual(world.doc.activeElement, world.input,
        `${width}px: focus returns to the recipient field`);

    flushTimers(world.sandbox);
    assert.strictEqual(panelDisplay(world), "none", `${width}px: the list closes after selection`);
    assert.strictEqual(world.input.getAttribute("aria-expanded"), "false",
        `${width}px: the combobox collapses after selection`);
    return world;
}

async function main() {
    const css = read(CSS);
    const rule = /\.recipient-suggestion\s*\{([^}]*)\}/.exec(css);
    assert(rule && /min-block-size:\s*44px/.test(rule[1]), "rows are 44px in the shipped CSS");
    const moduleSource = read(MODULE);
    assert(moduleSource.includes("ownerDialog(input)"),
        "the panel host is resolved from the field's own dialog, not <body>");

    await runViewport(320, 568);
    console.log("[PASS] 320x568: row wins the overlapping hit test, selects once, closes");
    await runViewport(390, 844);
    console.log("[PASS] 390x844: row wins the overlapping hit test, selects once, closes");
    await runViewport(360, 640);
    console.log("[PASS] 360x640: same contract between the two phone sizes");

    const world = await runViewport(390, 844);
    const reopened = await openSuggestions(world);
    const outsideY = reopened.panel._rect.bottom + 40;
    assert(outsideY < world.height, "the outside point is inside the viewport");
    tap(world.doc, world.width / 2, outsideY);
    assert.strictEqual(panelDisplay(world), "none", "an outside tap dismisses the list");
    assert.strictEqual(world.selected.length, 1, "an outside tap selects nothing");

    const escape = await openSuggestions(world);
    assert.strictEqual(escape.rows.length, 2, "the list reopens for the Escape case");
    fire(world.doc, world.input, "keydown", { key: "Escape" });
    assert.strictEqual(panelDisplay(world), "none", "Escape closes the list");
    console.log("[PASS] outside tap dismisses; Escape closes first");

    console.log("issue #3818 offline: PASS (suggestion tap stays above the composer)");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
