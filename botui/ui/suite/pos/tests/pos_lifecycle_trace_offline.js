#!/usr/bin/env node
"use strict";

/*
 * #4438 — POS lifecycle trace, local returns/reversals/shift close and their
 * honest Billing/bank/fiscal boundaries. Offline only; no server or browser.
 * Run: node botui/ui/suite/pos/tests/pos_lifecycle_trace_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/pos/pos.html");
const lifecycleSource = read("botui/ui/suite/pos/pos-lifecycle.js");
const rustLifecycle = read("botserver/crates/botpos/src/lifecycle.rs");
const storage = read("botserver/crates/botpos/src/storage.rs");
const routes = read("botserver/crates/botpos/src/routes.rs");
const migration = read("botserver/migrations/7.2.6-pos-lifecycle/up.sql");

assert.match(html, /pos-lifecycle\.js/, "POS loads the lifecycle module");
assert.match(html, /id="pos-shift-close"/, "POS exposes a shift close action");
assert.match(html, /id="pos-shift-status"/, "shift close has a status region");
assert.match(read("botui/ui/suite/pos/pos-customer.js"), /id="pos-lifecycle-trace"/, "receipt has a lifecycle trace region");
assert.match(lifecycleSource, /\/lifecycle/);
assert.match(lifecycleSource, /\/returns/);
assert.match(lifecycleSource, /\/reversals/);
assert.match(lifecycleSource, /\/api\/pos\/shifts\/close/);
assert.match(lifecycleSource, /pos-lifecycle-unavailable/);

for (const route of [
    "/api/pos/orders/:id/lifecycle",
    "/api/pos/orders/:id/returns",
    "/api/pos/orders/:id/reversals",
    "/api/pos/shifts/close",
]) {
    assert.ok(routes.includes(route), `route registered: ${route}`);
}
for (const needle of [
    "method_recorded_not_settled",
    "not_posted_billing_review_required",
    "not_integrated_no_fiscal_document",
    "local_only_not_posted_to_billing",
    "summary_only_no_bank_or_fiscal_posting",
    "pos_order_returns",
    "pos_order_reversals",
    "pos_shifts",
    "amount_paid",
    "shift_id",
]) {
    assert.ok(rustLifecycle.includes(needle), `lifecycle source carries ${needle}`);
}
for (const table of ["pos_order_returns", "pos_order_reversals", "pos_shifts"]) {
    assert.ok(storage.includes(table), `lazy schema creates ${table}`);
    assert.ok(migration.includes(table), `migration creates ${table}`);
}
for (const forbidden of [
    "INSERT INTO banking_transactions",
    "UPDATE billing_invoices SET amount_paid",
    "UPDATE billing_payments SET status = 'paid'",
]) {
    assert.ok(!rustLifecycle.includes(forbidden), `lifecycle must not fake posting: ${forbidden}`);
}

const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
    "pos-order-status-partially-returned", "pos-order-status-reversed",
    "pos-lifecycle-trace", "pos-lifecycle-unavailable", "pos-lifecycle-settlement",
    "pos-lifecycle-settlement-boundary", "pos-lifecycle-invoice", "pos-lifecycle-invoice-none",
    "pos-lifecycle-receipt", "pos-lifecycle-banking", "pos-lifecycle-banking-boundary",
    "pos-lifecycle-fiscal", "pos-lifecycle-fiscal-boundary", "pos-lifecycle-returns",
    "pos-lifecycle-reversals", "pos-lifecycle-shift", "pos-lifecycle-return-sale",
    "pos-lifecycle-reverse-payment", "pos-shift-close", "pos-shift-closing",
    "pos-shift-closed", "pos-shift-boundary", "pos-shift-failed",
    "pos-return-recorded", "pos-return-failed", "pos-reversal-recorded",
    "pos-reversal-failed", "pos-lifecycle-step-sale", "pos-lifecycle-step-customer",
    "pos-lifecycle-step-handoff", "pos-lifecycle-step-settlement",
    "pos-lifecycle-step-receipt", "pos-lifecycle-step-invoice",
    "pos-lifecycle-step-banking", "pos-lifecycle-step-fiscal",
    "pos-lifecycle-step-returns", "pos-lifecycle-step-reversals",
    "pos-lifecycle-step-shift-close",
];
for (const locale of LOCALES) {
    const text = read(`botlib/locales/${locale}/pos.ftl`);
    for (const key of KEYS) {
        assert.ok(text.includes(`${key} = `), `${locale}/pos.ftl has ${key}`);
    }
}

// --- DOM/fetch harness -----------------------------------------------------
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
for (const id of [
    "pos-grid", "pos-categories", "pos-live-status", "pos-confirm", "pos-receipt",
    "cart-count", "cart-items", "cart-subtotal", "cart-tax", "cart-total", "posSearch",
    "posTaxRate", "pos-undo", "pos-clear", "pos-customer", "pos-account",
    "pos-customer-status", "pos-customer-retry", "pos-history", "pos-history-refresh",
    "pos-shift-close", "pos-shift-status", "pos-lifecycle-trace",
]) elements.set(id, makeElement(id));
elements.get("pos-receipt").hidden = true;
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
const memoryStorage = () => {
    const data = {};
    return {
        getItem(key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
        setItem(key, value) { data[key] = String(value); },
        removeItem(key) { delete data[key]; },
    };
};
function jsonResponse(body, status) {
    return { ok: status >= 200 && status < 300, status, json: async () => body };
}
const ORDER_A = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const ORDER_B = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const server = {
    requests: [],
    contacts: [{ id: "cccccccc-cccc-4ccc-8ccc-cccccccccccc", first_name: "Ana", last_name: "Sample", email: "ana@example.com" }],
    accounts: [],
    orders: [
        { id: ORDER_A, status: "completed", payment_method: "card", total: "89.90", tax: "0.00", created_at: "2026-12-26T12:00:00Z", currency: "BRL", settlement_status: "method_recorded", handoff_status: "completed", handoff_pending_step: null, contact_id: "cccccccc-cccc-4ccc-8ccc-cccccccccccc", items: [{ product_id: "pos-demo-latte", quantity: 2, unit_price: "44.95" }] },
        { id: ORDER_B, status: "completed", payment_method: "cash", total: "4.50", tax: "0.00", created_at: "2026-12-26T12:10:00Z", currency: "USD", settlement_status: "method_recorded", handoff_status: "walk_in", handoff_pending_step: null, contact_id: null, items: [{ product_id: "pos-demo-latte", quantity: 1, unit_price: "4.50" }] },
    ],
    returns: {},
    reversals: {},
    lifecycles: {},
};
function buildLifecycle(orderId) {
    const order = server.orders.find((row) => row.id === orderId);
    const ret = server.returns[orderId] || [];
    const rev = server.reversals[orderId] || null;
    return {
        order_id: orderId,
        branch_scoped: true,
        status: order.status,
        settlement_status: "method_recorded",
        settlement_confirmed: false,
        steps: [
            { step: "sale", status: order.status, total: order.total, currency: order.currency },
            { step: "customer", status: order.contact_id ? "linked" : "walk_in" },
            { step: "handoff", status: order.handoff_status },
            { step: "settlement", status: "method_recorded", confirmed: false, boundary: "method_recorded_not_settled" },
            { step: "receipt", status: order.handoff_status === "walk_in" ? "none" : "recorded", reference: order.payment_reference || null },
            { step: "invoice", status: order.handoff_status === "completed" ? "sent" : "none", amount_paid: order.handoff_status === "completed" ? "0.00" : null, amount_due: order.handoff_status === "completed" ? order.total : null },
            { step: "banking", status: "not_posted", matched_transactions: 0, boundary: "not_posted_billing_review_required" },
            { step: "fiscal", status: "not_integrated", boundary: "not_integrated_no_fiscal_document" },
            { step: "returns", status: ret.length ? "recorded" : "none", count: ret.length, items: ret, boundary: "local_only_not_posted_to_billing" },
            { step: "reversals", status: rev ? rev.status : "none", reversal: rev, boundary: "provider_not_connected_bank_not_posted" },
            { step: "shift_close", status: order.shift_id ? "closed" : "open_or_not_closed", shift_id: order.shift_id || null, boundary: "summary_only_no_bank_or_fiscal_posting" },
        ],
        financial: {
            invoice_present: order.handoff_status === "completed",
            invoice_status: order.handoff_status === "completed" ? "sent" : null,
            amount_paid: order.handoff_status === "completed" ? "0.00" : null,
            amount_due: order.handoff_status === "completed" ? order.total : null,
            payment_status: order.handoff_status === "walk_in" ? null : "recorded",
            banking_matched_transactions: 0,
        },
        boundaries: {
            settlement: "method_recorded_not_settled",
            banking_credit: "not_posted_billing_review_required",
            fiscal: "not_integrated_no_fiscal_document",
            returns: "local_only_not_posted_to_billing",
            reversals: "provider_not_connected_bank_not_posted",
            shift_close: "summary_only_no_bank_or_fiscal_posting",
        },
    };
}
function fakeFetch(url, options) {
    const method = String((options && options.method) || "GET").toUpperCase();
    const body = options && options.body ? JSON.parse(options.body) : null;
    server.requests.push({ method, url, body });
    if (url.startsWith("/api/pos/products")) return Promise.resolve(jsonResponse([
        { id: "pos-demo-latte", sku: "POS-DEMO-LATTE", name: "Demo Counter Latte", price: "44.95", stock: 10, category: "demo", active: true, availability: "available", available: 10, sample: false },
    ], 200));
    if (url.startsWith("/api/xrm/contacts")) return Promise.resolve(jsonResponse(server.contacts, 200));
    if (url.startsWith("/api/xrm/accounts")) return Promise.resolve(jsonResponse(server.accounts, 200));
    if (url === "/api/pos/orders" && method === "POST") {
        const saved = Object.assign({}, server.orders[0], {
            id: ORDER_A, status: "completed", handoff_status: body.contact_id ? "pending" : "walk_in",
            handoff_pending_step: body.contact_id ? "xrm_order" : null,
            client_reference: body.client_reference, contact_id: body.contact_id || null,
            account_id: body.account_id || null, currency: body.currency || "USD",
        });
        server.orders[0] = saved;
        return Promise.resolve(jsonResponse(saved, 200));
    }
    if (url.match(/^\/api\/pos\/orders\/[^/]+\/lifecycle$/) && method === "GET") {
        const id = decodeURIComponent(url.split("/")[4]);
        if (!server.orders.some((row) => row.id === id)) {
            return Promise.resolve(jsonResponse({ code: "pos-order-not-found" }, 404));
        }
        return Promise.resolve(jsonResponse(buildLifecycle(id), 200));
    }
    if (url.match(/^\/api\/pos\/orders\/[^/]+\/returns$/) && method === "POST") {
        const id = decodeURIComponent(url.split("/")[4]);
        const order = server.orders.find((row) => row.id === id);
        const saved = {
            id: "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
            order_id: id,
            status: "recorded",
            total: order.total,
            items: body.items,
            client_reference: body.client_reference,
            boundaries: { billing_credit_note: "not_posted", payment_refund: "not_posted", bank: "not_posted", fiscal: "not_integrated_no_fiscal_document" },
        };
        server.returns[id] = (server.returns[id] || []).concat([saved]);
        order.status = "returned";
        return Promise.resolve(jsonResponse(saved, 200));
    }
    if (url.match(/^\/api\/pos\/orders\/[^/]+\/reversals$/) && method === "POST") {
        const id = decodeURIComponent(url.split("/")[4]);
        const order = server.orders.find((row) => row.id === id);
        const saved = {
            id: "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee",
            order_id: id,
            status: order.payment_method === "cash" ? "recorded" : "pending_settlement",
            amount: order.total,
            payment_method: order.payment_method,
            client_reference: body.client_reference,
            boundaries: { invoice_amount_paid: "unchanged", billing_payment: "unchanged_recorded_not_settled", bank: "bank_not_posted", fiscal: "not_integrated_no_fiscal_document" },
        };
        server.reversals[id] = saved;
        order.status = "reversed";
        return Promise.resolve(jsonResponse(saved, 200));
    }
    if (url === "/api/pos/shifts/close" && method === "POST") {
        const orders = server.orders;
        for (const order of orders) order.shift_id = "ffffffff-ffff-4fff-8fff-ffffffffffff";
        return Promise.resolve(jsonResponse({
            id: "ffffffff-ffff-4fff-8fff-ffffffffffff",
            status: "closed",
            totals: { orders: orders.length, net_unreversed_completed: "94.40", returned: 0, reversed: 0, order_ids: orders.map((row) => row.id) },
            boundaries: { banking_deposit: "not_posted", fiscal_receipt: "not_posted" },
        }, 200));
    }
    if (url.match(/^\/api\/pos\/orders\/[^/?]+$/) && method === "GET") {
        const id = decodeURIComponent(url.split("/")[4].split("?")[0]);
        const found = server.orders.find((row) => row.id === id);
        if (!found) return Promise.resolve(jsonResponse({ code: "pos-order-not-found" }, 404));
        return Promise.resolve(jsonResponse(found, 200));
    }
    if (url.startsWith("/api/pos/orders") && method === "GET") {
        return Promise.resolve(jsonResponse(server.orders, 200));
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
for (const file of ["pos.js", "pos-labels.js", "pos-checkout.js", "pos-quantity.js", "pos-recovery.js", "pos-customer.js", "pos-history.js", "pos-lifecycle.js"]) {
    vm.runInNewContext(read(`botui/ui/suite/pos/${file}`), context, { filename: file });
}
const app = context.window.PosApp;
assert.ok(app, "PosApp loaded");

const settle = async () => {
    for (let i = 0; i < 16; i += 1) await Promise.resolve();
    await new Promise((resolve) => setImmediate(resolve));
};

(async () => {
    (listeners.DOMContentLoaded || []).forEach((fn) => fn());
    await settle();

    // Receipt loads the lifecycle trace; settlement stays method_recorded and
    // invoice amount_paid stays zero.
    await app.showOrderReceipt(ORDER_A);
    await settle();
    const receiptHtml = elements.get("pos-receipt").innerHTML;
    assert.ok(receiptHtml.includes("Method recorded; settlement not confirmed"));
    const traceHtml = elements.get("pos-lifecycle-trace").innerHTML;
    assert.ok(traceHtml.includes("Lifecycle trace"), "receipt renders trace heading");
    assert.ok(traceHtml.includes("Invoice: sent"), "trace shows invoice state");
    assert.ok(traceHtml.includes("paid 0.00"), "trace shows amount_paid remains zero");
    assert.ok(traceHtml.includes("Banking: not_posted"), "trace shows bank credit not posted");
    assert.ok(traceHtml.includes("Fiscal: not integrated"), "trace shows fiscal boundary");
    assert.ok(traceHtml.includes("Record full return"), "return action is exposed");
    assert.ok(traceHtml.includes("Record reversal"), "reversal action is exposed");

    // Return records locally and updates the trace; no Billing/bank/fiscal claim.
    const returned = await app.recordReturn(ORDER_A);
    await settle();
    assert.strictEqual(returned.status, "recorded");
    assert.strictEqual(returned.boundaries.billing_credit_note, "not_posted");
    assert.strictEqual(returned.boundaries.bank, "not_posted");
    assert.strictEqual(returned.boundaries.fiscal, "not_integrated_no_fiscal_document");
    const returnPost = server.requests.find((r) => r.method === "POST" && /\/returns$/.test(r.url));
    assert.ok(returnPost && returnPost.body.items.length === 1, "full return posts the sold items");
    assert.ok(elements.get("pos-live-status").textContent.includes("Return recorded:"), "return announces boundary");
    assert.ok(elements.get("pos-lifecycle-trace").innerHTML.includes("Returns: 1 recorded"), "trace refreshes after return");

    // Reversal on cash is recorded without claiming bank settlement or invoice paid.
    await app.showOrderReceipt(ORDER_B);
    await settle();
    const reversed = await app.recordReversal(ORDER_B);
    await settle();
    assert.strictEqual(reversed.status, "recorded");
    assert.strictEqual(reversed.boundaries.invoice_amount_paid, "unchanged");
    assert.strictEqual(reversed.boundaries.bank, "bank_not_posted");
    assert.ok(elements.get("pos-live-status").textContent.includes("Reversal recorded with status recorded"));

    // Shift close computes a local summary and states the bank/fiscal boundary.
    const shift = await app.closeShift();
    await settle();
    assert.strictEqual(shift.status, "closed");
    assert.strictEqual(shift.boundaries.banking_deposit, "not_posted");
    assert.strictEqual(shift.boundaries.fiscal_receipt, "not_posted");
    const shiftStatus = elements.get("pos-shift-status").textContent;
    assert.ok(shiftStatus.includes("Shift closed:"), "shift status names the summary");
    assert.ok(shiftStatus.includes("no bank deposit or fiscal receipt was posted"), "shift status states boundary");

    // Unknown order shows an honest unavailable trace, not invented data.
    app.state.receiptFor = "00000000-0000-0000-0000-000000000099";
    const missing = await app.loadLifecycle("00000000-0000-0000-0000-000000000099");
    assert.strictEqual(missing, null, "missing lifecycle trace is not invented");
    assert.ok(elements.get("pos-lifecycle-trace").innerHTML.includes("Lifecycle trace unavailable"));

    // A successful but empty response is also unavailable; it must not leave
    // a blank trace heading or expose actions without lifecycle evidence.
    app.renderLifecycleTrace(ORDER_A, { status: "completed", steps: [] });
    const emptyTraceHtml = elements.get("pos-lifecycle-trace").innerHTML;
    assert.ok(emptyTraceHtml.includes("Lifecycle trace unavailable"), "empty lifecycle response is identified as unavailable");
    assert.ok(!emptyTraceHtml.includes("Record full return"), "empty lifecycle response exposes no return action");
    assert.ok(!emptyTraceHtml.includes("Record reversal"), "empty lifecycle response exposes no reversal action");

    console.log("#4438 POS lifecycle trace and boundaries offline checks passed");
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exit(1);
});
