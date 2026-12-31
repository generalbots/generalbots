"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync(__dirname + "/../xrm/xrm-document-form.js", "utf8");
const sync = source.slice(source.indexOf("function hasConflicts()"), source.indexOf("function setCreatePending("));
function control(value) {
    return {
        value, hidden: true,
        setAttribute(key, val) { this[key] = val; },
        getAttribute(key) { return this[key]; },
        removeAttribute(key) { delete this[key]; }
    };
}
for (const formKind of ["quotes", "orders"]) {
    const refs = { form: {}, amount: control("37.25"), customer: control("Buyer"),
        title: control("Title"), currency: control("EUR"), error: control("") };
    const keys = { amount: "product:A", customer: "deal:A" };
    const state = { formKind, refs, edits: {}, editSources: {}, conflicts: {},
        fieldInput: name => refs[name], fieldSourceKey: name => keys[name],
        inheritedValue: () => "", effectiveCurrency: () => "EUR", t: (_, fallback) => fallback };
    vm.runInNewContext(sync, state);
    state.markEdited("amount", refs.amount.value);
    state.markEdited("customer", refs.customer.value);
    keys.amount = "product:B";
    keys.customer = "deal:B";
    state.syncInherited();
    assert.equal(refs.amount["aria-invalid"], "true");
    keys.amount = "product:A";
    state.syncInherited();
    assert.equal(refs.amount.value, "37.25");
    assert.equal(refs.amount["aria-invalid"], undefined);
    assert.equal(refs.customer["aria-invalid"], "true");
    assert.equal(refs.error.hidden, false);
    keys.customer = "deal:A";
    state.syncInherited();
    assert.equal(state.hasConflicts(), false);
    assert.equal(refs.error.hidden, true);
}
console.log("PASS quote and order selection changes clear only resolved conflicts");
