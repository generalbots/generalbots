#!/usr/bin/env node
"use strict";

/*
 * #3990 — Billing invoice, quote and payment forms defaulted to tomorrow late
 * in the evening in São Paulo. The forms sliced the UTC instant instead of
 * naming a civil day in the billing time zone.
 *
 * Runs the shipped billing civil-date helper (and GBDateTime) plus the real
 * inline scripts of the three partials against a mini DOM. Offline only: no
 * server, browser, network or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3990_billing_date_defaults_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;
const failures = [];

function check(condition, label) {
    if (condition) {
        passed += 1;
        return;
    }
    failures.push(label);
    console.error("FAIL " + label);
}

function read(rel) {
    return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function storage(initial) {
    const map = new Map(Object.entries(initial || {}));
    return {
        getItem(key) { return map.has(String(key)) ? String(map.get(key)) : null; },
        setItem(key, value) { map.set(String(key), String(value)); },
        removeItem(key) { map.delete(String(key)); },
    };
}

/* A frozen clock for `new Date()`, leaving constructor arguments intact. */
function frozenDate(instant) {
    const RealDate = Date;
    function FrozenDate(...args) {
        if (args.length === 0) return new RealDate(instant.getTime());
        return new RealDate(...args);
    }
    FrozenDate.prototype = RealDate.prototype;
    FrozenDate.now = function () { return instant.getTime(); };
    FrozenDate.UTC = RealDate.UTC;
    FrozenDate.parse = RealDate.parse;
    return FrozenDate;
}

function run(context, source, filename) {
    vm.runInContext(source, context, { filename });
}

