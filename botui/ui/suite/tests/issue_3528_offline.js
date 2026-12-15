#!/usr/bin/env node
"use strict";

// #3528 — offline contract check for the POS fast paths. It drives the shipped
// pos.js + pos-recovery.js through a tiny DOM: exact-SKU scanning, typed and
// undone cart corrections, reload recovery, and the client_reference that keeps
// a retried confirmation from recording a second sale. No server or network.

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const SUITE = path.resolve(__dirname, "..");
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
    { id: "p-amer", sku: "AMER", name: "Cafe Americano", price: 3, stock: 5, category: "drink" },
    { id: "p-caf", sku: "CAF", name: "Cafe", price: 4.5, stock: 5, category: "drink" },
    { id: "p-latte", sku: "LATTE", name: "Cafe Latte", price: 5, stock: 5, category: "drink" },
];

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

function testExactScan() {
    const booted = bootPos();
    return flush().then(() => {
        const app = booted.app;
        booted.document.getElementById("posSearch").value = "CAF";
        app.submitScan();
        assert.strictEqual(app.state.cart.length, 1, "the scanned code adds one line");
        assert.strictEqual(app.state.cart[0].id, "p-caf", "the exact SKU wins over the first visible match");
        booted.document.getElementById("posSearch").value = "999";
        const before = app.state.cart.length;
        app.submitScan();
        assert.strictEqual(app.state.cart.length, before, "an unknown code adds nothing");
        assert(/999/.test(booted.document.getElementById("pos-live-status").textContent), "the miss is announced");
    });
}

function testCorrectionAndUndo() {
    const booted = bootPos();
    return flush().then(() => {
        const app = booted.app;
        app.addToCart("p-caf");
        app.setQty("p-caf", "3");
        assert.strictEqual(app.state.cart[0].qty, 3, "a typed quantity is accepted");
        assert.strictEqual(booted.document.getElementById("cart-total").textContent, "$13.50", "the total follows the typed quantity");
        app.removeFromCart("p-caf");
        assert.strictEqual(app.state.cart.length, 0, "removing empties the cart");
        app.undoCart();
        assert.strictEqual(app.state.cart.length, 1, "undo restores the removed line");
        assert.strictEqual(app.state.cart[0].qty, 3, "undo restores its quantity");
        app.undoCart();
        assert.strictEqual(app.state.cart[0].qty, 1, "a second undo steps back one more change");
        app.setQty("p-caf", "0");
        assert.strictEqual(app.state.cart.length, 0, "zero removes the line");
        app.undoCart();
        assert.strictEqual(app.state.cart.length, 1, "undo restores a zeroed line");
    });
}

function testPersistence() {
    const store = new Store();
    const first = bootPos({ store });
    return flush().then(() => {
        first.app.addToCart("p-caf");
        first.app.setQty("p-caf", "2");
        const saved = JSON.parse(store.getItem(KEY) || "null");
        assert(saved, "the cart is written to session storage");
        assert.strictEqual(saved.cart[0].qty, 2);
        const second = bootPos({ store });
        return flush().then(() => {
            assert.strictEqual(second.app.state.cart.length, 1, "a reload restores the cart");
            assert.strictEqual(second.app.state.cart[0].qty, 2, "the restored quantity survives");
        });
    });
}

function testRecoveredSale() {
    const store = new Store();
    const checkout = {
        version: 1,
        cart: [{ id: "p-caf", name: "Cafe", price: 4.5, qty: 2 }],
        pendingOrder: {
            order: { items: [{ product_id: "p-caf", quantity: 2, unit_price: "4.50" }], total: 9, client_reference: "ref-9" },
            at: 1,
        },
        checkoutReference: "ref-9",
        paymentMethod: "card",
    };
    store.setItem(KEY, JSON.stringify(checkout));
    const booted = bootPos({
        store,
        orders: [{ id: "ord-9", total: "9.00", client_reference: "ref-9", payment_method: "card" }],
    });
    return flush(14).then(() => {
        const lookedUp = booted.calls.filter((call) => /client_reference=ref-9/.test(call.url));
        assert(lookedUp.length > 0, "recovery asks for the exact reference, not a total");
        assert.strictEqual(booted.app.state.cart.length, 0, "a recovered sale clears the cart");
        assert.strictEqual(booted.store.getItem(KEY), null, "the cleared cart is no longer persisted");
        assert.strictEqual(booted.document.getElementById("pos-receipt").hidden, false, "the recovered sale shows a receipt");
    });
}

function testOrderReference() {
    const booted = bootPos();
    return flush().then(() => {
        const app = booted.app;
        app.addToCart("p-caf");
        const first = app.buildOrder();
        const second = app.buildOrder();
        assert(first.client_reference, "the order carries a recovery key");
        assert.strictEqual(first.client_reference, second.client_reference, "the same cart reuses its key");
        return app.confirmOrder().then(() => {
            const posted = booted.calls.filter((call) => /\/api\/pos\/orders$/.test(call.url) && call.request.method === "POST")[0];
            const body = JSON.parse(posted.request.body);
            assert.strictEqual(body.client_reference, first.client_reference, "the posted order uses the same key");
            assert.strictEqual(app.state.cart.length, 0, "a confirmed sale clears the cart");
        });
    });
}

function testPendingLockAndShortcuts() {
    const booted = bootPos();
    return flush().then(() => {
        const app = booted.app;
        const search = booted.document.getElementById("posSearch");
        booted.document._listeners.keydown[0]({ key: "F2", target: booted.document.body, preventDefault() {} });
        assert.strictEqual(search.focused, true, "F2 focuses the scan field");
        booted.document._listeners.keydown[0]({ key: "7", target: booted.document.body, preventDefault() {} });
        assert.strictEqual(search.value, "7", "a scan fired outside the field lands there");
        const card = new E("div");
        card.setAttribute("role", "button");
        let prevented = false;
        booted.document._listeners.keydown[0]({ key: " ", target: card, preventDefault() { prevented = true; } });
        assert.strictEqual(prevented, false, "buttons and role=button cards keep their own Space/Enter handling");
        app.addToCart("p-caf");
        app.state.pendingOrder = { order: { client_reference: "ref-lock", total: 4.5 }, at: 1 };
        const before = app.state.cart.length;
        app.addToCart("p-amer");
        assert.strictEqual(app.state.cart.length, before, "a pending sale locks cart changes");
        assert(/pending|Check/.test(booted.document.getElementById("pos-live-status").textContent), "the lock is explained");
    });
}

async function main() {
    await testExactScan();
    await testCorrectionAndUndo();
    await testPersistence();
    await testRecoveredSale();
    await testOrderReference();
    await testPendingLockAndShortcuts();
    console.log("issue #3528 offline: PASS (exact scan, typed quantity, undo, restore, reference recovery)");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
