#!/usr/bin/env node
"use strict";

/*
 * #3942 — the ghost suggestion must render over the compose editor, accept
 * once with Tab, dismiss with Escape, and refuse a caret/text that moved while
 * the response was in flight. The compose modal is a native <dialog> in the
 * browser top layer: an overlay appended to <body> is painted underneath it,
 * which is why the shipped module used to be invisible.
 *
 * Run: node botui/ui/suite/tests/issue_3942_mail_inline_completion_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/mail/modules/10_inline_completion.js";
const CSS = "botui/ui/suite/mail/mail/02_modal.css";
const TOKENS = "botui/ui/suite/identity/tokens.css";
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
const SUGGESTION = " o resumo da reunião.";

function TextNode(value) {
    this.nodeType = 3;
    this.textContent = String(value);
    this.parentNode = null;
}

function El(tag, doc) {
    this.tagName = String(tag || "div").toUpperCase();
    this.nodeType = 1;
    this.ownerDocument = doc;
    this.id = "";
    this.className = "";
    this.type = "";
    this.checked = false;
    this.dataset = {};
    this.attributes = {};
    this.children = [];
    this.parentNode = null;
    this._listeners = {};
    this._text = "";
    this.style = {};
    this._rect = { left: 0, top: 0, right: 0, bottom: 0 };
}
Object.defineProperty(El.prototype, "textContent", {
    get() {
        if (this.children.length) {
            return this.children.map((child) => child.textContent || "").join("");
        }
        return this._text;
    },
    set(value) {
        this._text = String(value);
        this.children = [];
        if (this.id === "compose-body") {
            const node = new TextNode(this._text);
            node.parentNode = this;
            this.children.push(node);
        }
    },
});
El.prototype.setAttribute = function (key, value) {
    this.attributes[key] = String(value);
    if (key === "id") this.id = String(value);
    if (key === "class") this.className = String(value);
};
El.prototype.appendChild = function (child) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    this.children.push(child);
    if (this.ownerDocument) this.ownerDocument._register(child);
    return child;
};
El.prototype.removeChild = function (child) {
    const index = this.children.indexOf(child);
    if (index >= 0) this.children.splice(index, 1);
    child.parentNode = null;
};
El.prototype.remove = function () {
    if (this.parentNode) this.parentNode.removeChild(this);
};
El.prototype.contains = function (node) {
    if (node === this) return true;
    return this.children.some((child) => child === node || (child.contains && child.contains(node)));
};
El.prototype.addEventListener = function (type, handler, capture) {
    this._listeners[type] = this._listeners[type] || [];
    this._listeners[type].push({ handler, capture: !!capture });
};
El.prototype.dispatchEvent = function (event) { return fire(this.ownerDocument, this, event); };
El.prototype.getBoundingClientRect = function () { return this._rect; };

function offsetIn(editor, container, offset) {
    if (container === editor) {
        let total = 0;
        for (let index = 0; index < offset && index < editor.children.length; index += 1) {
            total += String(editor.children[index].textContent || "").length;
        }
        return total;
    }
    let total = 0;
    for (const child of editor.children) {
        if (child === container) return total + offset;
        total += String(child.textContent || "").length;
    }
    return total + offset;
}

function FakeRange(doc, editor) {
    this.doc = doc;
    this.editor = editor;
    this.startContainer = editor;
    this.startOffset = 0;
    this.endContainer = editor;
    this.endOffset = 0;
    this.collapsed = true;
    this._caret = null;
}
FakeRange.prototype.cloneRange = function () {
    const copy = new FakeRange(this.doc, this.editor);
    copy.startContainer = this.startContainer;
    copy.startOffset = this.startOffset;
    copy.endContainer = this.endContainer;
    copy.endOffset = this.endOffset;
    copy.collapsed = this.collapsed;
    return copy;
};
FakeRange.prototype.selectNodeContents = function (node) {
    this.editor = node;
    this.startContainer = node;
    this.startOffset = 0;
    this.endContainer = node;
    this.endOffset = node.children.length;
    this.collapsed = false;
};
FakeRange.prototype.setEnd = function (node, offset) {
    this.endContainer = node;
    this.endOffset = offset;
    this.collapsed = this.startContainer === node && this.startOffset === offset;
};
FakeRange.prototype.toString = function () {
    const start = offsetIn(this.editor, this.startContainer, this.startOffset);
    const end = offsetIn(this.editor, this.endContainer, this.endOffset);
    return this.editor.textContent.slice(start, Math.max(start, end));
};
FakeRange.prototype.getBoundingClientRect = function () {
    const rect = this.editor._rect;
    return { left: rect.left + 12, top: rect.top + 8, right: rect.right - 12, bottom: rect.top + 28 };
};
FakeRange.prototype.deleteContents = function () {};
FakeRange.prototype.insertNode = function (node) {
    if (this.startContainer.nodeType === 3) {
        const value = String(this.startContainer.textContent || "");
        const prefix = value.slice(0, this.startOffset);
        const suffix = value.slice(this.startOffset);
        this.startContainer.textContent = prefix + node.textContent + suffix;
        this._caret = { container: this.startContainer, offset: prefix.length + node.textContent.length };
        return;
    }
    this.editor.appendChild(node);
    this._caret = { container: this.editor, offset: this.editor.children.length };
};
FakeRange.prototype.setStartAfter = function () {
    const caret = this._caret || { container: this.startContainer, offset: this.startOffset };
    this.startContainer = caret.container;
    this.startOffset = caret.offset;
    this.endContainer = caret.container;
    this.endOffset = caret.offset;
    this.collapsed = true;
};
FakeRange.prototype.collapse = function () { this.collapsed = true; };

function makeDocument() {
    const doc = {
        _ids: {},
        _listeners: {},
        readyState: "complete",
        hidden: false,
        body: null,
        documentElement: { lang: "en" },
    };
    doc._register = function register(node) {
        if (node.id) doc._ids[node.id] = node;
        node.children.forEach(register);
    };
    doc.createElement = (tag) => new El(tag, doc);
    doc.createTextNode = (value) => new TextNode(value);
    doc.getElementById = (id) => doc._ids[id] || null;
    doc.addEventListener = (type, handler, capture) => {
        doc._listeners[type] = doc._listeners[type] || [];
        doc._listeners[type].push({ handler, capture: !!capture });
    };
    doc.body = new El("body", doc);
    return doc;
}

function fire(doc, target, event) {
    const invoke = (node, capture) => {
        (node._listeners[event.type] || []).forEach((entry) => {
            if (entry.capture === capture) entry.handler(event);
        });
    };
    invoke(doc, true);
    for (let node = target; node; node = node.parentNode) invoke(node, false);
    return event;
}
function fireDocument(doc, type, extra) {
    const event = Object.assign({
        type, target: doc, defaultPrevented: false,
        preventDefault() { this.defaultPrevented = true; },
    }, extra || {});
    (doc._listeners[type] || []).forEach((entry) => entry.handler(event));
    return event;
}
function keyEvent(key) {
    return {
        type: "keydown", key, defaultPrevented: false,
        preventDefault() { this.defaultPrevented = true; },
    };
}

function makeWorld() {
    const doc = makeDocument();
    const sandbox = {
        console, Promise, Date, Math, JSON, String, Object, Array, RegExp,
        document: doc,
        _timers: new Map(),
        _timerSeq: 0,
        localStorage: {
            _data: { "gb.mail.inline-completion": "1" },
            getItem(key) { return this._data[key] == null ? null : this._data[key]; },
            setItem(key, value) { this._data[key] = String(value); },
        },
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = () => {};
    sandbox.gbT = (key, fallback) => (fallback == null ? key : fallback);
    sandbox.setTimeout = (fn) => {
        sandbox._timerSeq += 1;
        sandbox._timers.set(sandbox._timerSeq, fn);
        return sandbox._timerSeq;
    };
    sandbox.clearTimeout = (id) => { sandbox._timers.delete(id); };
    sandbox.Event = function (type, init) {
        this.type = type;
        this.bubbles = !!(init && init.bubbles);
        this.defaultPrevented = false;
    };

    const modal = new El("dialog", doc);
    modal.id = "compose-modal";
    doc.body.appendChild(modal);
    const editor = new El("div", doc);
    editor.id = "compose-body";
    editor.setAttribute("contenteditable", "true");
    editor._rect = { left: 24, top: 180, right: 476, bottom: 420 };
    modal.appendChild(editor);
    const checkbox = new El("input", doc);
    checkbox.id = "compose-inline-completion";
    checkbox.checked = true;
    modal.appendChild(checkbox);
    const status = new El("div", doc);
    status.id = "compose-status";
    modal.appendChild(status);

    const state = { currentRange: new FakeRange(doc, editor) };
    const selection = {
        get anchorNode() { return state.currentRange.startContainer; },
        get anchorOffset() { return state.currentRange.startOffset; },
        get rangeCount() { return 1; },
        getRangeAt() { return state.currentRange; },
        removeAllRanges() {},
        addRange(range) { state.currentRange = range; },
    };
    doc.getSelection = () => selection;
    sandbox.getSelection = () => selection;
    doc.createRange = () => new FakeRange(doc, editor);

    sandbox.GBMailInlineCompletionProvider = () => Promise.resolve(SUGGESTION);
    const context = vm.createContext(sandbox);
    vm.runInContext(read(MODULE), context, { filename: MODULE });
    assert(sandbox.GBMailInlineCompletion, "the module exposes GBMailInlineCompletion");
    return { doc, sandbox, modal, editor, checkbox, status, state };
}
function setCaret(world, offset) {
    const text = world.editor.children[0];
    const range = new FakeRange(world.doc, world.editor);
    range.startContainer = text;
    range.startOffset = offset;
    range.endContainer = text;
    range.endOffset = offset;
    range.collapsed = true;
    world.state.currentRange = range;
}
function startTyping(world, value) {
    world.editor.textContent = value;
    setCaret(world, world.editor.textContent.length);
    fire(world.doc, world.editor, { type: "input", bubbles: true, defaultPrevented: false });
}
function runTimers(world) {
    const pending = Array.from(world.sandbox._timers.values());
    world.sandbox._timers.clear();
    pending.forEach((fn) => fn());
}
async function settle() {
    let chain = Promise.resolve();
    for (let round = 0; round < 10; round += 1) chain = chain.then(() => {});
    await chain;
}
function findClass(root, name) {
    if (!root) return null;
    if ((" " + root.className + " ").indexOf(" " + name + " ") >= 0) return root;
    for (const child of root.children || []) {
        const found = findClass(child, name);
        if (found) return found;
    }
    return null;
}
function countOccurrences(value, needle) {
    return String(value).split(needle).length - 1;
}
async function openSuggestion(world, text) {
    startTyping(world, text || "Conforme combinamos, envio");
    runTimers(world);
    await settle();
    return findClass(world.modal, "gb-mail-inline-ghost");
}
async function renderAndAccept() {
    const world = makeWorld();
    const ghost = await openSuggestion(world);
    assert(ghost, "the ghost suggestion renders after the writing pause");
    assert.strictEqual(ghost.textContent, SUGGESTION, "the ghost keeps the separating space");
    assert.strictEqual(ghost.parentNode, world.modal, "the ghost belongs to the compose dialog");
    assert.strictEqual(world.modal.contains(ghost), true, "the ghost shares the composer's top layer");
    assert.strictEqual(world.doc.body.children.indexOf(ghost), -1, "the ghost is never a child of <body>");
    const editorRect = world.editor.getBoundingClientRect();
    const ghostTop = parseFloat(ghost.style.top);
    const ghostLeft = parseFloat(ghost.style.left);
    assert(ghostTop >= editorRect.top && ghostTop <= editorRect.bottom,
        "the ghost paints inside the composing area");
    assert(ghostLeft >= editorRect.left && ghostLeft <= editorRect.right,
        "the ghost is positioned at the caret line");
    const button = findClass(world.modal, "gb-mail-inline-insert");
    assert(button, "the touch/keyboard Insert suggestion action renders in the composer");
    assert.strictEqual(button.parentNode, world.modal, "the action also lives in the top layer");
    const expected = "Conforme combinamos, envio o resumo da reunião.";
    const tab = keyEvent("Tab");
    fire(world.doc, world.editor, tab);
    assert.strictEqual(tab.defaultPrevented, true, "Tab is consumed by the live suggestion");
    assert.strictEqual(world.editor.textContent, expected, "Tab inserts the continuation exactly once");
    assert.strictEqual(countOccurrences(world.editor.textContent, "resumo da reunião"), 1,
        "the accepted text appears once");
    assert.strictEqual(findClass(world.modal, "gb-mail-inline-ghost"), null, "accept removes the ghost");
    const again = keyEvent("Tab");
    fire(world.doc, world.editor, again);
    assert.strictEqual(world.editor.textContent, expected, "a second Tab before the next response inserts nothing");
    assert.strictEqual(again.defaultPrevented, false, "Tab navigates normally once the suggestion is gone");
    console.log("[PASS] render in the compose top layer, one Tab accept, one insertion");
}
async function escapeDismiss() {
    const world = makeWorld();
    const ghost = await openSuggestion(world, "Hello");
    assert(ghost, "a ghost renders before Escape");
    const escape = keyEvent("Escape");
    fire(world.doc, world.editor, escape);
    assert.strictEqual(escape.defaultPrevented, true, "Escape is handled by the live suggestion");
    assert.strictEqual(findClass(world.modal, "gb-mail-inline-ghost"), null, "Escape removes the ghost");
    assert.strictEqual(world.editor.textContent, "Hello", "Escape leaves the draft untouched");
    console.log("[PASS] Escape dismisses without inserting");
}
async function staleCaret() {
    const world = makeWorld();
    const ghost = await openSuggestion(world);
    assert(ghost, "a ghost renders before the caret moves");
    setCaret(world, 9);
    const tab = keyEvent("Tab");
    fire(world.doc, world.editor, tab);
    assert.strictEqual(world.editor.textContent, "Conforme combinamos, envio",
        "a moved caret never receives the stale suggestion");
    assert.strictEqual(countOccurrences(world.editor.textContent, "resumo"), 0,
        "no ghost text is inserted for a stale caret");
    assert.strictEqual(findClass(world.modal, "gb-mail-inline-ghost"), null, "the stale ghost is dropped");
    assert.strictEqual(tab.defaultPrevented, false, "Tab keeps navigating when no completion applies");
    console.log("[PASS] a moved caret refuses the stale suggestion");
}
async function staleSelectionChange() {
    const world = makeWorld();
    const ghost = await openSuggestion(world);
    assert(ghost, "a ghost renders before the selection changes");
    setCaret(world, 4);
    fireDocument(world.doc, "selectionchange");
    assert.strictEqual(findClass(world.modal, "gb-mail-inline-ghost"), null,
        "moving the caret inside the editor dismisses the ghost");
    console.log("[PASS] selectionchange clears a caret-bound ghost");
}
async function staleText() {
    const world = makeWorld();
    const ghost = await openSuggestion(world);
    assert(ghost, "a ghost renders before the text changes");
    world.editor.children[0].textContent = "Conforme combinamos, envio tudo";
    const tab = keyEvent("Tab");
    fire(world.doc, world.editor, tab);
    assert.strictEqual(world.editor.textContent, "Conforme combinamos, envio tudo",
        "changed text never receives the stale suggestion");
    assert.strictEqual(countOccurrences(world.editor.textContent, "resumo"), 0,
        "no ghost text is inserted after the draft changed");
    assert.strictEqual(tab.defaultPrevented, false, "Tab keeps navigating after a draft change");
    console.log("[PASS] changed text refuses the stale suggestion");
}
function assertShippedWiring() {
    const page = read("botui/ui/suite/mail/mail.html");
    const templates = read("botui/ui/suite/mail/mail-templates.js");
    const modal = read("botui/ui/suite/mail/partials/04_compose_modal.html");
    const desktop = read("botui/ui/suite/partials/mail.html");
    const tag = /10_inline_completion\.js\?v=(\d+)/.exec(page);
    assert(tag && /mail-templates\.js\?v=\d+/.test(page),
        "mail.html loads the compose form builder and the module");
    assert(desktop.includes("10_inline_completion.js?v=" + tag[1]),
        "the desktop fragment loads the same module version");
    assert(/id="compose-inline-completion"/.test(templates) &&
        /getElementById\("compose-inline-completion"\)/.test(read(MODULE)),
        "the shipped compose form mounts the id the module reads");
    assert(/id="compose-inline-completion"/.test(modal),
        "the compose partial mounts the opt-in toggle");
}
async function main() {
    assertShippedWiring();
    const css = read(CSS);
    const ghostRule = /\.gb-mail-inline-ghost\s*\{([^}]*)\}/.exec(css);
    assert(ghostRule, "the shipped CSS styles the ghost");
    assert(/color:\s*var\(--id-muted\)/.test(ghostRule[1]), "the ghost uses the muted identity token");
    assert(/opacity:\s*\.72/.test(ghostRule[1]), "the ghost stays visually muted over the draft");
    const tokens = read(TOKENS);
    assert.strictEqual((tokens.match(/--id-muted:/g) || []).length, 2,
        "--id-muted is defined for both light and dark themes");
    await renderAndAccept();
    await escapeDismiss();
    await staleCaret();
    await staleSelectionChange();
    await staleText();
    console.log("issue #3942 offline: PASS (ghost render, Tab once, Escape, stale gate)");
}
main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
