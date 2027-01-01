"use strict";

/*
 * #4235 — upgrade transition integrity offline guard. Pins the server-side
 * rejection of missing revision/expiry and paid activation without a settled
 * receipt, plus the client error classification that keeps the previous plan.
 * Run: node botui/ui/cloud/tests/issue_4235_upgrade_integrity_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const compare = require(path.join(ROOT, "botui/ui/suite/js/cloud-plan-compare.js"));
const handler = read("botserver/crates/botbilling/src/billing_ui/handle_subscription_upgrade.rs");

assert.ok(handler.includes("expected_revision is required; reload the subscription before upgrading"));
assert.ok(!/None => subscription\.updated_at/.test(handler));
assert.ok(handler.includes("load_durable_quote"), "server-priced quote is loaded from durable storage");
assert.ok(handler.includes("Quote not found for this account"), "missing server quote is refused");
assert.ok(!handler.includes("quote_expires_at is required"), "client expiry hints are no longer trusted");
assert.ok(handler.includes("StatusCode::PAYMENT_REQUIRED"));
assert.ok(handler.includes("Payment confirmation is required before activating Standard"));
assert.ok(handler.indexOf("StatusCode::PAYMENT_REQUIRED") < handler.indexOf("billing_recurring::plan_key.eq"));
assert.ok(handler.includes("updated_at.eq(expected_revision)"));

const pending = compare.classifyUpgradeError(402, {
  error: "Payment confirmation is required before activating Standard; complete checkout for this quote first"
});
assert.equal(pending.code, "payment_required");
assert.match(pending.message, /previous plan remains active/i);
assert.equal(compare.classifyUpgradeError(409, { error: "Payment was declined" }).code, "payment_declined");

console.log("[PASS] issue #4235 upgrade integrity offline guard");
