#!/usr/bin/env node
"use strict";

// #3495 — offline contract for change navigation and per-tab caret return.
//
// The editor must:
//   1. remember the caret and scroll of a tab when the user leaves it and put
//      them back when the tab is activated again;
//   2. step through the real changed lines (no duplicate lines for a replaced
//      line) and wrap at both ends;
//   3. jump from a changed-files row and from a compare row to the exact line;
//   4. accept a line when a file is opened through window.vibeOpenFile(path, line);
//   5. show the current line and the change ordinal in the toolbar;
//   6. ship the new strings in all ten locale catalogs.
//
// Run: node botui/ui/suite/tests/issue_3495_offline.js

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const CONTENTS = {
    "a.txt": "one\ntwo\nthree\nfour\nfive",
    "b.txt": "alpha\nbeta\ngamma\ndelta"
};

function src(relative) { return fs.readFileSync(path.join(SUITE, relative), "utf8"); }
function repo(relative) { return fs.readFileSync(path.join(ROOT, relative), "utf8"); }
function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}
function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}
function attrMap(text) {
    const map = {};
    const pattern = /([\w-]+)(?:="([^"]*)")?/g;
    let match;
    while ((match = pattern.exec(String(text || ""))) !== null) {
        map[match[1]] = match[2] === undefined ? "" : match[2];
    }
    return map;
}
function matches(el, selector) {
    const value = String(selector || "").trim();
    if (!value) return false;
    if (value.charAt(0) === "#") return el.id === value.slice(1).replace(/\\/g, "");
    if (value.charAt(0) === ".") {
        return String(el.className || "").split(/\s+/).indexOf(value.slice(1)) !== -1;
    }
    const data = /^\[([\w-]+)(?:="([^"]*)")?\]$/.exec(value);
    if (data) {
        const found = el.getAttribute(data[1]);
        return data[2] === undefined ? found !== null : found === data[2];
    }
    return String(el.tagName).toUpperCase() === value.toUpperCase();
}

class El {
    constructor(tag, owner) {
        this.tagName = String(tag || "div").toUpperCase();
        this.ownerDocument = owner;
        this.attributes = {};
        this.children = [];
        this.listeners = {};
        this.className = "";
        const self = this;
        this.dataset = new Proxy({}, {
            set(target, key, value) {
                target[key] = String(value);
                const name = "data-" + String(key).replace(/[A-Z]/g, (letter) => "-" + letter.toLowerCase());
                self.attributes[name] = String(value);
                return true;
            },
            get(target, key) { return target[key]; }
        });
        this.style = {};
        this.hidden = false;
        this.id = "";
        this.value = "";
        this.selectionStart = 0;
        this.selectionEnd = 0;
        this.scrollTop = 0;
        this.scrollHeight = 1000;
        this.clientHeight = 300;
        this._text = "";
        this.classList = {
            add: (name) => { if (!this.hasClass(name)) this.className += (this.className ? " " : "") + name; },
            remove: (name) => {
                this.className = String(this.className).split(/\s+/)
                    .filter((item) => item && item !== name).join(" ");
            },
            toggle: (name, force) => {
                const on = force === undefined ? !this.hasClass(name) : !!force;
                if (on) this.classList.add(name); else this.classList.remove(name);
            },
            contains: (name) => this.hasClass(name)
        };
    }
    hasClass(name) { return String(this.className || "").split(/\s+/).indexOf(name) !== -1; }
    setAttribute(name, value) {
        this.attributes[name] = String(value);
        if (name === "id") this.id = String(value);
        if (name === "class") this.className = String(value);
    }
    getAttribute(name) {
        return Object.prototype.hasOwnProperty.call(this.attributes, name)
            ? this.attributes[name] : null;
    }
    removeAttribute(name) { delete this.attributes[name]; }
    addEventListener(type, handler) { (this.listeners[type] = this.listeners[type] || []).push(handler); }
    appendChild(child) {
        child.parentNode = this;
        this.children.push(child);
        return child;
    }
    insertBefore(child, reference) {
        child.parentNode = this;
        const index = reference ? this.children.indexOf(reference) : -1;
        if (index === -1) this.children.push(child); else this.children.splice(index, 0, child);
        return child;
    }
    insertAdjacentElement(position, child) {
        const parent = this.parentNode || (this.ownerDocument && this.ownerDocument.body);
        if (position === "afterend" && parent) {
            const index = parent.children.indexOf(this);
            child.parentNode = parent;
            parent.children.splice(index + 1, 0, child);
        }
        return child;
    }
    remove() {
        if (!this.parentNode) return;
        this.parentNode.children = this.parentNode.children.filter((item) => item !== this);
        this.parentNode = null;
    }
    focus() { if (this.ownerDocument) this.ownerDocument.activeElement = this; }
    setSelectionRange(start, end) {
        const maximum = String(this.value || "").length;
        this.selectionStart = Math.max(0, Math.min(start, maximum));
        this.selectionEnd = Math.max(this.selectionStart, Math.min(end, maximum));
    }
    closest(selector) {
        let node = this;
        while (node) {
            if (matches(node, selector)) return node;
            node = node.parentNode;
        }
        return null;
    }
    querySelector(selector) {
        for (const child of this.children) {
            if (matches(child, selector)) return child;
            const nested = child.querySelector(selector);
            if (nested) return nested;
        }
        return null;
    }
    querySelectorAll(selector) {
        const found = [];
        for (const child of this.children) {
            if (matches(child, selector)) found.push(child);
            found.push(...child.querySelectorAll(selector));
        }
        return found;
    }
    get firstChild() { return this.children[0] || null; }
    get textContent() {
        if (this._text) return this._text;
        return this.children.map((child) => child.textContent).join("");
    }
    set textContent(value) { this._text = String(value == null ? "" : value); this.children = []; }
    get innerHTML() { return this._html || ""; }
    set innerHTML(value) {
        this._html = String(value || "");
        this.children = [];
        const pattern = /<([a-z]+)\b([^>]*)>/gi;
        let match;
        while ((match = pattern.exec(this._html)) !== null) {
            const child = this.ownerDocument.createElement(match[1]);
            const attrs = attrMap(match[2]);
            Object.keys(attrs).forEach((name) => {
                if (name.indexOf("data-") === 0) child.dataset[name.slice(5)] = attrs[name];
                child.setAttribute(name, attrs[name]);
            });
            this.appendChild(child);
        }
    }
}

