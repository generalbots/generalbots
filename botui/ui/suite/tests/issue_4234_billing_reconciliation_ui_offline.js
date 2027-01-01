#!/usr/bin/env node
"use strict";

/* #4234 — guard the seller review form from out-of-order event details. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(
  path.join(root, "botui/ui/suite/billing/billing-reconciliation.js"),
  "utf8"
);
const billingHtml = fs.readFileSync(path.join(root, "botui/ui/suite/billing/billing.html"), "utf8");
const guards = require(path.join(root, "botui/ui/suite/billing/billing-reconciliation-guards.js"));

const helperSource = fs.readFileSync(
  path.join(root, "botui/ui/suite/billing/billing-reconciliation-guards.js"),
  "utf8"
);
assert.ok(source.includes("detailGeneration: 0"));
assert.ok(source.includes("var generation = guards.beginSelection(state, eventId, reasonInput)"));
assert.ok(source.includes("generation !== state.detailGeneration || state.selectedId !== eventId"));
assert.ok(source.includes("renderSelected(null, [])"));
assert.ok(source.includes("function guardAction()"));
assert.ok(source.includes("if (!guardAction()) throw new Error"));
assert.ok(billingHtml.indexOf("billing-reconciliation-guards.js") < billingHtml.indexOf("billing-reconciliation.js"),
  "action guards load before the reconciliation UI");
assert.ok(billingHtml.includes('data-view="reconciliation"') && billingHtml.includes('data-billing-reconciliation'),
  "the reconciliation tab and view are present in the Billing app");
assert.ok(billingHtml.includes('id="billing-recon-queue"') && billingHtml.includes('id="billing-recon-review"'),
  "the unmatched event queue and audited review form are mounted");
assert.ok(source.includes("/api/billing/reconciliation/summary") &&
  source.includes("/api/billing/reconciliation/queue") &&
  source.includes("/api/billing/reconciliation/export") &&
  source.includes("/api/billing/reconciliation/ledger.pdf"),
  "the mounted report uses the seller reconciliation API and exports");
assert.ok(helperSource.includes("state.selectedEvent = null"));
assert.ok(helperSource.includes("reasonInput.value = \"\""));
assert.ok(source.includes("guards.applyCorrectionTargets(invoice, subscription, correction)"),
  "every loaded event replaces both correction targets");
assert.equal((source.match(/if \(!guardAction\(\)\) return;/g) || []).length, 3,
  "review, retry, and dismiss handlers all block unavailable or busy actions");

const state = { selectedId: null, selectedEvent: null, detailGeneration: 0, busy: false };
const reason = { value: "correct event A" };
assert.equal(guards.actionBlockReason(state), "event-not-ready", "no selection cannot mutate");
const firstGeneration = guards.beginSelection(state, "event-A", reason);
assert.equal(reason.value, "", "switching to an event clears the previous audit reason");
assert.equal(guards.actionBlockReason(state), "event-not-ready", "loading detail cannot mutate");
state.selectedEvent = { id: "event-A" };
assert.equal(guards.actionBlockReason(state), null, "loaded selected event can mutate");
state.busy = true;
assert.equal(guards.actionBlockReason(state), "busy", "busy action blocks duplicate mutation");
state.busy = false;
state.selectedEvent = { id: "event-A" };
reason.value = "reason for A";
const secondGeneration = guards.beginSelection(state, "event-B", reason);
assert.equal(secondGeneration, firstGeneration + 1, "each event switch invalidates older detail responses");
assert.equal(reason.value, "", "switching event IDs clears the audit reason");
assert.equal(guards.actionBlockReason(state), "event-not-ready", "event B remains blocked while its detail loads");
state.selectedEvent = { id: "event-A" };
assert.equal(guards.actionBlockReason(state), "event-not-ready", "mismatched detail cannot mutate selected event B");
state.selectedEvent = { id: "event-B" };
assert.equal(guards.actionBlockReason(state), null, "event B can mutate after its own detail loads");

const invoiceTarget = { value: "invoice-A" };
const subscriptionTarget = { value: "subscription-A" };
guards.applyCorrectionTargets(invoiceTarget, subscriptionTarget, { invoice_id: "invoice-B" });
assert.equal(invoiceTarget.value, "invoice-B", "event B displays its own invoice correction");
assert.equal(subscriptionTarget.value, "", "event A's subscription correction is cleared for event B");
guards.applyCorrectionTargets(invoiceTarget, subscriptionTarget, {});
assert.equal(invoiceTarget.value, "", "an event without a correction clears the prior invoice target");
assert.equal(subscriptionTarget.value, "", "an event without a correction clears the prior subscription target");

assert.equal(guards.formatMinor(1250, "USD", "en-US"), "$12.50",
  "two-decimal currencies scale minor units by 100");
assert.equal(guards.formatMinor(1250, "JPY", "en-US"), "¥1,250",
  "zero-decimal currencies do not lose two digits");
assert.equal(guards.formatMinor(1250, "KWD", "en-US"), "KWD 1.250",
  "three-decimal currencies preserve their fractional minor unit");

["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"].forEach((locale) => {
  const catalog = fs.readFileSync(
    path.join(root, "botlib/locales", locale, "billing-reconciliation.ftl"), "utf8"
  );
  assert.match(catalog, /^billing-reconciliation-test-notice = .+$/m, locale + " test mode notice");
  assert.match(catalog, /^billing-reconciliation-event-not-ready = .+$/m, locale + " event guard copy");
  assert.match(catalog, /^billing-reconciliation-action-busy = .+$/m, locale + " busy copy");
});

console.log("issue 4234 Billing reconciliation selection and action guards offline: PASS");