function loadHelper(options) {
    const opts = options || {};
    const sandbox = {
        console,
        Intl,
        Math,
        Number,
        Object,
        Array,
        String,
        Error,
        isNaN,
        isFinite,
        localStorage: storage(opts.zone ? { "gb-timezone": opts.zone } : {}),
        Date: opts.now ? frozenDate(opts.now) : Date,
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    if (opts.calendar !== false) run(sandbox, read("js/gb-datetime.js"), "gb-datetime.js");
    run(sandbox, read("billing/billing-dates.js"), "billing-dates.js");
    return sandbox;
}

function valueOf(document, selector) {
    const node = document.querySelector(selector);
    return node ? node.value : "<missing>";
}

/* ── helper: the São Paulo month-end fixture from the issue ─────────────── */
const SPRING = new Date("2026-03-01T01:30:00Z"); // 2026-02-28 22:30 São Paulo
const SP = loadHelper({ calendar: false });
const sp = SP.GBBillingDates;

check(sp.timeZone() === "", "no saved zone means the browser local zone");
check(sp.today(SPRING, "America/Sao_Paulo") === "2026-02-28",
    "São Paulo at 22:30 keeps February 28, not March 1");
check(sp.defaults(30, { now: SPRING, zone: "America/Sao_Paulo" }).today === "2026-02-28",
    "invoice default base day is February 28");
check(sp.defaults(30, { now: SPRING, zone: "America/Sao_Paulo" }).due === "2026-03-30",
    "30 calendar days after February 28 is March 30");
check(sp.addDays("2026-02-28", 30) === "2026-03-30",
    "addDays keeps 30 calendar days across the month boundary");
check(sp.addDays("2026-02-28", 0) === "2026-02-28", "addDays(0) is the same civil day");
check(sp.addDays("2026-02-28", -1) === "2026-02-27", "addDays handles negative offsets");
check(sp.addDays("not-a-date", 30) === "", "addDays rejects a non date-only value");

/* ── early morning in Tokyo and UTC as the control ──────────────────────── */
check(sp.today(new Date("2026-02-28T20:00:00Z"), "Asia/Tokyo") === "2026-03-01",
    "Tokyo at 05:00 on March 1 shows March 1");
check(sp.defaults(30, { now: new Date("2026-02-28T20:00:00Z"), zone: "Asia/Tokyo" }).due === "2026-03-31",
    "Tokyo 30-day default is March 31");
check(sp.defaults(30, { now: SPRING, zone: "UTC" }).today === "2026-03-01",
    "UTC control still reads March 1");
check(sp.defaults(30, { now: SPRING, zone: "UTC" }).due === "2026-03-31",
    "UTC control due date is March 31");
check(sp.defaults(30, { now: new Date("2025-12-31T15:30:00Z"), zone: "Asia/Tokyo" }).today === "2026-01-01",
    "Tokyo crosses into the new year at 00:30 local");

/* ── month, year, leap-day and daylight-saving boundaries ───────────────── */
check(sp.addDays("2026-01-31", 30) === "2026-03-02",
    "a 30-day term from January 31 lands on March 2");
check(sp.addDays("2025-12-31", 30) === "2026-01-30",
    "a 30-day term crosses the year boundary");
check(sp.addDays("2028-02-28", 30) === "2028-03-29",
    "leap day 2028 does not skip a day");
check(sp.addDays("2026-03-08", 30) === "2026-04-07",
    "30 days across the US spring-forward transition");
check(sp.addDays("2026-11-01", 30) === "2026-12-01",
    "30 days across the US fall-back transition");
check(sp.today(new Date("2026-03-08T06:30:00Z"), "America/New_York") === "2026-03-08",
    "New York at 01:30 on the DST switch keeps March 8");
check(sp.today(new Date("2018-11-03T02:30:00Z"), "America/Sao_Paulo") === "2018-11-02",
    "São Paulo historical DST at 23:30 keeps November 2");
check(sp.addDays("2018-11-02", 30) === "2018-12-02",
    "30 days across the São Paulo DST start");
check(sp.today(new Date("not a date"), "UTC") === "", "an invalid instant yields no civil day");

/* ── the GBDateTime path agrees with the internal UTC day maths ─────────── */
const WITH_CALENDAR = loadHelper({});
check(WITH_CALENDAR.GBDateTime && typeof WITH_CALENDAR.GBDateTime.addDays === "function",
    "the suite civil-date helper is loaded for the GBDateTime path");
check(WITH_CALENDAR.GBBillingDates.addDays("2026-02-28", 30) === "2026-03-30",
    "GBDateTime addDays agrees on the São Paulo month-end default");
check(WITH_CALENDAR.GBBillingDates.addDays("2028-02-28", 30) === "2028-03-29",
    "GBDateTime addDays agrees across the leap day");

/* ── the saved suite zone is the effective billing time zone ────────────── */
const PREF = loadHelper({ zone: "America/Sao_Paulo" });
check(PREF.GBBillingDates.timeZone() === "America/Sao_Paulo",
    "a saved gb-timezone is the effective billing zone");
check(PREF.GBBillingDates.today(SPRING) === "2026-02-28",
    "the saved zone drives the default without an explicit zone argument");
check(loadHelper({ zone: "Not/AZone" }).GBBillingDates.timeZone() === "",
    "an unknown saved zone falls back to the browser local zone");

/* ── applyDefaults never overwrites an operator's own date ──────────────── */
function fakeInput(value) {
    return { value: value };
}
const nodes = {
    'input[name="invoice_date"]': fakeInput(""),
    'input[name="due_date"]': fakeInput(""),
};
const fakeDocument = { querySelector(selector) { return nodes[selector] || null; } };
const first = sp.applyDefaults(fakeDocument, [
    { selector: 'input[name="invoice_date"]' },
    { selector: 'input[name="due_date"]', days: 30 },
], { now: SPRING, zone: "America/Sao_Paulo" });
check(first['input[name="invoice_date"]'] === "2026-02-28" &&
    first['input[name="due_date"]'] === "2026-03-30",
    "applyDefaults fills both empty date inputs");
nodes['input[name="invoice_date"]'].value = "2026-02-20";
nodes['input[name="due_date"]'].value = "2026-03-20";
const second = sp.applyDefaults(fakeDocument, [
    { selector: 'input[name="invoice_date"]' },
    { selector: 'input[name="due_date"]', days: 30 },
], { now: SPRING, zone: "America/Sao_Paulo" });
check(second['input[name="invoice_date"]'] === undefined &&
    nodes['input[name="invoice_date"]'].value === "2026-02-20" &&
    nodes['input[name="due_date"]'].value === "2026-03-20",
    "a manually changed date survives a later default pass");
nodes['input[name="invoice_date"]'].value = "   ";
sp.applyDefaults(fakeDocument, [{ selector: 'input[name="invoice_date"]' }],
    { now: SPRING, zone: "America/Sao_Paulo" });
check(nodes['input[name="invoice_date"]'].value === "2026-02-28",
    "a whitespace-only value is treated as empty");

/* ── the real inline scripts of all three partials ──────────────────────── */
function inlineScript(html) {
    const blocks = html.match(/<script>([\s\S]*?)<\/script>/g) || [];
    if (!blocks.length) throw new Error("partial has no inline script");
    return blocks[blocks.length - 1].replace(/^<script>/, "").replace(/<\/script>$/, "");
}

function renderPartial(rel, zone, now) {
    const html = read(rel);
    const document = createDocument();
    document.body.innerHTML = html.replace(/<script>[\s\S]*?<\/script>/g, "");
    const sandbox = {
        console,
        Intl,
        Math,
        Number,
        Object,
        Array,
        String,
        Error,
        isNaN,
        isFinite,
        encodeURIComponent,
        setTimeout,
        clearTimeout,
        document,
        localStorage: storage({ "gb-timezone": zone }),
        Date: frozenDate(now),
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    run(sandbox, read("js/gb-datetime.js"), "gb-datetime.js");
    run(sandbox, read("billing/billing-dates.js"), "billing-dates.js");
    run(sandbox, inlineScript(html), rel);
    return { document, sandbox };
}

const invoice = renderPartial("billing/partials/invoice-form.html", "America/Sao_Paulo", SPRING);
check(valueOf(invoice.document, 'input[name="invoice_date"]') === "2026-02-28",
    "invoice form defaults to February 28 in São Paulo");
check(valueOf(invoice.document, 'input[name="due_date"]') === "2026-03-30",
    "invoice form due date defaults to March 30 in São Paulo");

const quote = renderPartial("billing/partials/quote-form.html", "America/Sao_Paulo", SPRING);
check(valueOf(quote.document, 'input[name="quote_date"]') === "2026-02-28",
    "quote form defaults to February 28 in São Paulo");
check(valueOf(quote.document, 'input[name="valid_until"]') === "2026-03-30",
    "quote valid-until defaults to March 30 in São Paulo");

const payment = renderPartial("billing/partials/payment-form.html", "America/Sao_Paulo", SPRING);
check(valueOf(payment.document, 'input[name="payment_date"]') === "2026-02-28",
    "payment form defaults to February 28 in São Paulo");

const invoiceUtc = renderPartial("billing/partials/invoice-form.html", "UTC", SPRING);
check(valueOf(invoiceUtc.document, 'input[name="invoice_date"]') === "2026-03-01" &&
    valueOf(invoiceUtc.document, 'input[name="due_date"]') === "2026-03-31",
    "UTC control keeps the March 1 / March 31 defaults");

/* Tokyo at 05:00 on March 1 is already tomorrow; every form follows the zone. */
const TOKYO = new Date("2026-02-28T20:00:00Z");
const invoiceTokyo = renderPartial("billing/partials/invoice-form.html", "Asia/Tokyo", TOKYO);
check(valueOf(invoiceTokyo.document, 'input[name="invoice_date"]') === "2026-03-01" &&
    valueOf(invoiceTokyo.document, 'input[name="due_date"]') === "2026-03-31",
    "invoice form follows Tokyo into March 1");
const quoteTokyo = renderPartial("billing/partials/quote-form.html", "Asia/Tokyo", TOKYO);
check(valueOf(quoteTokyo.document, 'input[name="quote_date"]') === "2026-03-01" &&
    valueOf(quoteTokyo.document, 'input[name="valid_until"]') === "2026-03-31",
    "quote form follows Tokyo into March 1");
const paymentTokyo = renderPartial("billing/partials/payment-form.html", "Asia/Tokyo", TOKYO);
check(valueOf(paymentTokyo.document, 'input[name="payment_date"]') === "2026-03-01",
    "payment form follows Tokyo into March 1");

/* ── line-item recalculation leaves the operator's dates alone ──────────── */
function invoiceRecalc() {
    const qty = { value: "2" };
    const price = { value: "10.00" };
    const lineTotal = { textContent: "$0.00" };
    const item = {
        querySelector(selector) {
            if (selector.indexOf("quantity") !== -1) return qty;
            if (selector.indexOf("unit_price") !== -1) return price;
            if (selector === ".line-item-total") return lineTotal;
            return null;
        },
    };
    qty.closest = function () { return item; };
    const invoiceDate = { value: "2026-02-20" };
    const dueDate = { value: "2026-03-20" };
    const totals = {
        "invoice-subtotal": { textContent: "" },
        "invoice-tax": { textContent: "" },
        "invoice-total": { textContent: "" },
    };
    const form = {
        querySelectorAll(selector) { return selector === ".line-item" ? [item] : []; },
        addEventListener() {},
    };
    const document = {
        getElementById(id) { return id === "invoice-form" ? form : totals[id] || null; },
        querySelector(selector) {
            if (selector === 'input[name="invoice_date"]') return invoiceDate;
            if (selector === 'input[name="due_date"]') return dueDate;
            return null;
        },
        createElement() { return { style: {}, appendChild() {} }; },
        addEventListener() {},
    };
    const html = read("billing/partials/invoice-form.html");
    const sandbox = {
        console, Intl, Math, Number, Object, Array, String, Error, isNaN, isFinite,
        document, localStorage: storage({ "gb-timezone": "America/Sao_Paulo" }),
        Date: frozenDate(SPRING),
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    run(sandbox, read("billing/billing-dates.js"), "billing-dates.js");
    run(sandbox, inlineScript(html), "invoice-form.html");
    sandbox.updateLineTotal(qty);
    return { invoiceDate, dueDate, totals, lineTotal };
}

const recalc = invoiceRecalc();
check(recalc.invoiceDate.value === "2026-02-20" && recalc.dueDate.value === "2026-03-20",
    "changing line items never rewrites manually entered invoice dates");
check(recalc.totals["invoice-total"].textContent === "$20.00" && recalc.lineTotal.textContent === "$20.00",
    "line-item recalculation still updates the totals");

function quoteRecalc() {
    const qty = { value: "3" };
    const price = { value: "5.00" };
    const lineTotal = { textContent: "$0.00" };
    const item = {
        querySelector(selector) {
            if (selector.indexOf("quantity") !== -1) return qty;
            if (selector.indexOf("unit_price") !== -1) return price;
            if (selector === ".line-item-total") return lineTotal;
            return null;
        },
    };
    const quoteDate = { value: "2026-02-15" };
    const validUntil = { value: "2026-03-15" };
    const totals = {
        "quote-subtotal": { textContent: "" },
        "quote-discount": { textContent: "" },
        "quote-total": { textContent: "" },
    };
    const document = {
        querySelectorAll() { return [item]; },
        querySelector(selector) {
            if (selector === 'input[name="quote_date"]') return quoteDate;
            if (selector === 'input[name="valid_until"]') return validUntil;
            if (selector === 'select[name="discount_type"]') return { value: "none" };
            if (selector === 'input[name="discount_value"]') return { value: "0" };
            return null;
        },
        getElementById(id) { return totals[id] || null; },
        createElement() { return { style: {}, appendChild() {} }; },
        addEventListener() {},
    };
    const html = read("billing/partials/quote-form.html");
    const sandbox = {
        console, Intl, Math, Number, Object, Array, String, Error, isNaN, isFinite,
        document, localStorage: storage({ "gb-timezone": "America/Sao_Paulo" }),
        Date: frozenDate(SPRING),
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    run(sandbox, read("billing/billing-dates.js"), "billing-dates.js");
    run(sandbox, inlineScript(html), "quote-form.html");
    sandbox.updateQuoteTotals();
    return { quoteDate, validUntil, totals };
}

const quoteRecalcResult = quoteRecalc();
check(quoteRecalcResult.quoteDate.value === "2026-02-15" &&
    quoteRecalcResult.validUntil.value === "2026-03-15",
    "recalculating quote totals never rewrites manually entered dates");
check(quoteRecalcResult.totals["quote-total"].textContent === "$15.00",
    "quote recalculation still updates the total");

console.log(passed + " passed, " + failures.length + " failed");
if (failures.length) process.exit(1);
