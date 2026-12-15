"use strict";

/*
 * Phone composer world for the #3818 suggestion hit-test regression.
 *
 * The composer is a native modal <dialog> in the top layer. This world models
 * the reported phone layout (To, status, Cc, subject, message body), a
 * deferred suggestion API so a response can arrive late, and a visual viewport
 * that can shrink like an on-screen keyboard. Hit testing resolves against
 * layout boxes with the same rules the browser uses: stacking order first,
 * then document depth, with a scroll container clipping its rows.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/mail/modules/06_recipient_suggest.js";
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

const ROW = 44;
const PAD = 4;
const DATA = {
    to: [
        { email: "ana@x.com", name: "Ana Lima", source: "recent" },
        { email: "bia@y.com", name: "Bia Souza", source: "directory" },
    ],
    cc: [{ email: "carla@z.com", name: "Carla Dias", source: "xrm" }],
    ten: Array.from({ length: 10 }, (_, index) => ({
        email: "person" + index + "@x.com",
        name: "Person " + index,
        source: "directory",
    })),
};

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
function clippedOut(node, x, y) {
    // overflow:auto clips the rows scrolled past max-height; they cannot take a tap.
    for (let current = node.parentNode; current; current = current.parentNode) {
        if (!current._clip) continue;
        const rect = current.getBoundingClientRect();
        if (x < rect.left || x > rect.right || y < rect.top || y > rect.bottom) return true;
    }
    return false;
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
        if (!node.getBoundingClientRect || !visible(node) || clippedOut(node, x, y)) return;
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
    const dialog = new El("dialog", doc);
    dialog.id = "compose-modal";
    doc.body.appendChild(dialog);

    const toField = new El("div", doc);
    toField.className = "recipient-field";
    dialog.appendChild(toField);
    const to = new El("input", doc);
    to.id = "compose-to";
    to.name = "to";
    toField.appendChild(to);

    // The control the reported centre hit test resolved to before the fix.
    const status = new El("div", doc);
    status.id = "compose-recipient-status";
    status.className = "recipient-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.addEventListener("mousedown", () => status.focus());
    status.addEventListener("click", () => status.focus());
    dialog.appendChild(status);

    const ccField = new El("div", doc);
    ccField.className = "recipient-field cc-bcc";
    dialog.appendChild(ccField);
    const cc = new El("input", doc);
    cc.id = "compose-cc";
    cc.name = "cc";
    ccField.appendChild(cc);

    const bccField = new El("div", doc);
    bccField.className = "recipient-field cc-bcc";
    dialog.appendChild(bccField);
    const bcc = new El("input", doc);
    bcc.id = "compose-bcc";
    bcc.name = "bcc";
    bccField.appendChild(bcc);

    // Sits under the Cc list and must never win a tap on one of its rows.
    const subject = new El("input", doc);
    subject.id = "compose-subject";
    subject.name = "subject";
    subject.addEventListener("mousedown", () => subject.focus());
    subject.addEventListener("click", () => subject.focus());
    dialog.appendChild(subject);

    const body = new El("div", doc);
    body.id = "compose-body";
    body.setAttribute("contenteditable", "true");
    body.addEventListener("mousedown", () => body.focus());
    body.addEventListener("click", () => body.focus());
    dialog.appendChild(body);

    const selected = [];
    const requests = [];
    const visualViewport = {
        width,
        height,
        offsetLeft: 0,
        offsetTop: 0,
        _listeners: {},
        addEventListener(type, handler) {
            this._listeners[type] = this._listeners[type] || [];
            this._listeners[type].push(handler);
        },
        fire(type) {
            (this._listeners[type] || []).slice().forEach((handler) => handler({ type }));
        },
    };
    const sandbox = {
        console, Promise, Date, Math, JSON, String, Object, Array, RegExp,
        document: doc, innerWidth: width, innerHeight: height,
        scrollX: 0, scrollY: 0, _timers: new Map(), _timerSeq: 0, _win: {},
        visualViewport,
    };
    sandbox.setTimeout = (fn) => {
        sandbox._timerSeq += 1;
        sandbox._timers.set(sandbox._timerSeq, fn);
        return sandbox._timerSeq;
    };
    sandbox.clearTimeout = (id) => { sandbox._timers.delete(id); };
    sandbox.window = sandbox;
    sandbox.addEventListener = (type, handler, capture) => {
        sandbox._win[type] = sandbox._win[type] || [];
        sandbox._win[type].push({ handler, capture: !!capture });
    };
    sandbox.removeEventListener = (type, handler) => {
        sandbox._win[type] = (sandbox._win[type] || []).filter((entry) => entry.handler !== handler);
    };
    sandbox.fireWindow = (type) => {
        (sandbox._win[type] || []).slice().forEach((entry) => entry.handler({ type, preventDefault() {} }));
    };
    sandbox.gbT = (key, fallback) => (fallback == null ? key : fallback);
    sandbox.MailAccounts = [];
    sandbox.getSelectedMailAccountId = () => "";
    // Mirrors 06b_recipient_chips.addToken: one chip, the query cleared and a
    // polite announcement in the status region.
    sandbox.GBRecipientChips = {
        pendingToken: (input) => String(input.value || "").trim(),
        addToken(input, email) {
            selected.push({ field: input.name === "cc" ? "cc" : "to", email });
            input.value = "";
            status.textContent = selected.length + " recipients selected";
        },
    };
    // Answers are handed out by the test so a whole response can arrive late.
    sandbox.mailFetch = (url) => new Promise((resolve) => {
        requests.push({
            url,
            resolve: (data) => resolve({ ok: true, json: () => Promise.resolve(data) }),
        });
    });

    to.focus();
    const world = {
        doc, sandbox, dialog, toField, to, status, ccField, cc, bcc, subject, body,
        selected, requests, visualViewport, context: null, width, height,
    };
    layout(world);
    world.context = vm.createContext(sandbox);
    vm.runInContext(read(MODULE), world.context, { filename: MODULE });
    return world;
}

function layout(world) {
    const w = world.width;
    const h = world.height;
    world.dialog._rect = { left: 8, top: 8, right: w - 8, bottom: h - 8 };
    world.toField._rect = { left: 16, top: 186, right: w - 16, bottom: 246 };
    world.to._rect = { left: 26, top: 194, right: 26 + (w - 47), bottom: 242 };
    world.status._rect = { left: 8, top: 250, right: w - 8, bottom: 298 };
    world.ccField._rect = { left: 16, top: 302, right: w - 16, bottom: 362 };
    world.cc._rect = { left: 26, top: 310, right: 26 + (w - 47), bottom: 358 };
    world.subject._rect = { left: 26, top: 366, right: 26 + (w - 47), bottom: 410 };
    world.body._rect = { left: 8, top: 150, right: w - 8, bottom: h - 8 };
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
function centre(rect) {
    return { x: (rect.left + rect.right) / 2, y: (rect.top + rect.bottom) / 2 };
}

// Reads the inline geometry the module writes and models the CSS box: padding,
// 44px rows, max-height clipping with overflow:auto.
function measure(world) {
    const panel = world.doc.getElementById("compose-recipient-suggestions");
    const rows = panel.querySelectorAll(".recipient-suggestion");
    const left = parseFloat(panel.style.left);
    const top = parseFloat(panel.style.top);
    const width = Math.min(parseFloat(panel.style.minWidth), parseFloat(panel.style.maxWidth));
    const maxHeight = parseFloat(panel.style.maxHeight);
    const content = PAD * 2 + rows.length * ROW;
    panel._clip = true;
    panel._rect = { left, top, right: left + width, bottom: top + Math.min(content, maxHeight) };
    rows.forEach((row, index) => {
        row._rect = {
            left: left + PAD,
            top: top + PAD + index * ROW,
            right: left + width - PAD,
            bottom: top + PAD + (index + 1) * ROW,
        };
    });
    return { panel, rows, maxHeight, width };
}
function type(world, input, value) {
    input.focus();
    input.value = value;
    fire(world.doc, input, "input");
    flushTimers(world.sandbox);
}
async function answer(world, data) {
    assert(world.requests.length, "a suggestion request reached the API");
    const request = world.requests.shift();
    request.resolve(data);
    await tick(6);
    const measured = measure(world);
    measured.url = request.url;
    return measured;
}
function panelDisplay(world) {
    return world.doc.getElementById("compose-recipient-suggestions").style.display;
}

module.exports = {
    DATA, ROW, PAD, makeWorld, layout, measure, type, answer, tick, flushTimers,
    centre, hitTest, panelDisplay, fire, tap,
};
