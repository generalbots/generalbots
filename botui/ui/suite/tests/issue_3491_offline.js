#!/usr/bin/env node
"use strict";

/*
 * #3491 — offline contract for the keyboard-first desktop terminal.
 *
 * Covers the tab/search state, new-line counting while scrolled back, the
 * disconnect/reconnect split and the keyboard session switching added to the
 * compact toolbar. No browser, server or WebSocket is used.
 *
 * Run: node botui/ui/suite/tests/issue_3491_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function makeNode(tag, id) {
    const node = {
        tagName: tag || "div", id: id || "", className: "", textContent: "",
        innerHTML: "", value: "", title: "", hidden: false, disabled: false,
        type: "", rows: 0, tabIndex: 0, isConnected: true, children: [],
        dataset: {}, style: {}, attributes: {}, listeners: {},
        parentNode: null,
        classList: { add() {}, remove() {}, toggle() {} },
        setAttribute(key, value) { this.attributes[key] = String(value); },
        getAttribute(key) {
            return Object.prototype.hasOwnProperty.call(this.attributes, key)
                ? this.attributes[key] : null;
        },
        removeAttribute(key) { delete this.attributes[key]; },
        addEventListener(type, fn) {
            (this.listeners[type] = this.listeners[type] || []).push(fn);
        },
        appendChild(child) {
            this.children.push(child);
            child.parentNode = this;
            return child;
        },
        removeChild(child) {
            this.children = this.children.filter((entry) => entry !== child);
            return child;
        },
        remove() {
            if (this.parentNode) this.parentNode.removeChild(this);
        },
        focus() { activeDocument.activeElement = this; },
        select() {},
        querySelector() { return null; },
        querySelectorAll() { return []; },
        closest() { return null; }
    };
    return node;
}

let activeDocument = null;

function FakeTerminal(options) {
    const active = {
        length: 0, baseY: 0, viewportY: 0, lines: [],
        getLine(row) {
            const line = this.lines[row];
            return line == null ? null : { translateToString() { return line; } };
        }
    };
    this.options = Object.assign({}, options || {});
    this.rows = 24;
    this.buffer = { active };
    this.written = "";
    this.selection = null;
}
FakeTerminal.prototype.open = function () {};
FakeTerminal.prototype.loadAddon = function () {};
FakeTerminal.prototype.onData = function (fn) { this.dataHandler = fn; };
FakeTerminal.prototype.onResize = function (fn) { this.resizeHandler = fn; };
FakeTerminal.prototype.onScroll = function (fn) { this.scrollHandler = fn; };
FakeTerminal.prototype.write = function (text) { this.written += String(text == null ? "" : text); };
FakeTerminal.prototype.focus = function () { activeDocument.activeElement = this; };
FakeTerminal.prototype.clear = function () { this.written = ""; };
FakeTerminal.prototype.dispose = function () { this.disposed = true; };
FakeTerminal.prototype.scrollToBottom = function () {
    this.buffer.active.viewportY = this.buffer.active.baseY;
};
FakeTerminal.prototype.scrollToLine = function (line) { this.scrolledTo = line; };
FakeTerminal.prototype.select = function (col, row, len) {
    this.selection = { col, row, len };
};
FakeTerminal.prototype.clearSelection = function () { this.selection = null; };

function boot() {
    const nodes = {};
    const document = {
        readyState: "complete",
        activeElement: null,
        body: makeNode("body"),
        getElementById(id) {
            if (!nodes[id]) nodes[id] = makeNode("div", id);
            return nodes[id];
        },
        querySelector(selector) {
            return selector === ".botcoder-terminal-container" ? nodes.root : null;
        },
        createElement(tag) { return makeNode(tag); },
        addEventListener() {}
    };
    nodes.root = makeNode("div", "root");
    activeDocument = document;

    let connections = 0;
    let sent = 0;
    const window = {
        gbT(key, fallback) { return fallback == null ? key : fallback; },
        addEventListener() {},
        Terminal: FakeTerminal,
        FitAddon: { FitAddon: function FitAddon() {} },
        location: { protocol: "http:", host: "localhost" },
        setTimeout: setTimeout,
        clearTimeout: clearTimeout
    };
    window.FitAddon.FitAddon.prototype.fit = function () {};
    window.window = window;

    const sandbox = {
        window, document, console, setTimeout, clearTimeout, Date, Math, JSON, Promise
    };
    const load = (file) => vm.runInNewContext(read(file), sandbox, { filename: file });

    load("botui/ui/suite/js/terminal-tabs-view.js");
    load("botui/ui/suite/js/terminal-find.js");
    load("botui/ui/suite/js/terminal-session.js");
    load("botui/ui/suite/js/terminal-toolbar.js");

    window.GBTerminalSession.connect = function (app, tab) {
        connections += 1;
        tab.state = "connected";
        tab.ws = {
            readyState: 1,
            send() { sent += 1; },
            close() { tab.wsClosed = true; }
        };
        app.renderTabs();
        app.updateToolbar();
    };

    load("botui/ui/suite/js/terminal.js");
    return {
        app: window.GBTerminalTabs,
        nodes,
        document,
        counts: {
            connections() { return connections; },
            sent() { return sent; }
        }
    };
}

function key(app, data) {
    const handler = (app.root.listeners.keydown || [])[0];
    assert(handler, "terminal root binds a keydown handler");
    let prevented = false;
    handler(Object.assign({ preventDefault() { prevented = true; } }, data));
    return prevented;
}

const { app, nodes, document: doc, counts } = boot();
assert(app, "terminal.js exposes GBTerminalTabs");
assert.strictEqual(app.tabs.length, 1, "boot opens the first session tab");
assert.strictEqual(counts.connections(), 1, "the first session connects");
assert(nodes.termReconnect.hidden, "Reconnect is hidden while connected");

// Two sessions keep their own find query, match list and position.
const first = app.tabs[0];
first.term.buffer.active.lines = ["alpha beta alpha", "nothing", "alpha"];
first.term.buffer.active.length = first.term.buffer.active.lines.length;
app.findBar.hidden = false;
app.findInput.value = "alpha";
app.runSearch();
assert.strictEqual(first.search.matches.length, 3, "Find indexes every match in the tab");
app.stepMatch(1);
assert.strictEqual(first.search.index, 1, "Next match moves the position");

const second = app.addTab();
assert.strictEqual(app.tabs.length, 2, "a second session tab is added");
second.term.buffer.active.lines = ["beta only"];
second.term.buffer.active.length = 1;
app.findInput.value = "beta";
app.runSearch();
assert.strictEqual(second.search.matches.length, 1, "the second tab has its own matches");
assert.strictEqual(second.search.index, 0, "the second tab starts at its first match");

app.switchTab(0);
assert.strictEqual(app.findInput.value, "alpha", "switching back restores the first query");
assert.strictEqual(first.search.index, 1, "switching back preserves the first position");
assert.strictEqual(app.findCount.textContent, "2 / 3", "the restored count is shown");
app.switchTab(1);
assert.strictEqual(app.findInput.value, "beta", "switching forward restores the second query");
assert.strictEqual(second.search.index, 0, "switching forward preserves the second position");

// While scrolled back, output counts new lines and does not jump the viewport.
app.switchTab(0);
first.term.buffer.active.baseY = 10;
first.term.buffer.active.viewportY = 3;
app.writeOutput(first, "one\ntwo\nthree\n");
assert.strictEqual(first.pending, 3, "three new lines are counted, not one chunk");
assert.strictEqual(app.liveCount.textContent, "3 new", "the toolbar shows the new-line count");
assert.strictEqual(app.liveBtn.disabled, false, "Return to live output becomes available");
app.returnToLive();
assert.strictEqual(first.pending, 0, "Return to live output clears the count");
assert.strictEqual(first.term.buffer.active.viewportY, 10, "Return to live output reaches the bottom");

// Disconnect disables input and focuses the explicit Reconnect action.
app.disconnect();
assert.strictEqual(first.state, "disconnected", "disconnect marks the tab disconnected");
assert.strictEqual(first.term.options.disableStdin, true, "disconnect disables command input");
assert.strictEqual(first.ws, null, "disconnect closes the socket reference");
assert.strictEqual(first.wsClosed, true, "disconnect closes the socket");
assert(first.term.written.includes("Disconnected"), "disconnect explains the state inline");
assert.strictEqual(nodes.termDisconnect.hidden, true, "Disconnect hides once disconnected");
assert.strictEqual(nodes.termReconnect.hidden, false, "Reconnect is offered");
assert.strictEqual(nodes.termReconnect.isConnected, true, "Reconnect is a real toolbar control");

const sentBefore = counts.sent();
const connectsBefore = counts.connections();
app.reconnect();
assert.strictEqual(counts.connections(), connectsBefore + 1, "Reconnect starts a new session");
assert.strictEqual(counts.sent(), sentBefore, "Reconnect does not resend previous commands");
assert.strictEqual(first.term.options.disableStdin, false, "Reconnect enables input again");
assert(first.term.written.includes("Starting a new shell"), "Reconnect says it is a new shell");

// Keyboard-first toolbar: cycle sessions and jump back to live output.
app.switchTab(0);
assert.strictEqual(key(app, { key: "PageDown", ctrlKey: true, shiftKey: false }), true,
    "Ctrl+PageDown is handled");
assert.strictEqual(app.active, 1, "Ctrl+PageDown switches to the next session");
assert.strictEqual(key(app, { key: "PageUp", ctrlKey: true, shiftKey: false }), true,
    "Ctrl+PageUp is handled");
assert.strictEqual(app.active, 0, "Ctrl+PageUp switches to the previous session");
key(app, { key: "ArrowRight", altKey: true });
assert.strictEqual(app.active, 1, "Alt+Right switches sessions");
key(app, { key: "ArrowLeft", altKey: true });
assert.strictEqual(app.active, 0, "Alt+Left switches sessions");
key(app, { key: "f", ctrlKey: true, shiftKey: false });
assert.strictEqual(app.findBar.hidden, false, "Ctrl+F opens Find");
assert.strictEqual(doc.activeElement, app.findInput, "Find takes keyboard focus");
const findKey = (app.findInput.listeners.keydown || [])[0];
assert(findKey, "Find input binds its own keys");
findKey({ key: "Escape", preventDefault() {} });
assert.strictEqual(app.findBar.hidden, true, "Esc closes Find");
assert.strictEqual(doc.activeElement, first.term, "Esc restores focus to the terminal");
key(app, { key: "e", ctrlKey: true, shiftKey: true });
assert.strictEqual(first.pending, 0, "Ctrl+Shift+E returns to live output");

// The modules are split and the fragment wires the toolbar in order.
for (const file of [
    "botui/ui/suite/js/terminal.js",
    "botui/ui/suite/js/terminal-find.js",
    "botui/ui/suite/js/terminal-session.js",
    "botui/ui/suite/js/terminal-tabs-view.js",
    "botui/ui/suite/js/terminal-toolbar.js"
]) {
    const lines = read(file).split("\n").length;
    assert(lines < 450, `${file} stays under 450 lines (${lines})`);
}
const html = read("botui/ui/suite/partials/terminal.html");
const order = [
    "/suite/js/terminal-session.js",
    "/suite/js/terminal-find.js",
    "/suite/js/terminal-tabs-view.js",
    "/suite/js/terminal-toolbar.js",
    "/suite/js/terminal.js"
];
let last = -1;
for (const script of order) {
    const at = html.indexOf(script);
    assert(at > last, `${script} loads after the previous module`);
    last = at;
}
for (const id of ["termFindToggle", "termReturnLive", "termClear", "termDisconnect", "termReconnect"]) {
    assert(html.includes(`id="${id}"`), `toolbar owns #${id}`);
}
assert(html.includes('data-icon="search"'), "frequent actions carry recognizable icons");
assert(html.includes('aria-keyshortcuts="Control+F"'), "Find exposes its keyboard equivalent");
assert(html.includes("assist.setContext"), "the assistant chip follows the chosen toolbar action");
assert(html.includes("recheck:"), "the assistant rechecks the reference before handing off");

const keys = read("botui/ui/suite/js/terminal-toolbar.js");
for (const token of ["PageDown", "PageUp", "ArrowRight", "ArrowLeft", "Control+Shift"]) {
    assert(keys.includes(token) || html.includes(token), `toolbar declares ${token}`);
}
assert(!/alert\s*\(/.test(keys), "no blocking browser alert in the toolbar module");

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
    const catalog = read(`botlib/locales/${locale}/suite-system.ftl`);
    const line = catalog.split("\n").find((entry) => entry.startsWith("terminal-toolbar-hint ="));
    assert(line, `${locale} carries the toolbar hint`);
    assert(/PageDown|Bild↓/.test(line), `${locale} documents session switching`);
}

console.log("issue_3491_offline: all checks passed");
