"use strict";
/*
 * #3388 — People directory de-duplication regression (offline).
 *
 * Run: node botui/ui/suite/people/tests/dedupe_test.js
 *
 * The directory folds exact duplicates (same normalized email, or same name
 * plus phone) into the richest record and keeps the other ids for an explicit
 * merge, so a person never appears twice and nothing is deleted silently.
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const source = path.resolve(__dirname, "../modules/people-state/04_profile_actions.js");
const scope = { state: { contacts: [], directoryAll: [] } };
const sandbox = {
    window: { __peopleScope: scope },
    document: {
        readyState: "complete",
        cookie: "",
        getElementById: () => null,
        querySelector: () => null,
        createElement: () => ({ setAttribute: () => {}, async: false }),
        head: { append: () => {} },
        addEventListener: () => {},
    },
    console,
};
sandbox.globalThis = sandbox;
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(source, "utf8"), sandbox, { filename: source });

assert.strictEqual(typeof scope.dedupeContacts, "function", "dedupeContacts is exported");

const rich = {
    id: "1", firstName: "Ana", lastName: "Souza", email: "A@Example.com",
    phone: "", company: "Acme", title: "Developer", notes: "",
};
const thin = { id: "2", firstName: "Ana", lastName: "Souza", email: "a@example.com" };
const other = { id: "3", firstName: "Bia", lastName: "Lima", email: "b@example.com" };
const phoneA = { id: "4", firstName: "Caio", lastName: "Reis", phone: "+55 11 9999-0000" };
const phoneB = { id: "5", firstName: "Caio", lastName: "Reis", phone: "551199990000" };
const noKey = { id: "6", firstName: "", lastName: "", email: "", phone: "" };

const result = scope.dedupeContacts([thin, rich, other, phoneA, phoneB, noKey]);

assert.strictEqual(result.items.length, 4, "duplicates collapse to one row each");
const primary = result.items.find((contact) => contact.id === "1");
assert.ok(primary, "the richest record survives");
assert.deepStrictEqual(Array.from(primary.duplicateIds), ["2"], "the duplicate id is kept for an explicit merge");
assert.strictEqual(result.index.get("2"), "1", "the duplicate resolves to its primary");
assert.ok(result.items.some((contact) => contact.id === "3"), "distinct people stay separate");
assert.strictEqual(result.index.get("4"), "4");
assert.deepStrictEqual(
    Array.from(result.items.find((contact) => contact.id === "4").duplicateIds),
    ["5"],
    "name + normalized phone also de-duplicates",
);
assert.ok(result.items.some((contact) => contact.id === "6"), "a row without a key is never dropped");

const empty = scope.dedupeContacts([]);
assert.strictEqual(empty.items.length, 0, "an empty directory stays empty");

console.log("[PASS] people de-duplication keeps one row, keeps duplicate ids and drops nothing");
