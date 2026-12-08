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
assert(source.includes('postJson("/api/goals/automation/approve", payload)'), "approval uses the existing automation endpoint");
assert(source.includes('setState(card, draft.key_result_id ? "approved" : "saved")'), "successful approval enters a terminal consent state");
assert(source.includes('result.body.run_id'), "approval response carries the bound run id into the card");
assert(source.includes('setState(card, "discarded")'), "discard transitions the card to discarded");
assert(source.includes('current.area.value = ""'), "discard clears the editable program");
assert(source.includes('if (state === "discarded") current.draft = null'), "discard removes the pending draft");
assert(source.includes('discarded: true'), "discard is terminal and cannot be approved afterward");
assert(source.includes('code === "draft_not_approved"'), "stale consent hashes are recognized");
assert(source.includes('return "expired"'), "stale consent is shown as expired");
assert(source.includes('stateEl.setAttribute("aria-atomic", "true")'), "discard/stale status updates are announced atomically");
assert(source.includes('discardBtn = makeButton("chat-autotask-draft-discard"'), "discard has an accessible named control");
console.log("#3228 approval/refusal live states passed");
