#!/usr/bin/env node
"use strict";

// #3228 — approval failures must remain visible to assistive technology.
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const source = fs.readFileSync(
    path.join(__dirname, "..", "..", "chat", "chat-goals.js"),
    "utf8"
);

assert(source.includes('code === "error-goals-automation-forbidden"'), "forbidden approval maps to a refusal state");
assert(source.includes('code === "error-goals-automation-invalid"'), "invalid approval maps to a refusal state");
assert.strictEqual((source.match(/stateEl\.setAttribute\("role", "status"\)/g) || []).length, 1);
assert.strictEqual((source.match(/stateEl\.setAttribute\("aria-live", "polite"\)/g) || []).length, 1);
assert.strictEqual((source.match(/stateEl\.setAttribute\("aria-atomic", "true"\)/g) || []).length, 1);
assert(source.includes('setState(card, stateForResult(result))'), "live card state is updated on approval refusal");
console.log("#3228 approval/refusal live states passed");
