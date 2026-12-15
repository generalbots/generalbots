#!/usr/bin/env node
"use strict";

// #4022 — offline regression: sample mode owns its own basket. It drives the
// shipped pos.js + pos-recovery.js through a small DOM and a fake transport:
// entering the demo starts empty, leaving restores the working cart, totals,
// payment and undo history, and no demo line, undo step, reference or storage
// entry can reach a normal checkout. A pending sale cannot be switched away
// from, and Confirm refuses demo provenance. No server is involved.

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
    querySelector() { return null; }
    get innerHTML() { return this.textContent; }
    set innerHTML(value) { this.textContent = String(value); }
}

class Store {
    constructor() { this.map = new Map(); }
    getItem(key) { return this.map.has(key) ? this.map.get(key) : null; }
    setItem(key, value) { this.map.set(key, String(value)); }
    removeItem(key) { this.map.delete(key); }
}

const PRODUCTS = [
    { id: "p-amer", sku: "AMER", name: "Cafe Americano", price: 4, stock: 10, category: "drink" },
    { id: "p-caf", sku: "CAF", name: "Cafe", price: 4.5, stock: 5, category: "drink" },
];

function bootPos(options) {
    const settings = options || {};
    const document = {
        readyState: "complete",
        body: new E("body"),
        _listeners: {},
        _ids: {},
        _pays: ["cash", "card", "pix"].map((method) => {
            const button = new E("button");
            button.setAttribute("data-method", method);
            if (method === "cash") button.className = "active";
            return button;
        }),
        createElement(tag) { return new E(tag); },
        getElementById(id) { return this._ids[id] || null; },
        querySelector(selector) {
            if (selector === '[data-gb-app="pos"]') return this._root;
            if (selector.indexOf('[data-i18n="pos-tax"]') !== -1 || selector.indexOf(".pos-tax-label") !== -1) {
                return this._taxLabel;
            }
            return null;
        },
        querySelectorAll(selector) { return selector === ".pos-pay-btn" ? this._pays : []; },
        addEventListener(type, handler) { (this._listeners[type] = this._listeners[type] || []).push(handler); },
        register(id, element) { element.id = id; element.setAttribute("id", id); this._ids[id] = element; return element; },
    };
    document._root = new E("div");
    document._root.setAttribute("data-gb-app", "pos");
    document._taxLabel = new E("span");
    document._taxLabel.setAttribute("data-i18n", "pos-tax");
    document._taxLabel.textContent = "Tax";
    ["posSearch", "posTaxRate", "pos-grid", "pos-categories", "cart-items", "cart-count",
        "cart-subtotal", "cart-tax", "cart-total", "pos-confirm", "pos-live-status", "pos-undo",
        "pos-receipt", "pos-sample-toggle", "pos-sample-banner", "pos-sample-state",
        "pos-ask-chat", "pos-chat-host"].forEach((id) => {
        document.register(id, new E(id === "posSearch" || id === "posTaxRate" ? "input" : "div"));
    });
    document.getElementById("pos-confirm").disabled = true;
    document.getElementById("pos-undo").disabled = true;

    const calls = [];
    const store = settings.store || new Store();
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
            if (/\/api\/pos\/products$/.test(url)) return Promise.resolve({ ok: true, json: async () => PRODUCTS });
            if (/\/api\/pos\/orders\?client_reference=/.test(url)) return Promise.resolve({ ok: true, json: async () => orders });
            return Promise.resolve({ ok: true, json: async () => [] });
        },
    };
    sandbox.window = sandbox;
    sandbox.gbT = t;
    const context = vm.createContext(sandbox);
    vm.runInContext(src("pos/pos.js"), context, { filename: "pos/pos.js" });
    if (fs.existsSync(path.join(SUITE, "pos/pos-quantity.js"))) {
        vm.runInContext(src("pos/pos-quantity.js"), context, { filename: "pos/pos-quantity.js" });
    }
    vm.runInContext(src("pos/pos-recovery.js"), context, { filename: "pos/pos-recovery.js" });
    return { app: sandbox.PosApp, document, store, calls, pays: document._pays };
}

