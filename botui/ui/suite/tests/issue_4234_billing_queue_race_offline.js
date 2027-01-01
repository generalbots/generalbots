#!/usr/bin/env node
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const guards = require("../billing/billing-reconciliation-guards.js");
const source = fs.readFileSync(require.resolve("../billing/billing-reconciliation.js"), "utf8");

function element() {
    return {
        value: "", children: [], dataset: {}, setAttribute() {},
        addEventListener(name, fn) { this[name] = fn; },
        querySelectorAll() { return this.children; },
        replaceChildren(...nodes) { this.children = nodes; },
        append(...nodes) { this.children.push(...nodes); }
    };
}
const fields = new Map();
function field(id) {
    if (!fields.has(id)) fields.set(id, element());
    return fields.get(id);
}
const input = name => field("billing-recon-" + name);
const pending = [];
const window = { BillingReconciliationGuards: guards, console };
vm.runInNewContext(source, {
    window, URLSearchParams,
    document: {
        getElementById: field, querySelector: () => element(),
        querySelectorAll: () => [], createElement: element
    },
    fetch: () => new Promise(resolve => pending.push(body =>
        resolve({ok: true, text: async () => JSON.stringify(body)})))
});
const {loadQueue} = window.BillingReconciliation;
const event = {test_mode: true, id: "one", currency: "USD", amount_minor: 399, state: "retryable"};
async function check() {
    const queue = input("queue");
    const controls = ["invoice", "subscription", "reason", "retry", "dismiss"].map(input);
    input("review").querySelectorAll = () => controls;
    const first = loadQueue();
    pending.shift()({events: [event]});
    await first;
    assert.match(queue.children[0].children[0].textContent, /Test event/);
    queue.click({target: {closest: () => queue.children[0]}});
    const detail = pending.shift();
    for (const key of ["invoice", "subscription", "reason"]) input(key).value = "old";
    const old = loadQueue();
    const stale = pending.shift();
    input("currency").value = "EUR";
    const current = loadQueue();
    for (const key of ["invoice", "subscription", "reason"]) assert.equal(input(key).value, "");
    assert.equal(queue.children.length, 0);
    pending.shift()({events: []});
    await current;
    stale({events: [event]});
    detail({event});
    await old;
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(queue.children[0].dataset.eventId, undefined);
    assert.equal(input("retry").disabled, true);
    assert.match(input("selected").textContent, /Select an unmatched event/);
    const refresh = loadQueue();
    pending.shift()({events: [event]});
    await refresh;
    for (const state of ["retryable", "applied"]) {
        queue.click({target: {closest: () => queue.children[0]}});
        pending.shift()({event: {...event, state}});
        await new Promise(resolve => setImmediate(resolve));
        assert.match(input("selected").textContent, /Excluded from financial totals/);
        for (const control of controls) assert.equal(control.disabled, state === "applied");
    }
    console.log("PASS: currency changes invalidate stale queue and detail responses");
}
check().catch(error => {console.error(error); process.exitCode = 1;});
