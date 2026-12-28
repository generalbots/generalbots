#!/usr/bin/env node
"use strict";

/*
 * #4768 — POS order history, handoff retry from history, receipt persistence,
 * payment/receipt status, customer states and sample fixture contracts.
 * Run: node botui/ui/suite/pos/tests/issue_4768_pos_history_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/pos/pos.html");
const historySource = read("botui/ui/suite/pos/pos-history.js");
const customerSource = read("botui/ui/suite/pos/pos-customer.js");
const labelsSource = read("botui/ui/suite/pos/pos-labels.js");
const sampleRust = read("botserver/crates/botpos/src/sample.rs");
const handoffSource = read("botserver/crates/botpos/src/handoff_link.rs");

// --- Source and fixture contracts ---------------------------------─────────
assert.match(html, /id="pos-history"/, "POS fragment has a history region");
assert.match(html, /pos-history\.js/, "POS fragment loads the history module");
assert.match(html, /pos-labels\.js/, "POS fragment loads the label helpers");
assert.match(html, /id="pos-customer-status"/, "customer state region exists");
assert.match(historySource, /\/api\/pos\/orders/);
assert.match(historySource, /\/handoff/);
assert.match(historySource, /gb-pos-last-receipt/);
assert.match(customerSource, /pos-customers-denied/);
assert.match(labelsSource, /pos-handoff-status-failed/);
assert.ok(!/unwrap\(|expect\(|panic!|#\[allow/.test(sampleRust), "fixture avoids production panics");
assert.match(sampleRust, /SAMPLE_BRANCH_ID/);
assert.match(sampleRust, /order-completed-cash/);
assert.match(sampleRust, /order-pending-card/);
assert.match(sampleRust, /order-failed-pix/);
assert.match(handoffSource, /mark_walk_in/);

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const requiredKeys = [
    "pos-history", "pos-history-empty", "pos-history-denied", "pos-history-retry-link",
    "pos-history-payment", "pos-order-status-completed", "pos-order-status-returned",
    "pos-handoff-status-pending", "pos-handoff-status-failed", "pos-handoff-failed-receipt",
    "pos-receipt-payment", "pos-receipt-status", "pos-receipt-missing",
    "pos-customers-loading", "pos-customers-empty", "pos-customers-error",
    "pos-customers-partial", "pos-customers-denied", "pos-customers-retry",
    "pos-customer-selected-ack", "pos-account-selected-ack", "pos-catalog-no-sellable",
];
for (const locale of locales) {
    const text = read(`botlib/locales/${locale}/pos.ftl`);
    for (const key of requiredKeys) {
        assert.ok(text.includes(`${key} = `), `${locale}/pos.ftl has ${key}`);
    }
}

// --- Small DOM/storage/fetch harness --------------------------------------
function makeElement(id) {
    let text = "";
    const node = {
        id,
        innerHTML: "",
        value: "",
        disabled: false,
        hidden: false,
        isConnected: false,
        attrs: {},
        children: [],
        style: { setProperty() {} },
        parentElement: null,
        classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } },
        setAttribute(key, value) { this.attrs[key] = String(value); },
        getAttribute(key) { return Object.prototype.hasOwnProperty.call(this.attrs, key) ? this.attrs[key] : null; },
        removeAttribute(key) { delete this.attrs[key]; },
        addEventListener() {},
        querySelector() { return null; },
        querySelectorAll() { return []; },
        appendChild(child) { this.children.push(child); child.parentElement = this; return child; },
        focus() {},
        select() {},
        scrollIntoView() {},
        contains() { return false; },
        getBoundingClientRect() { return { top: 0, bottom: 0, width: 0, height: 0 }; },
    };
    Object.defineProperty(node, "textContent", {
        get() { return text; },
        set(value) {
            text = String(value == null ? "" : value);
            node.innerHTML = text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
            node.children = [];
        },
    });
    return node;
}

const elements = new Map();
const ids = [
    "pos-grid", "pos-categories", "pos-live-status", "pos-confirm", "pos-receipt",
    "cart-count", "cart-items", "cart-subtotal", "cart-tax", "cart-total", "posSearch",
    "posTaxRate", "pos-undo", "pos-clear", "pos-customer", "pos-account",
    "pos-customer-status", "pos-customer-retry", "pos-history", "pos-history-refresh",
];
for (const id of ids) elements.set(id, makeElement(id));
const root = makeElement("root");
root.attrs["data-currency"] = "USD";
const listeners = {};
const documentMock = {
    readyState: "loading",
    cookie: "",
    body: root,
    documentElement: { lang: "en", classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } } },
    activeElement: null,
    getElementById(id) { return elements.get(id) || null; },
    querySelector() { return root; },
    querySelectorAll() { return []; },
    createElement() { return makeElement(""); },
    addEventListener(type, fn) {
        if (!listeners[type]) listeners[type] = [];
        listeners[type].push(fn);
    },
};
const storage = () => {
    const data = {};
    return {
        getItem(key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
        setItem(key, value) { data[key] = String(value); },
        removeItem(key) { delete data[key]; },
    };
};
const server = {
    contacts: [
        { id: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa", first_name: "Ana", last_name: "Sample", email: "ana.sample@example.com" },
    ],
    accounts: [
        { id: "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb", name: "Sample Company", email: "company@example.com" },
    ],
    contactsStatus: 200,
    accountsStatus: 200,
    ordersStatus: 200,
    orders: [],
    handoffUpdates: {},
    orderById: {},
    productRows: [
        { id: "pos-demo-latte", sku: "POS-DEMO-LATTE", name: "Demo Counter Latte", price: "4.50", stock: 25, category: "demo", active: true, availability: "available", sample: false },
    ],
    requests: [],
};
function jsonResponse(body, status) {
    return {
        ok: status >= 200 && status < 300,
        status,
        json: async () => body,
    };
}
function fakeFetch(url, options) {
    const method = String((options && options.method) || "GET").toUpperCase();
    const body = options && options.body ? JSON.parse(options.body) : null;
    server.requests.push({ method, url, body });
    if (url.startsWith("/api/pos/products")) return Promise.resolve(jsonResponse(server.productRows, 200));
    if (url.startsWith("/api/xrm/contacts")) return Promise.resolve(jsonResponse(server.contacts, server.contactsStatus));
    if (url.startsWith("/api/xrm/accounts")) return Promise.resolve(jsonResponse(server.accounts, server.accountsStatus));
    if (url === "/api/pos/orders" && method === "POST") {
        const saved = {
            id: "cccccccc-cccc-4ccc-8ccc-cccccccccccc",
            items: body.items,
            tax: String(body.tax),
            total: String(body.total),
            status: "completed",
            payment_method: body.payment_method,
            created_at: "2026-12-26T12:00:00Z",
            client_reference: body.client_reference,
            currency: body.currency,
            contact_id: body.contact_id,
            account_id: body.account_id,
            settlement_status: "method_recorded",
            handoff_status: body.contact_id ? "pending" : "walk_in",
            handoff_pending_step: body.contact_id ? "xrm_order" : null,
        };
        server.orders.unshift(saved);
        server.orderById[saved.id] = saved;
        return Promise.resolve(jsonResponse(saved, 200));
    }
    if (url.match(/^\/api\/pos\/orders\/[^/?]+\/handoff$/) && method === "POST") {
        const id = decodeURIComponent(url.split("/")[4]);
        const updated = server.handoffUpdates[id] || Object.assign({}, server.orderById[id], {
            handoff_status: "completed",
            handoff_pending_step: null,
            xrm_order_id: "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
            invoice_id: "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee",
        });
        server.orderById[id] = updated;
        server.orders = server.orders.map((row) => String(row.id) === id ? updated : row);
        return Promise.resolve(jsonResponse(updated, 200));
    }
    if (url.match(/^\/api\/pos\/orders\/[^/?]+$/) && method === "GET") {
        const id = decodeURIComponent(url.split("/")[4].split("?")[0]);
        const found = server.orderById[id];
        if (!found) return Promise.resolve(jsonResponse({ message: "Order not found" }, 404));
        return Promise.resolve(jsonResponse(found, 200));
    }
    if (url.startsWith("/api/pos/orders") && method === "GET") {
        return Promise.resolve(jsonResponse(server.orders, server.ordersStatus));
    }
    return Promise.resolve(jsonResponse({ message: "unexpected route" }, 404));
}

const context = {
    console,
    document: documentMock,
    localStorage: storage(),
    sessionStorage: storage(),
    setTimeout(fn) { fn(); return 1; },
    clearTimeout() {},
    fetch: fakeFetch,
    gbT(key, fallback, params) {
        let text = String(fallback == null ? key : fallback);
        if (params && typeof params === "object") {
            Object.keys(params).forEach((name) => {
                text = text.replace(new RegExp("\\{" + name + "\\}", "g"), String(params[name] == null ? "" : params[name]));
            });
        }
        return text;
    },
};
context.window = context;
for (const file of ["pos.js", "pos-labels.js", "pos-checkout.js", "pos-quantity.js", "pos-recovery.js", "pos-customer.js", "pos-history.js"]) {
    vm.runInNewContext(read(`botui/ui/suite/pos/${file}`), context, { filename: file });
}
const app = context.window.PosApp;
assert.ok(app, "PosApp loaded");

const settle = async () => {
    for (let i = 0; i < 12; i += 1) await Promise.resolve();
    await new Promise((resolve) => setImmediate(resolve));
};

function order(id, status, handoff, pendingStep, contactId, method, total) {
    return {
        id,
        items: [{ product_id: "pos-demo-latte", quantity: 1, unit_price: "4.50" }],
        tax: "0.00",
        total,
        status,
        payment_method: method,
        created_at: "2026-12-26T12:00:00Z",
        currency: "USD",
        contact_id: contactId || null,
        account_id: null,
        settlement_status: "method_recorded",
        handoff_status: handoff,
        handoff_pending_step: pendingStep || null,
        xrm_order_id: null,
        invoice_id: null,
        payment_id: null,
    };
}

(async () => {
    (listeners.DOMContentLoaded || []).forEach((fn) => fn());
    await settle();

    // Catalog: a sellable fixture product can be added to cart.
    assert.strictEqual(app.state.catalogReady || app.state.catalogState, "ready");
    app.addToCart("pos-demo-latte");
    assert.strictEqual(app.state.cart.length, 1, "sellable product enters the cart");

    // Customers: selection persists into the order; denied/empty states are honest.
    assert.strictEqual(app.state.customerState, "ready");
    assert.strictEqual(app.state.contacts.length, 1);
    app.setCustomer(server.contacts[0].id);
    app.setPayment("card", {
        parentElement: { querySelectorAll() { return []; } },
        classList: { toggle() {} },
        setAttribute() {},
    });
    assert.strictEqual(app.state.contactId, server.contacts[0].id);
    assert.ok(elements.get("pos-live-status").textContent.includes("Customer selected: Ana Sample."));
    const built = app.buildOrder();
    assert.strictEqual(built.contact_id, server.contacts[0].id, "buildOrder sends the selected customer");
    assert.strictEqual(built.payment_method, "card");

    server.contactsStatus = 403;
    server.accountsStatus = 403;
    await app.loadCustomers();
    assert.strictEqual(app.state.customerState, "denied", "403 is a permission state");
    assert.ok(elements.get("pos-customer-status").textContent.includes("permission"));
    assert.strictEqual(elements.get("pos-customer-retry").hidden, true);
    server.contactsStatus = 500;
    server.accountsStatus = 500;
    await app.loadCustomers();
    assert.strictEqual(app.state.customerState, "error");
    assert.strictEqual(elements.get("pos-customer-retry").hidden, false);
    server.contactsStatus = 200;
    server.accountsStatus = 200;
    await app.loadCustomers();
    assert.strictEqual(app.state.customerState, "ready");
    assert.strictEqual(elements.get("pos-customer-status").hidden, true);

    // Checkout receipt shows payment method, settlement status and retry action.
    app.state.contactId = server.contacts[0].id;
    app.setPayment("card", {
        parentElement: { querySelectorAll() { return []; } },
        classList: { toggle() {} },
        setAttribute() {},
    });
    await app.confirmOrder();
    await settle();
    const post = server.requests.find((r) => r.method === "POST" && r.url === "/api/pos/orders");
    assert.ok(post, "checkout posted the order");
    assert.strictEqual(post.body.contact_id, server.contacts[0].id);
    assert.strictEqual(post.body.payment_method, "card");
    const receiptHtml = elements.get("pos-receipt").innerHTML;
    assert.ok(receiptHtml.includes("Payment method: Card"), "receipt names the payment method");
    assert.ok(receiptHtml.includes("Receipt status: Method recorded; settlement not confirmed"), "receipt shows status");
    assert.ok(receiptHtml.includes("Retry linking"), "pending handoff exposes retry");
    assert.strictEqual(context.window.sessionStorage.getItem("gb-pos-last-receipt"), "cccccccc-cccc-4ccc-8ccc-cccccccccccc");

    // Recovery must still clear the cart when history opened the same receipt
    // first. `showOrderReceipt` sets receiptFor, so a matching status result
    // used to hit markSold's early return and leave the cart/pending lock stuck.
    const recoveredId = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    app.state.cart = [{ id: "pos-demo-latte", name: "Demo Counter Latte", price: 4.50, qty: 1 }];
    app.state.pendingOrder = { order: { client_reference: "lost-response" } };
    await app.showOrderReceipt(recoveredId);
    assert.strictEqual(app.state.receiptFor, recoveredId, "history opened the recovered receipt");
    app.markSold(recoveredId, server.orderById[recoveredId]);
    assert.strictEqual(app.state.cart.length, 0, "recovery clears the cart after history viewed the receipt");
    assert.strictEqual(app.state.pendingOrder, null, "recovery releases the pending-sale lock");
    await settle();

    // History lists completed/pending/failed orders and retries only named pending/failed links.
    server.orders = [
        order("11111111-1111-4111-8111-111111111111", "completed", "walk_in", null, null, "cash", "4.50"),
        order("22222222-2222-4222-8222-222222222222", "completed", "pending", "xrm_order", "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa", "card", "9.00"),
        order("33333333-3333-4333-8333-333333333333", "completed", "failed", "invoice", "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa", "pix", "6.50"),
    ];
    server.orders.forEach((row) => { server.orderById[row.id] = row; });
    await app.loadOrders();
    const listHtml = elements.get("pos-history").innerHTML;
    assert.ok(listHtml.includes("Order 22222222"), "pending order is listed");
    assert.ok(listHtml.includes("Link pending") && listHtml.includes("Link failed"), "statuses are labeled");
    assert.ok(listHtml.includes("Paid with Cash") && listHtml.includes("Paid with Card") && listHtml.includes("Paid with Pix"));
    assert.strictEqual((listHtml.match(/Retry linking/g) || []).length, 2, "only pending/failed named orders can retry");
    assert.strictEqual((listHtml.match(/data-order-id=/g) || []).length, 3);

    // Retry from history completes the handoff, refreshes list and receipt.
    const trigger = { disabled: false };
    await app.retryHandoff("22222222-2222-4222-8222-222222222222", trigger);
    await settle();
    assert.strictEqual(trigger.disabled, false, "retry button is re-enabled");
    assert.ok(server.requests.some((r) => r.method === "POST" &&
        r.url === "/api/pos/orders/22222222-2222-4222-8222-222222222222/handoff"));
    assert.ok(elements.get("pos-receipt").innerHTML.includes("Linked to XRM order"));
    assert.ok(elements.get("pos-history").innerHTML.includes("Linked"), "history refreshed after retry");

    // History error and permission states are honest and localized.
    server.ordersStatus = 403;
    await app.loadOrders();
    assert.strictEqual(app.state.ordersState, "denied");
    assert.ok(elements.get("pos-history").innerHTML.includes("permission"));
    server.ordersStatus = 500;
    await app.loadOrders();
    assert.strictEqual(app.state.ordersState, "error");
    assert.ok(elements.get("pos-history").innerHTML.includes("could not be loaded"));
    server.ordersStatus = 200;
    server.orders = [];
    await app.loadOrders();
    assert.strictEqual(app.state.ordersState, "ready");
    assert.ok(elements.get("pos-history").innerHTML.includes("No orders recorded"));

    // Receipt restore after reload fetches the persisted sale.
    const pending = order("44444444-4444-4444-8444-444444444444", "completed", "pending", "receipt",
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa", "pix", "6.50");
    server.orderById[pending.id] = pending;
    context.window.sessionStorage.setItem("gb-pos-last-receipt", pending.id);
    elements.get("pos-receipt").innerHTML = "";
    await app.restoreReceipt();
    const restored = elements.get("pos-receipt").innerHTML;
    assert.ok(restored.includes("Payment method: Pix"), "restored receipt shows payment method");
    assert.ok(restored.includes("Retry linking"), "restored receipt keeps pending retry");

    console.log("issue 4768 POS history, retry handoff, receipt status and fixture contracts: PASS");
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exit(1);
});