function posts(calls) {
    return calls.filter((call) => /\/api\/pos\/orders$/.test(call.url) && call.request.method === "POST");
}

async function testLeavingRestoresWorkingBasket() {
    const booted = bootPos();
    await flush();
    const app = booted.app;
    app.setPayment("card", booted.pays[1]);
    app.addToCart("p-amer");
    app.addToCart("p-amer");
    app.state.checkoutReference = "ref-working";
    assert.strictEqual(app.state.cart[0].qty, 2, "the working basket starts with two units");
    assert.strictEqual(booted.document.getElementById("cart-total").textContent, "$8.00");

    app.toggleSampleMode();
    assert.strictEqual(app.state.sampleMode, true, "sample mode is on");
    assert.strictEqual(app.state.cart.length, 0, "the demonstration starts from an empty basket");
    assert.strictEqual(app.state.checkoutReference, null, "the working reference is not reused by the demo");
    assert.strictEqual(booted.document.getElementById("pos-confirm").disabled, true, "demo basket cannot be confirmed");
    app.addToCart("sample-1");
    assert.strictEqual(app.state.cart.length, 1, "the demo adds its own line");
    assert.strictEqual(app.state.cart[0].sample, true, "demo lines carry provenance");
    assert.strictEqual(booted.document.getElementById("pos-confirm").disabled, true, "demo Confirm stays disabled");

    app.toggleSampleMode();
    assert.strictEqual(app.state.sampleMode, false, "sample mode is off");
    assert.strictEqual(app.state.cart.length, 1, "the working basket is restored");
    assert.strictEqual(app.state.cart[0].id, "p-amer");
    assert.strictEqual(app.state.cart[0].qty, 2, "its quantity is preserved");
    assert.strictEqual(app.state.cart[0].price, 4, "its price is preserved");
    assert.strictEqual(booted.document.getElementById("cart-total").textContent, "$8.00", "its total is preserved");
    assert.strictEqual(app.state.paymentMethod, "card", "the payment selection is preserved");
    assert.strictEqual(booted.pays[1].classList.contains("active"), true, "the card button stays selected");
    assert.strictEqual(app.state.checkoutReference, "ref-working", "the working checkout reference is restored");
    assert.strictEqual(booted.document.getElementById("pos-confirm").disabled, false, "the restored basket is confirmable");
    assert.strictEqual(booted.document.getElementById("pos-undo").disabled, false, "the pre-demo undo stack survives");
    app.undoCart();
    assert.strictEqual(app.state.cart.length, 1, "undo steps back inside the working history");
    assert.strictEqual(app.state.cart[0].qty, 1, "one working change is undone, not a demo change");
}

async function testDemoUndoNeverReachesCheckout() {
    const booted = bootPos();
    await flush();
    const app = booted.app;
    app.toggleSampleMode();
    app.addToCart("sample-1");
    app.addToCart("sample-2");
    assert.strictEqual(app.state.cart.length, 2, "the demo cart holds both samples");
    app.undoCart();
    assert.strictEqual(app.state.cart.length, 1, "undo works inside the demo");
    app.toggleSampleMode();
    assert.strictEqual(app.state.sampleMode, false);
    assert.strictEqual(app.state.cart.length, 0, "no demo line survives the exit");
    assert.strictEqual(booted.document.getElementById("pos-undo").disabled, true, "no demo undo step survives the exit");
    assert.strictEqual(booted.document.getElementById("pos-confirm").disabled, true, "Confirm is disabled");
    app.undoCart();
    assert.strictEqual(app.state.cart.length, 0, "undo after the demo restores nothing");
    assert.strictEqual(booted.document.getElementById("pos-confirm").disabled, true, "Confirm stays disabled");
    assert.strictEqual(posts(booted.calls).length, 0, "no order was posted");
}

