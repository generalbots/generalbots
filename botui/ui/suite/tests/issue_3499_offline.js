#!/usr/bin/env node
"use strict";

// #3499 — offline contract for editing a grid row with a typed diff and a
// safe cancel. The row editor must:
//   1. show a typed editor per column (bool checkbox, numeric text, JSON area);
//   2. treat the server's text values as their declared type (a "false" bool is
//      not checked);
//   3. save every changed column in ONE update request with JSON types
//      (number/bool/object/null), never as a string per column;
//   4. refuse invalid numbers/integers/JSON before touching the network;
//   5. keep the modal open when cancel is declined, and never write on cancel.
//
// Run: node botui/ui/suite/tests/issue_3499_offline.js

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "..");
const MODULES = [
    "database/modules/05a_row_editor_values.js",
    "database/modules/05_row_editor.js",
    "database/modules/05b_row_editor_save.js",
];

function load(relative) {
    return fs.readFileSync(path.join(ROOT, relative), "utf8");
}

function matchesCompound(el, selector) {
    const text = String(selector || "").trim();
    if (!text || !el || !el.tagName) return false;
    const tag = /^([a-zA-Z][\w-]*)/.exec(text);
    if (tag && el.tagName.toLowerCase() !== tag[1].toLowerCase()) return false;
    let match;
    const classes = /\.([\w-]+)/g;
    while ((match = classes.exec(text)) !== null) {
        if (!el.classList.contains(match[1])) return false;
    }
    const attrs = /\[([\w-]+)(?:="([^"]*)")?\]/g;
    while ((match = attrs.exec(text)) !== null) {
        const value = el.getAttribute(match[1]);
        if (value === null) return false;
        if (match[2] !== undefined && value !== match[2]) return false;
    }
    const nots = /:not\(\[([\w-]+)\]\)/g;
    while ((match = nots.exec(text)) !== null) {
        if (el.getAttribute(match[1]) !== null) return false;
    }
    return true;
}

function matches(el, selector) {
    const parts = String(selector || "").trim().split(/\s+/).filter(Boolean);
    if (!parts.length) return false;
    if (!matchesCompound(el, parts[parts.length - 1])) return false;
    let node = el.parentNode;
    for (let i = parts.length - 2; i >= 0; i -= 1) {
        let found = false;
        while (node && !found) {
            if (matchesCompound(node, parts[i])) found = true;
            node = node.parentNode;
        }
        if (!found) return false;
    }
    return true;
}

class El {
    constructor(tag) {
        this.tagName = String(tag || "div").toUpperCase();
        this.attributes = {};
        this.children = [];
        this.className = "";
        this.dataset = {};
        this.style = {};
        this.listeners = {};
        this.id = "";
        this.value = "";
        this.checked = false;
        this.disabled = false;
        this.readOnly = false;
        this.hidden = false;
        this.type = "";
        this.parentNode = null;
        this._text = "";
        this.classList = {
            add: (name) => { if (!this.classList.contains(name)) this.className += (this.className ? " " : "") + name; },
            remove: (name) => {
                this.className = String(this.className).split(/\s+/)
                    .filter((item) => item && item !== name).join(" ");
            },
            contains: (name) => String(this.className).split(/\s+/).indexOf(name) !== -1,
            toggle: (name, force) => {
                const on = force === undefined ? !this.classList.contains(name) : !!force;
                if (on) this.classList.add(name); else this.classList.remove(name);
            },
        };
    }
    setAttribute(name, value) {
        this.attributes[name] = String(value);
        if (name === "id") this.id = String(value);
        if (name === "class") this.className = String(value);
    }
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; }
    removeAttribute(name) { delete this.attributes[name]; }
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); }
    dispatchEvent(event) {
        (this.listeners[event.type] || []).slice().forEach((fn) => fn(event));
        return true;
    }
    appendChild(child) { child.parentNode = this; this.children.push(child); return child; }
    insertBefore(child, reference) {
        child.parentNode = this;
        const index = reference ? this.children.indexOf(reference) : -1;
        if (index === -1) this.children.push(child); else this.children.splice(index, 0, child);
        return child;
    }
    focus() { this.focused = true; }
    querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
    querySelectorAll(selector) {
        const found = [];
        const visit = (node) => {
            if (!node.children) return;
            node.children.forEach((child) => {
                if (matches(child, selector)) found.push(child);
                visit(child);
            });
        };
        visit(this);
        return found;
    }
    get textContent() {
        if (this._text) return this._text;
        return this.children.map((child) => child.textContent).join("");
    }
    set textContent(value) { this._text = String(value == null ? "" : value); this.children = []; }
    get innerHTML() { return this._html || ""; }
    set innerHTML(value) { this._html = String(value || ""); this.children = []; }
}