function bootEditor() {
    const created = [];
    const listeners = {};
    const document = {
        readyState: "complete",
        activeElement: null,
        body: null,
        createElement(tag) {
            const el = new El(tag, document);
            created.push(el);
            return el;
        },
        getElementById(id) {
            for (let i = created.length - 1; i >= 0; i -= 1) {
                if (created[i].id === id) return created[i];
            }
            return null;
        },
        querySelector(selector) {
            for (let i = created.length - 1; i >= 0; i -= 1) {
                if (matches(created[i], selector)) return created[i];
            }
            return null;
        },
        querySelectorAll(selector) {
            return created.filter((el) => matches(el, selector));
        },
        addEventListener(type, handler) { (listeners[type] = listeners[type] || []).push(handler); }
    };
    document.body = document.createElement("body");

    const container = document.createElement("div");
    container.className = "editor-container";
    const main = document.createElement("div");
    main.className = "editor-main-col";
    container.appendChild(main);
    const content = document.createElement("div");
    content.setAttribute("id", "editor-content");
    main.appendChild(content);
    const sidebar = document.createElement("div");
    sidebar.setAttribute("id", "editor-sidebar");
    container.appendChild(sidebar);
    const tree = document.createElement("div");
    tree.setAttribute("id", "editor-tree");
    sidebar.appendChild(tree);
    const indicator = document.createElement("div");
    indicator.setAttribute("id", "dirty-indicator");
    const state = document.createElement("div");
    state.setAttribute("id", "editor-change-state");
    container.appendChild(indicator);
    container.appendChild(state);

    const calls = [];
    const sandbox = {
        document,
        console: { log() {}, warn() {}, error() {} },
        localStorage: { getItem() { return "token"; } },
        sessionStorage: { getItem() { return null; } },
        CSS: { escape: (value) => String(value) },
        getComputedStyle() { return { lineHeight: "20px" }; },
        gbT: t,
        vibeProjectId: "proj-1",
        fetch(url) {
            calls.push(url);
            const match = /path=([^&]+)/.exec(String(url));
            const file = match ? decodeURIComponent(match[1]) : "";
            return Promise.resolve({
                ok: Object.prototype.hasOwnProperty.call(CONTENTS, file),
                status: 200,
                json: () => Promise.resolve({ content: CONTENTS[file] })
            });
        }
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    ["editor/modules/03b_editor_diff.js", "editor/modules/03c_editor_nav.js",
        "editor/modules/04_editor_changes.js", "editor/modules/04b_editor_navigation.js"]
        .forEach((file) => vm.runInContext(src(file), context, { filename: file }));
    return { window: sandbox, document, container, main, indicator, state, calls, listeners };
}

const checks = [];
function check(name, run) { checks.push({ name, run }); }

check("diff stats report each changed line once", () => {
    const booted = bootEditor();
    const D = booted.window.GBEditorDiff;
    const info = D.stats({ saved: "one\ntwo\nthree\nfour\nfive", value: "one\nTWO\nthree\nFOUR\nfive" });
    assert.deepStrictEqual(Array.from(info.changed), [2, 4], "replaced lines are not duplicated");
    assert.strictEqual(info.added, 2, "added lines are counted");
    assert.strictEqual(info.removed, 2, "removed lines are counted");
});

check("line helpers map offsets and changes both ways", () => {
    const N = bootEditor().window.GBEditorNav;
    const text = "one\ntwo\nthree";
    assert.strictEqual(N.lineOffset(text, 1), 0);
    assert.strictEqual(N.lineOffset(text, 2), 4);
    assert.strictEqual(N.lineOffset(text, 3), 8);
    assert.strictEqual(N.lineEndOffset(text, 2), 7);
    assert.strictEqual(N.lineAtOffset(text, 4), 2);
    assert.strictEqual(N.lineAtOffset(text, 7), 2);
    assert.strictEqual(N.lineAtOffset(text, 8), 3);
    assert.strictEqual(N.clampLine(text, 99), 3);
    assert.deepStrictEqual(Object.assign({}, N.normalizeCaret(text, { start: 99, end: 3 })), { start: 13, end: 13 });
    assert.strictEqual(N.nextChangeLine([2, 4], 1, 1), 2);
    assert.strictEqual(N.nextChangeLine([2, 4], 2, 1), 4);
    assert.strictEqual(N.nextChangeLine([2, 4], 4, 1), 2);
    assert.strictEqual(N.nextChangeLine([2, 4], 2, -1), 4);
    assert.strictEqual(N.nextChangeLine([2, 4], 3, -1), 2);
    assert.strictEqual(N.changeIndex([2, 4], 4), 2);
    assert.strictEqual(N.changeIndex([2, 4], 3), 0);
});

check("a tab returns to its exact caret and scroll", async () => {
    const booted = bootEditor();
    const E = booted.window.GBEditorChanges;
    const N = booted.window.GBEditorNav;
    E.boot();
    booted.window.vibeOpenFile("a.txt");
    await flush();
    const a = E.buffers["a.txt"];
    assert(a, "a.txt opened");
    a.textarea.setSelectionRange(N.lineOffset(a.value, 2), N.lineOffset(a.value, 2));
    a.textarea.scrollTop = 40;
    a.textarea.listeners.keyup[0]();
    assert.strictEqual(a.caret.start, 4, "caret saved");

    booted.window.vibeOpenFile("b.txt");
    await flush();
    assert.strictEqual(E.activePath(), "b.txt", "b.txt is active");
    const tab = booted.document.querySelector('[data-editor-tab="a.txt"]');
    assert(tab, "a.txt tab exists");
    tab.listeners.click[0]();
    assert.strictEqual(E.activePath(), "a.txt", "a.txt is active again");
    assert.strictEqual(a.textarea.selectionStart, 4, "caret is back on the exact line");
    assert.strictEqual(a.textarea.scrollTop, 40, "scroll is back");

    const b = E.buffers["b.txt"];
    b.textarea.setSelectionRange(N.lineOffset(b.value, 3), N.lineOffset(b.value, 3));
    b.textarea.scrollTop = 25;
    b.textarea.listeners.keyup[0]();
    booted.document.querySelector('[data-editor-tab="b.txt"]').listeners.click[0]();
    assert.strictEqual(E.activePath(), "b.txt", "b.txt is active again");
    assert.strictEqual(b.textarea.selectionStart, N.lineOffset(b.value, 3), "b.txt keeps its own exact line");
    assert.strictEqual(b.textarea.scrollTop, 25, "b.txt keeps its own scroll");
});

check("changed files and compare rows jump to the exact line", async () => {
    const booted = bootEditor();
    const E = booted.window.GBEditorChanges;
    const N = booted.window.GBEditorNav;
    E.boot();
    booted.window.vibeOpenFile("a.txt");
    await flush();
    const a = E.buffers["a.txt"];
    const edited = "one\nTWO\nthree\nFOUR\nfive";
    a.textarea.value = edited;
    a.textarea.listeners.input[0]();

    const rows = booted.document.getElementById("editor-changed-list").children;
    assert.strictEqual(rows.length, 1, "the dirty file is listed");
    rows[0].listeners.click[0]();
    assert.strictEqual(a.textarea.selectionStart, N.lineOffset(edited, 2), "row opens line 2");
    assert.strictEqual(booted.document.getElementById("editor-change-position").textContent,
        "Line 2 · change 1 of 2", "the ordinal is exact");

    E.stepChange(1);
    assert.strictEqual(a.textarea.selectionStart, N.lineOffset(edited, 4), "next change is line 4");
    assert.strictEqual(booted.document.getElementById("editor-change-position").textContent,
        "Line 4 · change 2 of 2", "the ordinal follows the caret");
    E.stepChange(1);
    assert.strictEqual(a.textarea.selectionStart, N.lineOffset(edited, 2), "next change wraps");
    E.stepChange(-1);
    assert.strictEqual(a.textarea.selectionStart, N.lineOffset(edited, 4), "previous change wraps");

    const compare = booted.document.querySelector("[data-editor-compare]");
    compare.listeners.click[0]();
    const overlay = booted.container.querySelector(".editor-compare");
    const body = overlay.querySelector("[data-editor-compare-body]");
    const target = body.querySelectorAll(".editor-diff-line")
        .filter((row) => row.getAttribute("data-line") === "4")[0];
    assert(target, "the compare row names its line");
    body.listeners.click[0]({ target });
    assert.strictEqual(overlay.hidden, true, "compare closes after navigation");
    assert.strictEqual(a.textarea.selectionStart, N.lineOffset(edited, 4), "compare returns to line 4");

    a.textarea.focus();
    booted.listeners.keydown[0]({ altKey: true, key: "ArrowDown", preventDefault() {} });
    assert.strictEqual(a.textarea.selectionStart, N.lineOffset(edited, 2), "Alt+Down wraps to the next change");
    booted.listeners.keydown[0]({ altKey: true, key: "ArrowUp", preventDefault() {} });
    assert.strictEqual(a.textarea.selectionStart, N.lineOffset(edited, 4), "Alt+Up goes back");
});

check("opening a file can land on a requested line", async () => {
    const booted = bootEditor();
    const E = booted.window.GBEditorChanges;
    const N = booted.window.GBEditorNav;
    E.boot();
    booted.window.vibeOpenFile("b.txt", 3);
    await flush();
    const b = E.buffers["b.txt"];
    assert(b, "b.txt opened");
    assert.strictEqual(b.textarea.selectionStart, N.lineOffset(b.value, 3), "line 3 is selected");
    assert.strictEqual(booted.document.getElementById("editor-change-position").textContent, "Line 3 · No changes");
    booted.window.vibeOpenFile("b.txt", 2);
    await flush();
    assert.strictEqual(b.textarea.selectionStart, N.lineOffset(b.value, 2), "an open tab also honours the line");
});

check("all locales and the page load the navigation contract", () => {
    for (const locale of LOCALES) {
        const catalog = repo(`botlib/locales/${locale}/suite-system.ftl`);
        for (const key of ["editor-change-line", "editor-change-index"]) {
            assert(catalog.indexOf(key + " =") !== -1, `${locale} carries ${key}`);
        }
    }
    const page = src("editor.html");
    const order = ["03b_editor_diff.js", "03c_editor_nav.js", "04_editor_changes.js", "04b_editor_navigation.js"];
    let previous = -1;
    for (const file of order) {
        const at = page.indexOf(file);
        assert(at !== -1, `${file} is loaded`);
        assert(at > previous, `${file} loads in order`);
        previous = at;
    }
    const changes = src("editor/modules/04_editor_changes.js");
    assert(changes.indexOf("rememberPosition") !== -1, "tab switching remembers the caret");
    assert(changes.indexOf("restorePosition") !== -1, "tab switching restores the caret");
    assert(changes.indexOf("closest(\".editor-diff-line\")") !== -1, "compare rows navigate");
    assert(changes.indexOf("openVibe(path, line)") !== -1, "opening accepts a line");
    assert(changes.indexOf("rememberCaret") !== -1, "caret events are recorded");
    assert(changes.indexOf('aria-keyshortcuts", "Alt+ArrowDown') !== -1, "the toolbar names its shortcut");
    assert(changes.indexOf('aria-keyshortcuts", "Alt+Shift+C') !== -1, "Compare names its shortcut");
    const navigation = src("editor/modules/04b_editor_navigation.js");
    assert(navigation.indexOf('event.key !== "ArrowDown"') !== -1, "Alt+ArrowDown steps changes");
    assert(navigation.indexOf("event.shiftKey") !== -1, "Alt+Shift+C opens the comparison");
    const ask = src("editor/editor-ask.js");
    assert(ask.indexOf('.editor-file-pane:not([hidden]) .editor-file-textarea') !== -1,
        "Chat context reads the active pane only");
});

(async () => {
    for (const item of checks) await item.run();
    console.log(`issue #3495 offline: PASS (${checks.length} checks)`);
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