async function testReloadDuringDemo() {
    const store = new Store();
    const running = bootPos({ store });
    await flush();
    running.app.addToCart("p-amer");
    running.app.toggleSampleMode();
    running.app.addToCart("sample-1");
    const stored = JSON.parse(store.getItem(KEY) || "null");
    assert(stored, "the working basket is still persisted during the demo");
    assert.strictEqual(stored.cart.map((line) => line.id).join(","), "p-amer", "storage never receives a demo line");

    const reloaded = bootPos({ store });
    await flush();
    assert.strictEqual(reloaded.app.state.sampleMode, false);
    assert.strictEqual(reloaded.app.state.cart.map((line) => line.id).join(","), "p-amer", "a reload during the demo restores the real basket");
    assert.strictEqual(reloaded.document.getElementById("pos-confirm").disabled, false);

    const legacy = new Store();
    legacy.setItem(KEY, JSON.stringify({
        version: 1,
        cart: [
            { id: "sample-1", name: "Sample product 1", price: 9.9, qty: 1 },
            { id: "p-caf", name: "Cafe", price: 4.5, qty: 1 },
        ],
        paymentMethod: "cash",
    }));
    const repaired = bootPos({ store: legacy });
    await flush();
    assert.strictEqual(repaired.app.state.cart.map((line) => line.id).join(","), "p-caf", "a stored demo line is never restored");
}

async function testPendingSaleBlocksTheSwitch() {
    const booted = bootPos({
        orders: [{ id: "ord-9", total: "4.00", client_reference: "ref-pending" }],
    });
    await flush();
    const app = booted.app;
    app.addToCart("p-amer");
    app.state.checkoutReference = "ref-pending";
    app.state.pendingOrder = { order: { client_reference: "ref-pending", total: 4 }, at: 1 };
    const before = booted.calls.length;
    app.toggleSampleMode();
    assert.strictEqual(app.state.sampleMode, false, "a pending sale blocks entering the demo");
    assert.strictEqual(app.state.pendingOrder.order.client_reference, "ref-pending", "the pending reference survives");
    assert.strictEqual(app.state.checkoutReference, "ref-pending", "the checkout reference survives");
    app.state.submitting = true;
    app.toggleSampleMode();
    assert.strictEqual(app.state.sampleMode, false, "a submitting order blocks the switch");
    assert.strictEqual(booted.calls.length, before, "no order request occurs during the drill");
    assert.strictEqual(posts(booted.calls).length, 0, "no sale was submitted");
    assert(/pending/i.test(booted.document.getElementById("pos-live-status").textContent), "the refusal is explained");
    await app.checkSaleStatus();
    assert.strictEqual(booted.document.getElementById("pos-receipt").hidden, false, "the recovery action still finds the sale");
    assert.strictEqual(app.state.cart.length, 0, "the recovered sale clears the cart");
    assert.strictEqual(posts(booted.calls).length, 0, "recovery only reads, it never posts");
}

async function testConfirmRefusesDemoProvenance() {
    const booted = bootPos();
    await flush();
    const app = booted.app;
    app.addToCart("p-amer");
    app.state.cart.push({ id: "sample-1", name: "Sample product 1", price: 9.9, qty: 1, sample: true });
    app.renderCart();
    assert.strictEqual(booted.document.getElementById("pos-confirm").disabled, true, "a stray demo line disables Confirm");
    await app.confirmOrder();
    assert.strictEqual(posts(booted.calls).length, 0, "Confirm never posts demo provenance");
    assert(/sample/i.test(booted.document.getElementById("pos-live-status").textContent), "the refusal is explained");
}

async function main() {
    await testLeavingRestoresWorkingBasket();
    await testDemoUndoNeverReachesCheckout();
    await testReloadDuringDemo();
    await testPendingSaleBlocksTheSwitch();
    await testConfirmRefusesDemoProvenance();
    console.log("issue #4022 offline: PASS (demo basket isolation, undo provenance, storage, pending lock, confirm guard)");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