function makeDocument() {
    const all = {};
    const register = (id, el) => { all[id] = el; return el; };
    const modal = register("db-cell-edit-modal", new El("div"));
    modal.style.display = "none";
    const body = register("db-row-edit-body", new El("div"));
    modal.appendChild(body);
    const stale = register("db-stale-banner", new El("div"));
    stale.hidden = true;
    const save = new El("button");
    save.className = "db-save-btn";
    modal.appendChild(save);
    const doc = {
        readyState: "complete",
        body: new El("body"),
        createElement: (tag) => new El(tag),
        createTextNode: (text) => ({ nodeType: 3, textContent: String(text) }),
        addEventListener: () => {},
        getElementById: (id) => {
            if (all[id]) return all[id];
            const visit = (node) => {
                if (node.children) {
                    for (const child of node.children) {
                        if (child.id === id) return child;
                        const nested = visit(child);
                        if (nested) return nested;
                    }
                }
                return null;
            };
            return visit(modal);
        },
    };
    return { doc, modal, body, stale, save };
}

function makeEnv() {
    const dom = makeDocument();
    const calls = [];
    let currentRow = null;
    const DB = {
        API: "/api/database",
        currentTable: "items",
        pkColumn: "id",
        columns: [],
        rows: [],
        typeMap: {},
        rowPk: null,
        rowEditIndex: null,
        rowEditSnapshot: null,
        rowEditSaving: false,
        isNumericType: (name) => /int|numeric|decimal|float|double|real|serial|money/
            .test(String(DB.typeMap[name] || "").toLowerCase()),
        typeOf: (name) => String(DB.typeMap[name] || "").toLowerCase(),
        isPK: (name) => name === "id",
        isNullable: (name) => {
            const col = DB.columns.find((item) => item.name === name);
            return !col || col.nullable !== false;
        },
        fetchJson: async (url, opts) => {
            calls.push({ url, opts: opts || {} });
            if (url.indexOf("/data") !== -1) {
                return { rows: currentRow ? [currentRow] : [], total: 1, pk_column: "id" };
            }
            return { success: true, message: "ok" };
        },
        loadTableData: () => Promise.resolve(),
    };
    const DBApp = { explainField: () => {} };
    const confirmations = [];
    const sandbox = {
        window: null,
        document: dom.doc,
        DB,
        DBApp,
        CSS: { escape: (value) => String(value) },
        Event: class Event {
            constructor(type, init) { this.type = type; this.bubbles = !!(init && init.bubbles); }
        },
        gbT: (key, fallback, params) => {
            let text = fallback === undefined ? key : String(fallback);
            Object.keys(params || {}).forEach((name) => {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
            return text;
        },
        GBModal: {
            confirm: (message, title, callback) => confirmations.push({ message, title, callback }),
            alert: () => {},
        },
        GBToasts: { show: () => {} },
        console,
        setTimeout,
        clearTimeout,
        Promise,
    };
    sandbox.window = sandbox;
    MODULES.forEach((relative) => {
        vm.runInContext(load(relative), vm.createContext(sandbox), { filename: relative });
    });
    function reset(columns, row) {
        DB.columns = columns;
        DB.typeMap = {};
        columns.forEach((col) => { DB.typeMap[col.name] = col.data_type; });
        DB.rows = [row];
        currentRow = Object.assign({}, row);
        DB.rowEditIndex = null;
        DB.rowEditSnapshot = null;
        DB.rowEditSaving = false;
        calls.length = 0;
        confirmations.length = 0;
        dom.modal.style.display = "none";
        dom.body.innerHTML = "";
        dom.stale.hidden = true;
    }
    function field(name) {
        return dom.modal.querySelector('[data-col="' + name + '"].db-diff-row [data-edit-col="' + name + '"]');
    }
    function nullToggle(name) {
        return dom.modal.querySelector('[data-col="' + name + '"].db-diff-row [data-null-col="' + name + '"]');
    }
    return { dom, DB, DBApp, calls, confirmations, reset, field, nullToggle, setCurrent: (row) => { currentRow = row; } };
}

const COLUMNS = [
    { name: "id", data_type: "UUID", nullable: false },
    { name: "name", data_type: "VARCHAR(255)", nullable: false },
    { name: "price", data_type: "NUMERIC(10,2)", nullable: true },
    { name: "active", data_type: "BOOLEAN", nullable: false },
    { name: "meta", data_type: "JSONB", nullable: true },
];
const ROW = { id: "1", name: "old", price: "10.50", active: "false", meta: '{"a":1}' };

async function testTypedDiffAndAtomicSave() {
    const env = makeEnv();
    env.reset(COLUMNS, ROW);
    env.DBApp.openRowEditor(0);
    assert.strictEqual(env.DB.rowEditSnapshot.id, "1");
    assert.strictEqual(env.dom.modal.style.display, "flex");
    assert.strictEqual(env.field("active").checked, false, "a text 'false' bool must be unchecked");
    assert.strictEqual(env.field("price").value, "10.50");
    assert.strictEqual(env.field("meta").value, '{"a":1}');

    env.field("name").value = "new";
    env.field("price").value = "12.5";
    env.field("active").checked = true;
    env.field("meta").value = '{"b":2}';

    await env.DBApp.saveRowEdit();

    const writes = env.calls.filter((call) => call.opts && call.opts.method === "PUT");
    assert.strictEqual(writes.length, 1, "all changes must use one atomic update");
    assert.ok(/\/table\/items\/row$/.test(writes[0].url), "must PUT the row endpoint: " + writes[0].url);
    const body = JSON.parse(writes[0].opts.body);
    assert.strictEqual(body.pk_value, "1");
    assert.strictEqual(body.data.name, "new");
    assert.strictEqual(body.data.price, 12.5, "numeric values must be typed");
    assert.strictEqual(body.data.active, true, "boolean values must be typed");
    assert.deepStrictEqual(body.data.meta, { b: 2 }, "JSON values must be typed");
    assert.deepStrictEqual(Object.keys(body.data).sort(), ["active", "meta", "name", "price"]);
    assert.strictEqual(env.dom.modal.style.display, "none");
}

async function testInvalidNumberDoesNotWrite() {
    const env = makeEnv();
    env.reset(COLUMNS, ROW);
    env.DBApp.openRowEditor(0);
    env.field("price").value = "not-a-number";
    await env.DBApp.saveRowEdit();
    assert.strictEqual(env.calls.filter((call) => call.opts && call.opts.method === "PUT").length, 0);
    assert.strictEqual(env.dom.modal.style.display, "flex", "invalid input keeps the editor open");
    const errorBox = env.dom.body.querySelector("#db-diff-errors");
    assert.ok(errorBox && errorBox.hidden === false, "validation message must be visible");
    assert.ok(errorBox.textContent.indexOf("price must be a number") !== -1, errorBox.textContent);
    assert.strictEqual(env.field("price").getAttribute("aria-invalid"), "true");
}

async function testWholeNumberAndJsonValidation() {
    const env = makeEnv();
    const columns = COLUMNS.concat([{ name: "qty", data_type: "INTEGER", nullable: false }]);
    env.reset(columns, Object.assign({ qty: "1" }, ROW));
    env.DBApp.openRowEditor(0);
    env.field("qty").value = "1.5";
    await env.DBApp.saveRowEdit();
    assert.strictEqual(env.calls.filter((call) => call.opts && call.opts.method === "PUT").length, 0);
    assert.ok(env.dom.body.querySelector("#db-diff-errors").textContent.indexOf("whole number") !== -1);

    env.field("qty").value = "2";
    env.field("meta").value = "{oops";
    await env.DBApp.saveRowEdit();
    assert.strictEqual(env.calls.filter((call) => call.opts && call.opts.method === "PUT").length, 0);
    assert.ok(env.dom.body.querySelector("#db-diff-errors").textContent.indexOf("valid JSON") !== -1);
}

async function testJsonScalarsKeepJsonMeaning() {
    const env = makeEnv();
    env.reset(COLUMNS, Object.assign({}, ROW, { meta: "null" }));
    env.DBApp.openRowEditor(0);
    await env.DBApp.saveRowEdit();
    assert.strictEqual(env.calls.filter((call) => call.opts && call.opts.method === "PUT").length, 0,
        "an untouched JSON null must not become SQL NULL");

    env.DBApp.openRowEditor(0);
    env.field("meta").value = '"hello"';
    await env.DBApp.saveRowEdit();
    const writes = env.calls.filter((call) => call.opts && call.opts.method === "PUT");
    assert.strictEqual(writes.length, 1);
    assert.strictEqual(JSON.parse(writes[0].opts.body).data.meta, '"hello"',
        "a JSON string scalar must be sent as JSON text");
}

async function testStaleRowIsNotOverwritten() {
    const env = makeEnv();
    env.reset(COLUMNS, ROW);
    env.DBApp.openRowEditor(0);
    env.field("name").value = "mine";
    env.setCurrent(Object.assign({}, ROW, { name: "theirs" }));
    await env.DBApp.saveRowEdit();
    assert.strictEqual(env.calls.filter((call) => call.opts && call.opts.method === "PUT").length, 0,
        "a stale row must not be overwritten");
    assert.strictEqual(env.DB.rowEditSnapshot.name, "theirs", "the before values must refresh");
    assert.strictEqual(env.dom.stale.hidden, false, "the stale banner must explain the conflict");
    assert.strictEqual(env.field("name").value, "mine", "the user's edit must be preserved");
}

async function testTypedNullAndCancel() {
    const env = makeEnv();
    env.reset(COLUMNS, ROW);
    env.DBApp.openRowEditor(0);
    env.field("name").value = "changed";
    env.DBApp.hideCellEdit();
    assert.strictEqual(env.confirmations.length, 1, "dirty cancel must ask for confirmation");
    assert.strictEqual(env.dom.modal.style.display, "flex", "declining the dialog keeps the editor open");
    env.confirmations[0].callback();
    assert.strictEqual(env.dom.modal.style.display, "none");
    assert.strictEqual(env.calls.filter((call) => call.opts && call.opts.method === "PUT").length, 0);

    env.DBApp.openRowEditor(0);
    env.nullToggle("price").checked = true;
    await env.DBApp.saveRowEdit();
    const writes = env.calls.filter((call) => call.opts && call.opts.method === "PUT");
    assert.strictEqual(writes.length, 1);
    assert.strictEqual(JSON.parse(writes[0].opts.body).data.price, null);
}

(async function run() {
    const tests = [
        ["typed diff and one atomic update", testTypedDiffAndAtomicSave],
        ["invalid number blocks the write", testInvalidNumberDoesNotWrite],
        ["integer and JSON validation", testWholeNumberAndJsonValidation],
        ["JSON scalars keep JSON meaning", testJsonScalarsKeepJsonMeaning],
        ["stale row blocks overwrite", testStaleRowIsNotOverwritten],
        ["typed NULL and safe cancel", testTypedNullAndCancel],
    ];
    let passed = 0;
    for (const [name, fn] of tests) {
        try {
            await fn();
            passed += 1;
            console.log("  \u2713 " + name);
        } catch (error) {
            console.log("  \u2717 " + name + " \u2014 " + error.message);
            process.exitCode = 1;
        }
    }
    console.log("\nTotal: " + tests.length + "  Pass: " + passed + "  Fail: " + (tests.length - passed));
})();
