#!/usr/bin/env node
"use strict";

/*
 * #4023 — editing a quantity must never round, cap or remove the line silently.
 *
 * Offline contract for the shipped POS modules: pos.js (render/confirm),
 * pos-quantity.js (validation) and pos-recovery.js (undo/persistence). A tiny
 * DOM and a fetch stub stand in for the browser; no server or network is used.
 *
 *   1. 2.9, 8, blank, -1 and a non-number all keep the committed 3 units,
 *      $12.00, the stored recovery record and the inline line.
 *   2. The invalid input is announced with the item name and the 1–5 range,
 *      marked aria-invalid, and Confirm is refused while the edit is open.
 *   3. Escape restores the committed value and clears the inline error.
 *   4. A valid 4 commits $16.00 once; one Undo returns to 3.
 *   5. An explicit 0 still removes the line, announced, and Undo restores it.
 *   6. An invalid entry adds no undo step (one Undo steps back before it).
 *   7. A stock change while editing narrows the accepted range.
 *   8. The template wires input/change/Escape and all ten catalogs carry the copy.
 *
 * Run: node botui/ui/suite/tests/issue_4023_pos_quantity_edit_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const KEY = "gb-pos-cart-recovery";

function src(relative) { return fs.readFileSync(path.join(SUITE, relative), "utf8"); }
function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 10); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}
function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

class E {
    constructor(tag) {
        this.tagName = String(tag || "div").toUpperCase();
        this.attributes = {};
        this.className = "";
        this.children = [];
        this.listeners = {};
        this.value = "";
        this.textContent = "";
        this.disabled = false;
        this.hidden = false;
        this.focused = false;
        this.style = {};
        this.classList = {
            _o: this,
            add(name) { this._o.className = (String(this._o.className) + " " + name).trim(); },
            remove(name) { this._o.className = (" " + this._o.className + " ").replace(" " + name + " ", " ").trim(); },
            toggle(name, force) {
                const on = force === undefined ? !this.contains(name) : Boolean(force);
                if (on) this.add(name); else this.remove(name);
            },
            contains(name) { return (" " + this._o.className + " ").indexOf(" " + name + " ") !== -1; },
        };
    }
    setAttribute(name, value) { this.attributes[name] = String(value); if (name === "id") this.id = String(value); }
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; }
    removeAttribute(name) { delete this.attributes[name]; }
    addEventListener(type, handler) { (this.listeners[type] = this.listeners[type] || []).push(handler); }
    appendChild(child) { child.parentNode = this; this.children.push(child); return child; }
    focus() { this.focused = true; }
    select() { this.selected = true; }
    click() { const e = { target: this, currentTarget: this, preventDefault() {}, stopPropagation() {} }; (this.listeners.click || []).forEach((h) => h(e)); }
    querySelector() { return null; }
    querySelectorAll() { return []; }
    get innerHTML() { return this.textContent; }
    set innerHTML(value) { this.textContent = String(value); }
}

function makeDocument() {
    const ids = {};
    const doc = {
        readyState: "complete",
        body: new E("body"),
        _listeners: {},
        createElement(tag) { return new E(tag); },
        getElementById(id) { return ids[id] || null; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        addEventListener(type, handler) { (doc._listeners[type] = doc._listeners[type] || []).push(handler); },
        register(id, element) { element.id = id; element.setAttribute("id", id); ids[id] = element; return element; },
    };
    return doc;
}

class Store {
    constructor() { this.map = new Map(); }
    getItem(key) { return this.map.has(key) ? this.map.get(key) : null; }
    setItem(key, value) { this.map.set(key, String(value)); }
    removeItem(key) { this.map.delete(key); }
}

const PRODUCTS = [
    { id: "p-amer", sku: "AMER", name: "Cafe Americano", price: 4, stock: 5, category: "drink" },
    { id: "p-caf", sku: "CAF", name: "Cafe", price: 4.5, stock: 5, category: "drink" },
    { id: "p-latte", sku: "LATTE", name: "Cafe Latte", price: 5, stock: 5, category: "drink" },
];

function lineNodes(doc, id) {
    ["pos-qty-", "pos-qty-hint-", "pos-qty-error-"].forEach((prefix, index) => {
        if (doc.getElementById(prefix + id)) return;
        doc.register(prefix + id, new E(index === 0 ? "input" : index === 1 ? "span" : "p"));
    });
    return {
        input: doc.getElementById("pos-qty-" + id),
        hint: doc.getElementById("pos-qty-hint-" + id),
        error: doc.getElementById("pos-qty-error-" + id),
    };
}

function bootPos(options) {
    const settings = options || {};
    const document = makeDocument();
    const root = new E("div");
    root.setAttribute("data-gb-app", "pos");
    const names = ["posSearch", "posTaxRate", "pos-grid", "pos-categories", "cart-items",
        "cart-count", "cart-subtotal", "cart-tax", "cart-total", "pos-confirm",
        "pos-live-status", "pos-undo", "pos-receipt", "pos-sample-toggle",
        "pos-sample-banner", "pos-sample-state", "pos-ask-chat", "pos-chat-host"];
    names.forEach((id) => document.register(id, new E(id.indexOf("posSearch") === 0 || id === "posTaxRate" ? "input" : "div")));
    document.getElementById("pos-confirm").disabled = true;
    document.getElementById("pos-undo").disabled = true;
    const taxLabel = new E("span");
    taxLabel.setAttribute("data-i18n", "pos-tax");
    taxLabel.textContent = "Tax";
    document.querySelector = (selector) => {
        if (selector === '[data-gb-app="pos"]') return root;
        if (selector.indexOf('[data-i18n="pos-tax"]') !== -1 || selector.indexOf(".pos-tax-label") !== -1) return taxLabel;
        return null;
    };
    const calls = [];
    const store = settings.store || new Store();
    const products = settings.products || PRODUCTS;
    const orders = settings.orders || [];
    const sandbox = {
        document,
        console: { log() {}, warn() {}, error() {} },
        localStorage: new Store(),
        sessionStorage: store,
        setTimeout(callback) { if (callback) callback(); return 0; },
        clearTimeout() {},
        Intl,
        fetch(url, request) {
            calls.push({ url: String(url), request: request || {} });
            if (/\/api\/pos\/products$/.test(url)) return Promise.resolve({ ok: true, json: async () => products });
            if (/\/api\/pos\/orders\?client_reference=/.test(url)) return Promise.resolve({ ok: true, json: async () => orders });
            if (/\/api\/pos\/orders$/.test(url)) {
                if ((request || {}).method === "POST") {
                    const body = JSON.parse((request || {}).body || "{}");
                    return Promise.resolve({ ok: true, json: async () => Object.assign({ id: "ord-new" }, body) });
                }
                return Promise.resolve({ ok: true, json: async () => orders });
            }
            return Promise.resolve({ ok: true, json: async () => [] });
        },
    };
    sandbox.window = sandbox;
    sandbox.gbT = t;
    const context = vm.createContext(sandbox);
    vm.runInContext(src("pos/pos.js"), context, { filename: "pos/pos.js" });
    vm.runInContext(src("pos/pos-quantity.js"), context, { filename: "pos/pos-quantity.js" });
    vm.runInContext(src("pos/pos-recovery.js"), context, { filename: "pos/pos-recovery.js" });
    return { app: sandbox.PosApp, document, store, calls };
}

async function committedThree() {
    const booted = bootPos();
    await flush();
    const nodes = lineNodes(booted.document, "p-amer");
    booted.app.addToCart("p-amer");
    booted.app.setQty("p-amer", "3");
    assert.strictEqual(booted.app.state.cart[0].qty, 3, "the line starts with three units");
    assert.strictEqual(booted.document.getElementById("cart-total").textContent, "$12.00",
        "three units at $4.00 total $12.00");
    return { booted, nodes, app: booted.app, doc: booted.document };
}

async function testInvalidEntries() {
    const { booted, nodes, app, doc } = await committedThree();
    const saved = booted.store.getItem(KEY);
    const total = doc.getElementById("cart-total").textContent;
    const cases = [
        ["2.9", /whole number from 1 to 5/],
        ["8", /whole number from 1 to 5/],
        ["", /enter a quantity from 1 to 5/],
        ["-1", /whole number from 1 to 5/],
        ["abc", /whole number from 1 to 5/],
    ];
    for (const [value, pattern] of cases) {
        app.previewQty("p-amer", value);
        app.setQty("p-amer", value);
        assert.strictEqual(app.state.cart.length, 1, `"${value}" keeps the cart line`);
        assert.strictEqual(app.state.cart[0].qty, 3, `"${value}" keeps the committed three units`);
        assert.strictEqual(doc.getElementById("cart-total").textContent, total, `"${value}" keeps the $12.00 total`);
        assert.strictEqual(booted.store.getItem(KEY), saved, `"${value}" leaves the recovery record untouched`);
        assert.strictEqual(nodes.input.getAttribute("aria-invalid"), "true", `"${value}" marks the input invalid`);
        assert.strictEqual(nodes.hint.textContent, "Qty 1–5", `"${value}" shows the allowed range`);
        assert(pattern.test(nodes.error.textContent), `"${value}" explains the accepted range: ${nodes.error.textContent}`);
        assert(/Cafe Americano/.test(nodes.error.textContent), `"${value}" names the item`);
        assert(/still has 3/.test(nodes.error.textContent), `"${value}" states the committed quantity`);
        assert.strictEqual(app.hasPendingQtyEdit(), true, `"${value}" stays an unresolved edit`);

        await app.confirmOrder();
        const posts = booted.calls.filter((c) => /\/api\/pos\/orders$/.test(c.url) && (c.request.method || "") === "POST");
        assert.strictEqual(posts.length, 0, `"${value}" blocks confirmation before any order is posted`);
        assert(/Fix the highlighted quantity/.test(doc.getElementById("pos-live-status").textContent),
            `"${value}" explains why confirmation was refused`);
        assert.strictEqual(app.state.cart[0].qty, 3, `"${value}" still has three units after the refused confirm`);

        app.resetQty("p-amer");
        assert.strictEqual(nodes.input.value, "3", `Escape after "${value}" restores the committed value`);
        assert.strictEqual(nodes.input.getAttribute("aria-invalid"), null, `Escape after "${value}" clears aria-invalid`);
        assert.strictEqual(nodes.error.hidden, true, `Escape after "${value}" hides the inline error`);
        assert.strictEqual(app.hasPendingQtyEdit(), false, `Escape after "${value}" resolves the edit`);
        assert.strictEqual(app.state.cart[0].qty, 3, `Escape after "${value}" keeps the three units`);
    }
}

async function testInvalidAddsNoUndoStep() {
    const { app } = await committedThree();
    app.setQty("p-amer", "8");
    app.undoCart();
    assert.strictEqual(app.state.cart[0].qty, 1,
        "one Undo after an invalid entry steps back to the state before the last valid commit");
    assert.strictEqual(app.state.cart.length, 1, "the line is still present");
}

async function testValidCommitAndUndo() {
    const { booted, app, doc } = await committedThree();
    app.setQty("p-amer", "4");
    assert.strictEqual(app.state.cart[0].qty, 4, "four commits once");
    assert.strictEqual(doc.getElementById("cart-total").textContent, "$16.00", "four units total $16.00");
    const saved = JSON.parse(booted.store.getItem(KEY) || "null");
    assert(saved && saved.cart[0].qty === 4, "the committed four units reach the recovery record");
    app.undoCart();
    assert.strictEqual(app.state.cart[0].qty, 3, "Undo restores the committed three units");
    assert.strictEqual(doc.getElementById("cart-total").textContent, "$12.00", "Undo restores the $12.00 total");
}

async function testExplicitRemoval() {
    const { booted, app, doc } = await committedThree();
    app.setQty("p-amer", "0");
    assert.strictEqual(app.state.cart.length, 0, "an explicit zero is the deliberate removal");
    assert(/Cafe Americano was removed/.test(doc.getElementById("pos-live-status").textContent),
        "the removal names the item");
    assert.strictEqual(doc.getElementById("pos-confirm").disabled, true, "an empty cart cannot be confirmed");
    assert.strictEqual(booted.store.getItem(KEY), null, "the removal clears the recovery record");
    app.undoCart();
    assert.strictEqual(app.state.cart.length, 1, "Undo restores the removed line");
    assert.strictEqual(app.state.cart[0].qty, 3, "Undo restores its three units");
}

async function testStockChangeWhileEditing() {
    const { nodes, app, doc } = await committedThree();
    const product = app.state.products.find((p) => p.id === "p-amer");
    product.stock = 2;
    app.previewQty("p-amer", "3");
    app.setQty("p-amer", "3");
    assert.strictEqual(app.state.cart[0].qty, 3, "the committed line is not clamped by the new stock");
    assert.strictEqual(nodes.hint.textContent, "Qty 1–2", "the range follows the current stock");
    assert(/from 1 to 2/.test(nodes.error.textContent), "the error states the narrowed range");
    assert.strictEqual(app.hasPendingQtyEdit(), true, "the over-stock edit stays unresolved");
    app.setQty("p-amer", "2");
    assert.strictEqual(app.state.cart[0].qty, 2, "a value inside the new range commits");
    app.updateQty("p-amer", 1);
    assert.strictEqual(app.state.cart[0].qty, 2, "the increase control does not exceed stock");
    assert(/Only 2 in stock for Cafe Americano/.test(doc.getElementById("pos-live-status").textContent),
        "the stock limit is announced instead of silently capped");
}

function testTemplateAndCatalogs() {
    const pos = src("pos/pos.js");
    assert(pos.indexOf('oninput="PosApp.previewQty') !== -1, "the quantity input validates while typing");
    assert(pos.indexOf('onchange="PosApp.setQty') !== -1, "the quantity input commits on change/blur");
    assert(pos.indexOf("PosApp.resetQty") !== -1, "the quantity input lets Escape restore the committed value");
    assert(pos.indexOf('aria-describedby="pos-qty-hint-') !== -1, "the input points at the inline range");
    assert(!/Math\.floor\(Number\(value\)\)/.test(pos), "the old flooring coercion is gone");

    const html = src("pos/pos.html");
    const order = ["/suite/pos/pos.js", "/suite/pos/pos-quantity.js", "/suite/pos/pos-recovery.js"]
        .map((needle) => html.indexOf(needle));
    assert(order[0] !== -1 && order[1] > order[0] && order[2] > order[1],
        "the page loads the quantity module after pos.js and before recovery");

    const catalogs = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    const keys = ["pos-qty-range", "pos-qty-invalid", "pos-qty-blank", "pos-qty-removed",
        "pos-qty-restored", "pos-qty-confirm-blocked", "pos-qty-stock-limit"];
    catalogs.forEach((locale) => {
        const file = path.join(ROOT, "botlib/locales", locale, "ui-app-workflows.ftl");
        const text = fs.readFileSync(file, "utf8");
        keys.forEach((key) => {
            assert(new RegExp("^" + key + "\\s*=", "m").test(text), `${locale} translates ${key}`);
        });
    });
}

async function main() {
    await testInvalidEntries();
    await testInvalidAddsNoUndoStep();
    await testValidCommitAndUndo();
    await testExplicitRemoval();
    await testStockChangeWhileEditing();
    testTemplateAndCatalogs();
    console.log("issue #4023 offline: PASS (invalid entries keep committed line/total/undo/recovery; valid commit + undo; explicit removal; stock change; 10 catalogs)");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
