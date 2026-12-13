#!/usr/bin/env node
"use strict";

// #3372 — a consent is bound to the exact (objective, key result) it was
// drafted for. Switching the form to another target can never match it.
const fs = require("fs");
const path = require("path");
const { assert, load } = require("./3373_3374_harness.js");

const { app } = load(["01_state_utils.js", "15a_autotask_consent.js"], {});
const A = { objective: "obj-a", keyResult: "kr-a" };
const B = { objective: "obj-b", keyResult: "kr-b" };

const draftA = app.autotaskConsentTarget(A.objective, A.keyResult);
const draftB = app.autotaskConsentTarget(B.objective, B.keyResult);
assert(draftA && draftB, "a complete pair has a consent target");
assert.notStrictEqual(draftA.key, draftB.key, "two key results have distinct consent keys");
assert.strictEqual(draftA.key, "obj-a::kr-a", "the key names both ids");

assert(app.autotaskConsentMatches(draftA, draftA), "the same target approves");
assert(!app.autotaskConsentMatches(draftA, draftB), "A never approves under B");
assert(!app.autotaskConsentMatches(draftB, draftA), "B never approves under A");
assert(!app.autotaskConsentMatches(draftA, null), "a cleared selection has no consent");
assert(!app.autotaskConsentMatches(null, draftA), "a consent without a target never approves");

const partial = app.autotaskConsentTarget("obj-a", "");
assert.strictEqual(partial, null, "a missing key result cannot hold a consent");
const nullObjective = app.autotaskConsentTarget("", "kr-a");
assert.strictEqual(nullObjective, null, "a missing objective cannot hold a consent");

// The same objective with another key result is a different consent.
const sibling = app.autotaskConsentTarget(A.objective, "kr-a2");
assert.notStrictEqual(sibling.key, draftA.key, "sibling key results are distinct");
assert(!app.autotaskConsentMatches(draftA, sibling),
    "a draft for A is not actionable for A's sibling");

const source = fs.readFileSync(
    path.join(__dirname, "..", "modules", "15_autotask_wizard.js"),
    "utf8",
);
assert(source.indexOf("drafts.set(target.key") !== -1,
    "drafts are stored per target, not per form position");
assert(source.indexOf("data-target-objective") !== -1 &&
    source.indexOf("data-target-kr") !== -1,
    "the mounted consent names its target");
assert(source.indexOf("event.stopPropagation()") !== -1 &&
    source.indexOf("goals-autotask-target-changed") !== -1,
    "a stale card is stopped before its approve handler runs");

console.log("3372 consent binding: PASS");
