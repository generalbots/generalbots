"use strict";

/*
 * Tiny top-layer DOM for the #3830 hit-test regression.
 *
 * The composer is a native modal <dialog>. The browser makes every sibling
 * outside that dialog inert and paints the dialog above them, whatever their
 * z-index. This world models exactly that: only the open modal's subtree can
 * win `elementFromPoint` or receive focus. It runs the shipped insert modules
 * unchanged and gives them the geometry of the reported phone widths.
 */
const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/mail/modules/02e_insert_dialog.js";
const FORM = "botui/ui/suite/mail/modules/02f_insert_dialog_form.js";
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function El(tag, doc) {
    this.tagName = String(tag || "div").toUpperCase();
    this.nodeType = 1;
    this.ownerDocument = doc;
    this.id = "";
    this.className = "";
    this.name = "";
    this.value = "";
    this.type = "";
    this.required = false;
    this.hidden = false;
    this.disabled = false;
    this.dataset = {};
    this.attributes = {};
    this.children = [];
    this.parentNode = null;
    this._listeners = {};
    this._text = "";
    this.style = {};
    this._rect = null;
    this._z = 0;
    this.focusCount = 0;
}
Object.defineProperty(El.prototype, "textContent", {
    get() { return this._text; },
    set(value) { this._text = String(value); this.children = []; },
});
El.prototype.setAttribute = function (key, value) {
    this.attributes[key] = String(value);
    if (key === "id") this.id = String(value);
    if (key === "class") this.className = String(value);
};
El.prototype.getAttribute = function (key) {
    return Object.prototype.hasOwnProperty.call(this.attributes, key)
        ? this.attributes[key] : null;
};
El.prototype.removeAttribute = function (key) { delete this.attributes[key]; };
El.prototype.appendChild = function (child) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    this.children.push(child);
    this.ownerDocument._register(child);
    return child;
};
El.prototype.removeChild = function (child) {
    const index = this.children.indexOf(child);
    if (index >= 0) this.children.splice(index, 1);
    child.parentNode = null;
};
El.prototype.contains = function (node) {
    if (node === this) return true;
    return this.children.some((child) => child.contains && child.contains(node));
};
El.prototype.addEventListener = function (type, handler, capture) {
    this._listeners[type] = this._listeners[type] || [];
    this._listeners[type].push({ handler, capture: !!capture });
};
El.prototype.focus = function () {
    const doc = this.ownerDocument;
    if (doc._modal && !doc._modal.contains(this)) {
        this.focusDenied = (this.focusDenied || 0) + 1;
        return;
    }
    this.focusCount += 1;
    doc.activeElement = this;
};
El.prototype.select = function () { this.selected = true; };
El.prototype.click = function () {
    dispatch(this.ownerDocument, this, tapEvent("click", this));
};
El.prototype.getBoundingClientRect = function () {
    return this._rect || { left: 0, top: 0, right: 0, bottom: 0 };
};

function makeDocument(width, height) {
    const doc = {
        _ids: {},
        _listeners: {},
        activeElement: null,
        readyState: "complete",
        body: null,
        head: null,
        documentElement: { clientWidth: width, clientHeight: height },
        innerWidth: width,
        innerHeight: height,
    };
    doc._register = function register(node) {
        if (node.id) doc._ids[node.id] = node;
        node.children.forEach(register);
    };
    doc.createElement = (tag) => new El(tag, doc);
    doc.getElementById = (id) => doc._ids[id] || null;
    doc.contains = (node) => !!node;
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
    doc.head = new El("head", doc);
    return doc;
}

