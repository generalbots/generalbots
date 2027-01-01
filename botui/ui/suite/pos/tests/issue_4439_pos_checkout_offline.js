#!/usr/bin/env node
"use strict";

/*
 * #4439 — POS checkout conflict, stock and retry behavior offline.
 * Run: node botui/ui/suite/pos/tests/issue_4439_pos_checkout_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function makeElement(id, attrs) {
    let text = "";
    const node = {
        id,
        innerHTML: "",
        value: "",
        disabled: false,
        hidden: false,
        isConnected: true,
        attrs: Object.assign({}, attrs),
        children: [],
        classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } },
        parentElement: null,
        setAttribute(key, value) { this.attrs[key] = String(value); },
        getAttribute(key) { return Object.prototype.hasOwnProperty.call(this.attrs, key) ? this.attrs[key] : null; },
        removeAttribute(key) { delete this.attrs[key]; },
        addEventListener() {},
        querySelector() { return null; },
        querySelectorAll() { return []; },
        focus() {},
        select() {},
        scrollIntoView() {},
    };
    Object.defineProperty(node, "textContent", {
        get() { return text; },
        set(value) {
            text = String(value == null ? "" : value);
            node.innerHTML = text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
        },
    });
    return node;
}

const elements = new Map();
for (const id of [
    "pos-grid", "pos-categories", "pos-live-status", "pos-confirm", "pos-receipt",
    "cart-count", "cart-items", "cart-subtotal", "cart-tax", "cart-total",
    "posSearch", "posTaxRate", "pos-undo", "pos-clear",
]) {
    elements.set(id, makeElement(id));
}
elements.get("pos-receipt").hidden = true;
const root = makeElement("root", { "data-gb-app": "pos", "data-currency": "USD", "data-tax-rate": "0" });
const documentMock = {
    readyState: "loading",
    cookie: "",
    body: root,
    documentElement: { lang: "en", classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } } },
    activeElement: null,
    getElementById(id) { return elements.get(id) || null; },
    querySelector(selector) {
        if (selector === '[data-gb-app="pos"]') return root;
        return null;
    },
    querySelectorAll() { return []; },
    createElement() { return makeElement(""); },
    addEventListener() {},
};
const memoryStorage = () => {
    const data = {};
    return {
        getItem(key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
        setItem(key, value) { data[key] = String(value); },
        removeItem(key) { delete data[key]; },
    };
};

const server = {
    products: [
        { id: "p-finite", sku: "SKU-P", name: "Finite P", price: "12.50", stock: 5, category: "general", active: true, availability: "available", available: 5, sample: false },
        { id: "p-unlimited", sku: "SKU-U", name: "Unlimited U", price: "5.00", stock: -1, category: "general", active: true, availability: "unlimited", available: -1, sample: false },
        { id: "p-inactive", sku: "SKU-I", name: "Inactive I", price: "7.00", stock: 5, category: "general", active: false, availability: "unavailable", sample: false },
        { id: "p-out", sku: "SKU-O", name: "Empty O", price: "2.00", stock: 0, category: "general", active: true, availability: "out_of_stock", available: 0, sample: false },
        { id: "p-sample", sku: "gb-sample-1", name: "Sample S", price: "1.00", stock: 5, category: "general", active: true, availability: "available", available: 5, sample: true },
    ],
    mode: "ok",
    statusFail: false,
    orders: [],
    nextId: 1,
    productGets: 0,
    posts: [],
};
function jsonResponse(body, status) {
    return { ok: status >= 200 && status < 300, status, json: async () => body };
}
function fakeFetch(url, options) {
    const method = String((options && options.method) || "GET").toUpperCase();
    const body = options && options.body ? JSON.parse(options.body) : null;
    if (url === "/api/pos/products" && method === "GET") {
        server.productGets += 1;
        return Promise.resolve(jsonResponse(server.products.map((p) => Object.assign({}, p)), 200));
    }
    if (String(url).startsWith("/api/pos/orders") && method === "GET") {
        if (server.statusFail) return Promise.reject(new Error("status unavailable"));
        const marker = String(url).indexOf("client_reference=");
        const reference = marker >= 0 ? decodeURIComponent(String(url).slice(marker + 17).split("&")[0]) : null;
        const list = reference === null ? server.orders.slice() : server.orders.filter((o) => o.client_reference === reference);
        return Promise.resolve(jsonResponse(list, 200));
    }
    if (url === "/api/pos/orders" && method === "POST") {
        server.posts.push(body);
        if (server.mode === "network") return Promise.reject(new Error("network down"));
        if (server.mode === "stale") {
            return Promise.resolve(jsonResponse({ code: "pos-stale-price", message: "stale", item_name: "Finite P", current_price: "13.50", submitted_price: "12.50" }, 409));
        }
        if (server.mode === "insufficient") {
            return Promise.resolve(jsonResponse({ code: "pos-insufficient-stock", message: "short", item_name: "Finite P", available: 1, requested: 2 }, 409));
        }
        if (server.mode === "invalid") {
            return Promise.resolve(jsonResponse({ code: "pos-invalid-quantity", message: "quantity must be positive" }, 400));
        }
        const existing = server.orders.find((o) => o.client_reference && o.client_reference === body.client_reference);
        if (existing) return Promise.resolve(jsonResponse(existing, 200));
        const saved = {
            id: "order-" + (server.nextId++),
            items: body.items,
            tax: Number(body.tax || 0),
            total: Number(body.total || 0),
            status: "completed",
            payment_method: body.payment_method,
            client_reference: body.client_reference,
            currency: "USD",
            created_at: "2026-12-26T12:00:00Z",
        };
        server.orders.push(saved);
        return Promise.resolve(jsonResponse(saved, 200));
    }
    return Promise.resolve(jsonResponse({ message: "unexpected route" }, 404));
}

const context = {
    console,
    document: documentMock,
    localStorage: memoryStorage(),
    sessionStorage: memoryStorage(),
    setTimeout(fn) { fn(); return 1; },
    clearTimeout() {},
    fetch: fakeFetch,
    crypto: { randomUUID: (() => { let n = 0; return () => "ref-" + (++n); })() },
    GBMoney: {
        normalizeCurrency(value) { return String(value || "USD").trim().toUpperCase() || "USD"; },
        format(args) { return "$" + Number((args && args.amount) || 0).toFixed(2); },
    },
    gbT(key, fallback, params) {
        let text = String(fallback == null ? key : fallback);
        if (params && typeof params === "object") {
            Object.keys(params).forEach((name) => {
                text = text.split("{" + name + "}").join(String(params[name] == null ? "" : params[name]));
            });
        }
        return text;
    },
};
context.window = context;
for (const file of ["pos.js", "pos-labels.js", "pos-checkout.js", "pos-quantity.js", "pos-recovery.js"]) {
    vm.runInNewContext(read("botui/ui/suite/pos/" + file), context, { filename: file });
}
const app = context.window.PosApp;
assert.ok(app, "PosApp loaded");
const settle = async () => {
    for (let i = 0; i < 12; i += 1) await Promise.resolve();
    await new Promise((resolve) => setImmediate(resolve));
};

(async () => {
    app.init();
    assert.strictEqual(elements.get("cart-count").textContent, "0 items");
    await settle();
    assert.strictEqual(app.state.catalogState, "ready");
    const catalog = app.state.products;
    for (const stock of [null, undefined, "", true, 1.5, "-0.5", "bad"]) {
        app.state.products = [{ ...catalog[0], stock }];
        app.renderProducts();
        const html = elements.get("pos-grid").innerHTML;
        assert.ok(html.includes("Unavailable") && html.includes("disabled"), "invalid stock is unavailable");
        assert.ok(!html.includes("Out of stock"), "missing stock is not a measured zero");
        assert.strictEqual(app.hasStock(app.state.products[0]), false);
    }
    app.state.products = catalog;
    app.renderProducts();
    const gridHtml = elements.get("pos-grid").innerHTML;
    assert.ok(gridHtml.includes("5 left"), "finite stock label");
    assert.ok(gridHtml.includes("Unlimited"), "unlimited stock label");
    assert.ok(gridHtml.includes("Unavailable"), "inactive stock label");
    assert.ok(gridHtml.includes("Out of stock"), "zero stock label");
    assert.ok(gridHtml.includes("Sample data"), "sample stock label");

    app.addToCart("p-finite");
    app.addToCart("p-finite");
    assert.strictEqual(app.cartSubtotalCents(), 2500, "two units at 12.50");
    assert.strictEqual(elements.get("cart-count").textContent, "2 items");
    assert.strictEqual(elements.get("cart-total").textContent, "$25.00");

    // Stale price: recoverable 409 keeps the cart and refreshes the catalog.
    server.mode = "stale";
    server.products[0].price = "13.50";
    const getsBefore = server.productGets;
    await app.confirmOrder();
    await settle();
    assert.strictEqual(server.orders.length, 0, "stale price commits no order");
    assert.strictEqual(app.state.pendingOrder, null, "stale price clears pending marker");
    const stored = JSON.parse(context.sessionStorage.getItem("gb-pos-cart-recovery"));
    assert.strictEqual(stored.pendingOrder, null, "reload must not retry a rejected sale");
    assert.strictEqual(stored.cart[0].qty, 2, "reload retains the rejected cart");
    assert.strictEqual(app.state.cart.length, 1);
    assert.strictEqual(app.state.cart[0].qty, 2, "cart quantity retained");
    assert.strictEqual(app.state.cart[0].price, "12.50", "stale cart price retained for review");
    assert.strictEqual(elements.get("cart-total").textContent, "$25.00");
    assert.strictEqual(elements.get("pos-receipt").hidden, true);
    assert.ok(elements.get("pos-live-status").textContent.includes("$13.50"), "conflict shows current price");
    assert.ok(elements.get("pos-live-status").textContent.includes("Review the cart"), "conflict asks for review");
    assert.ok(server.productGets > getsBefore, "catalog refreshed after conflict");
    assert.notStrictEqual(elements.get("pos-confirm").disabled, true, "cart remains confirmable after review");

    // Insufficient stock is a separate recoverable conflict.
    server.products[0].price = "12.50";
    server.mode = "insufficient";
    await app.confirmOrder();
    await settle();
    assert.strictEqual(server.orders.length, 0);
    assert.strictEqual(app.state.pendingOrder, null);
    assert.strictEqual(app.state.cart[0].qty, 2);
    assert.ok(elements.get("pos-live-status").textContent.includes("Only 1 units"), "available quantity shown");

    // Lost response: preserve cart and ask status; a confirmed absence lets the same reference retry.
    server.mode = "network";
    server.statusFail = true;
    await app.confirmOrder();
    await settle();
    assert.strictEqual(server.orders.length, 0);
    assert.ok(app.state.pendingOrder, "unknown outcome stays pending");
    assert.ok(app.state.checkoutReference, "retry reference retained");
    const reference = app.state.checkoutReference;
    assert.strictEqual(app.state.cart[0].qty, 2, "cart preserved after network failure");
    assert.strictEqual(elements.get("pos-receipt").hidden, true);
    assert.ok(elements.get("pos-live-status").textContent.includes("could not be checked"), "honest status failure");

    server.statusFail = false;
    await app.checkSaleStatus();
    await settle();
    assert.strictEqual(app.state.pendingOrder, null, "no-sale status clears pending marker");
    assert.strictEqual(app.state.cart[0].qty, 2, "no-sale status keeps cart");
    assert.strictEqual(app.state.checkoutReference, reference, "retry reuses the original reference");
    assert.ok(elements.get("pos-live-status").textContent.includes("No sale was found"), "honest not-found message");

    server.mode = "ok";
    await app.confirmOrder();
    await settle();
    assert.strictEqual(server.orders.length, 1, "retry commits exactly one order");
    assert.strictEqual(server.orders[0].client_reference, reference);
    assert.strictEqual(app.state.cart.length, 0, "confirmed retry clears cart");
    assert.strictEqual(elements.get("pos-receipt").hidden, false);
    assert.ok(elements.get("pos-live-status").textContent.includes("Sale recorded."));

    // Server-side invalid quantity conflict keeps the cart intact.
    app.addToCart("p-finite");
    server.mode = "invalid";
    await app.confirmOrder();
    await settle();
    assert.strictEqual(server.orders.length, 1, "invalid quantity adds no order");
    assert.strictEqual(app.state.cart.length, 1);
    assert.strictEqual(app.state.cart[0].qty, 1);
    assert.strictEqual(app.state.pendingOrder, null);
    assert.ok(elements.get("pos-live-status").textContent.includes("whole positive quantity"));

    // Unavailable, out-of-stock, inactive and sample rows cannot enter the cart.
    app.removeFromCart("p-finite");
    for (const id of ["p-inactive", "p-out", "p-sample"]) app.addToCart(id);
    assert.strictEqual(app.state.cart.length, 0, "unsellable rows were refused");

    // Unlimited item remains sellable after the finite sale.
    server.mode = "ok";
    app.addToCart("p-unlimited");
    app.updateQty("p-unlimited", 1);
    app.updateQty("p-unlimited", 1);
    assert.strictEqual(app.state.cart[0].qty, 3);
    await app.confirmOrder();
    await settle();
    assert.strictEqual(server.orders.length, 2);
    assert.strictEqual(server.orders[1].items[0].quantity, 3);
    assert.strictEqual(server.orders[1].items[0].unit_price, "5.00");
    assert.strictEqual(server.products.find((p) => p.id === "p-unlimited").stock, -1, "unlimited stock unchanged");
    assert.strictEqual(app.state.cart.length, 0);

    console.log("issue 4439 POS checkout conflict, stock and retry offline: PASS");
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exit(1);
});