function visible(node) {
    for (let current = node; current; current = current.parentNode) {
        if (current.hidden) return false;
        if (current.style && current.style.display === "none") return false;
    }
    return true;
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
function effectiveZ(node) {
    let z = 0;
    for (let current = node; current; current = current.parentNode) {
        const value = parseInt(current._z, 10);
        if (!isNaN(value)) z = Math.max(z, value);
    }
    return z;
}
function hitTest(doc, x, y) {
    const nodes = [];
    collect(doc.body, nodes);
    let best = null;
    let bestZ = -Infinity;
    let bestDepth = -1;
    nodes.forEach((node) => {
        if (!node._rect || !visible(node)) return;
        if (doc._modal && !doc._modal.contains(node)) return;
        const rect = node._rect;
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
function centre(node) {
    const rect = node._rect;
    return { x: (rect.left + rect.right) / 2, y: (rect.top + rect.bottom) / 2 };
}
function byClass(root, name) {
    if (!root) return null;
    if ((" " + root.className + " ").indexOf(" " + name + " ") >= 0) return root;
    for (const child of root.children) {
        const found = byClass(child, name);
        if (found) return found;
    }
    return null;
}
function tapEvent(type, target) {
    return {
        type, target, clientX: 0, clientY: 0, defaultPrevented: false, _stop: false,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() { this._stop = true; },
        stopImmediatePropagation() { this._stop = true; this._immediate = true; },
    };
}
function dispatch(doc, target, event, extra) {
    Object.assign(event, extra || {});
    const invoke = (node, capture) => {
        (node._listeners[event.type] || []).forEach((entry) => {
            if (entry.capture !== capture || event._immediate) return;
            entry.handler(event);
        });
    };
    invoke(doc, true);
    if (!event._stop) {
        for (let node = target; node && !event._stop; node = node.parentNode) {
            invoke(node, false);
        }
    }
    return event;
}
function tap(doc, x, y) {
    const seen = [];
    ["pointerdown", "mousedown", "pointerup", "mouseup", "click"].forEach((type) => {
        const target = hitTest(doc, x, y);
        seen.push({ type, target });
        dispatch(doc, target, tapEvent(type, target), { clientX: x, clientY: y });
    });
    return seen;
}

function FakeRange(host, collapsed) {
    this.host = host || null;
    this.collapsed = collapsed !== false;
    this.commonAncestorContainer = host || null;
    this.startContainer = host || null;
    this._after = null;
}
FakeRange.prototype.cloneRange = function () {
    const copy = new FakeRange(this.host, this.collapsed);
    copy._after = this._after;
    return copy;
};
FakeRange.prototype.toString = function () { return ""; };
FakeRange.prototype.selectNodeContents = function (host) {
    this.host = host;
    this.commonAncestorContainer = host;
    this.startContainer = host;
    this.collapsed = false;
};
FakeRange.prototype.collapse = function () { this.collapsed = true; };
FakeRange.prototype.setStartAfter = function (node) {
    this.host = node.parentNode || this.host;
    this.commonAncestorContainer = this.host;
    this.startContainer = this.host;
    this._after = node;
    this.collapsed = true;
};
FakeRange.prototype.insertNode = function (node) {
    if (this.host) this.host.appendChild(node);
};
FakeRange.prototype.surroundContents = function (node) {
    if (!this.host) return;
    const children = this.host.children.slice();
    this.host.children = [];
    children.forEach((child) => node.appendChild(child));
    this.host.appendChild(node);
};
FakeRange.prototype.extractContents = function () {
    const host = this.host;
    const children = host ? host.children.slice() : [];
    if (host) host.children = [];
    return { children, appendChild(child) { this.children.push(child); } };
};

function makeWorld(width, height, kind) {
    const doc = makeDocument(width, height);
    const state = { nativePrompt: 0, gbPrompt: 0, modalClose: 0 };
    const sandbox = {
        console, Promise, Date, Math, JSON, String, Object, Array, RegExp, URL,
        document: doc, innerWidth: width, innerHeight: height,
        scrollX: 0, scrollY: 0,
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = () => {};
    sandbox.gbT = (key, fallback) => (fallback == null ? key : fallback);
    sandbox.prompt = function () { state.nativePrompt += 1; return null; };
    sandbox.GBModal = {
        prompt: function () { state.gbPrompt += 1; return "https://example.com/behind"; },
    };
    sandbox.Event = function (type) { this.type = type; };

    const modal = new El("dialog", doc);
    modal.id = "compose-modal";
    // At <=768px the composer is width:100vw-16 and at most 40rem tall.
    const dialogHeight = Math.min(640, height - 16);
    modal._rect = {
        left: 8,
        top: (height - dialogHeight) / 2,
        right: width - 8,
        bottom: (height - dialogHeight) / 2 + dialogHeight,
    };
    doc.body.appendChild(modal);
    doc._modal = modal;
    modal.close = function () { state.modalClose += 1; };

    const content = new El("div", doc);
    content.className = "modal-content";
    modal.appendChild(content);
    const composeBody = new El("div", doc);
    composeBody.id = "compose-body";
    composeBody.className = "compose-body";
    composeBody.setAttribute("contenteditable", "true");
    composeBody._rect = {
        left: modal._rect.left + 12,
        top: modal._rect.top + 150,
        right: modal._rect.right - 12,
        bottom: modal._rect.bottom - 60,
    };
    composeBody.addEventListener("mousedown", () => composeBody.focus());
    composeBody.addEventListener("click", () => composeBody.focus());
    content.appendChild(composeBody);

    doc.activeElement = composeBody;
    const selection = {
        rangeCount: 1,
        getRangeAt() { return new FakeRange(composeBody, true); },
        removeAllRanges() {},
        addRange() {},
    };
    doc.getSelection = () => selection;
    doc.createRange = () => new FakeRange(null, true);
    sandbox.getSelection = doc.getSelection;

    const context = vm.createContext(sandbox);
    vm.runInContext(read(FORM), context, { filename: FORM });
    vm.runInContext(read(MODULE), context, { filename: MODULE });
    const api = sandbox.GBMailInsertDialog;
    assert(api && typeof api.open === "function",
        "the insert module exposes GBMailInsertDialog.open");

    assert.strictEqual(api.open(kind), true, `${width}px ${kind}: the form opens`);
    const layer = modal.children[modal.children.length - 1];
    assert.strictEqual(layer.id, "mail-insert-dialog", `${width}px ${kind}: the layer is rendered`);
    assert.strictEqual(layer.parentNode, modal,
        `${width}px ${kind}: the form belongs to #compose-modal, not <body>`);
    assert.strictEqual(modal.contains(layer), true,
        `${width}px ${kind}: the form shares the composer's top layer`);
    assert.strictEqual(state.nativePrompt, 0, `${width}px ${kind}: window.prompt is never used`);
    assert.strictEqual(state.gbPrompt, 0, `${width}px ${kind}: GBModal.prompt is never used`);

    const form = byClass(layer, "mail-insert-card");
    const urlInput = doc.getElementById("mail-insert-url");
    const textInput = doc.getElementById("mail-insert-text");
    const cancelBtn = byClass(form, "mail-insert-cancel");
    const confirmBtn = byClass(form, "mail-insert-confirm");
    assert(form && urlInput && textInput && cancelBtn && confirmBtn,
        `${width}px ${kind}: the shipped form markup is complete`);

    // Geometry from the shipped CSS: the layer is fixed inset:0 with
    // var(--id-space-4) padding; the card is min(440px,100%) and centred.
    layer._rect = { left: 0, top: 0, right: width, bottom: height };
    layer._z = 1600;
    const pad = 16;
    const cardWidth = Math.min(440, width - pad * 2);
    const cardHeight = 368;
    const card = {
        left: (width - cardWidth) / 2,
        top: (height - cardHeight) / 2,
        right: (width + cardWidth) / 2,
        bottom: (height + cardHeight) / 2,
    };
    form._rect = card;
    urlInput._rect = { left: card.left + 24, top: card.top + 80, right: card.right - 24, bottom: card.top + 124 };
    textInput._rect = { left: card.left + 24, top: card.top + 160, right: card.right - 24, bottom: card.top + 204 };
    // <=520px stacks the actions column-reverse: Insert above Cancel.
    confirmBtn._rect = { left: card.left + 24, top: card.top + 248, right: card.right - 24, bottom: card.top + 292 };
    cancelBtn._rect = { left: card.left + 24, top: card.top + 300, right: card.right - 24, bottom: card.top + 344 };

    assert.strictEqual(doc.activeElement, urlInput,
        `${width}px ${kind}: the address field receives focus in the top layer`);
    assert.strictEqual(composeBody.children.length, 0,
        `${width}px ${kind}: opening the form does not mutate the message`);

    function assertHit(node, label) {
        const rect = node._rect;
        const body = composeBody._rect;
        assert(rect.left <= body.right && rect.right >= body.left &&
            rect.top <= body.bottom && rect.bottom >= body.top,
            `${width}px ${kind}: the ${label} overlaps the message editor`);
        const point = centre(node);
        assert.strictEqual(hitTest(doc, point.x, point.y), node,
            `${width}px ${kind}: the centre hit resolves to the ${label}`);
        assert.notStrictEqual(hitTest(doc, point.x, point.y), composeBody,
            `${width}px ${kind}: the ${label} hit is not #compose-body`);
        return point;
    }

    const urlPoint = assertHit(urlInput, "address field");
    assertHit(confirmBtn, "Insert action");
    const cancelPoint = assertHit(cancelBtn, "Cancel action");

    const bodyFocus = composeBody.focusCount;
    const taps = tap(doc, urlPoint.x, urlPoint.y);
    taps.forEach((entry) => {
        assert(entry.target === urlInput || layer.contains(entry.target),
            `${width}px ${kind}: the ${entry.type} of the tap stayed on the form`);
    });
    assert.strictEqual(composeBody.focusCount, bodyFocus,
        `${width}px ${kind}: a tap on the form never focuses the message editor`);
    assert.strictEqual(composeBody.children.length, 0,
        `${width}px ${kind}: a tap on the form does not insert into the message`);
    assert.strictEqual(layer.parentNode, modal,
        `${width}px ${kind}: the tap does not dismiss the form`);

    const cancelTap = tap(doc, cancelPoint.x, cancelPoint.y);
    cancelTap.forEach((entry) => {
        assert(entry.target === cancelBtn || layer.contains(entry.target),
            `${width}px ${kind}: the ${entry.type} of the Cancel tap stayed on the form`);
    });
    assert.strictEqual(composeBody.children.length, 0,
        `${width}px ${kind}: Cancel leaves the message unchanged`);
    assert.strictEqual(modal.children.indexOf(layer), -1,
        `${width}px ${kind}: Cancel removes the layer`);
    assert.strictEqual(doc.activeElement, composeBody,
        `${width}px ${kind}: Cancel restores focus to the editor`);
    assert.strictEqual(state.modalClose, 0, `${width}px ${kind}: Cancel keeps the composer open`);

    // Reopen without a stranded layer or duplicate listener.
    assert.strictEqual(api.open(kind), true, `${width}px ${kind}: the form reopens`);
    const layers = modal.children.filter((child) => child.id === "mail-insert-dialog");
    assert.strictEqual(layers.length, 1, `${width}px ${kind}: reopening leaves one form`);
    assert.strictEqual(doc.activeElement, doc.getElementById("mail-insert-url"),
        `${width}px ${kind}: reopening refocuses the address field`);
    api.close();
    assert.strictEqual(doc.activeElement, composeBody,
        `${width}px ${kind}: close returns focus to the editor`);
    assert.strictEqual(state.modalClose, 0, `${width}px ${kind}: close keeps the composer open`);
    return { api, doc, modal, composeBody, state, layer, urlInput, urlPoint };
}

module.exports = { makeWorld, read, hitTest };
