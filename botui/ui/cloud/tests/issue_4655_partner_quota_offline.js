#!/usr/bin/env node
"use strict";

/*
 * #4655 — partner offer-revision quota policies, safety ceilings, checkout /
 * webhook activation pinning and operator audit API wiring.
 * Run: node botui/ui/cloud/tests/issue_4655_partner_quota_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const activation = read("botserver/crates/botcloud/src/partner_plan/activation.rs");
const publish = read("botserver/crates/botcloud/src/partner_plan/publish.rs");
const products = read("botserver/crates/botcloud/src/provider_workspace/products.rs");
const routes = read("botserver/crates/botcloud/src/provider_workspace/routes.rs");
const checkoutSuccess = read("botserver/crates/botcloud/src/api/checkout_success.rs");
const quoteCheckout = read("botserver/crates/botcloud/src/api/quote_checkout.rs");
const webhook = read("botserver/crates/botcloud/src/webhook/configure_webhook_routes.rs");
const slugify = read("botserver/crates/botcloud/src/integration/slugify.rs");
const actions = read("botui/ui/cloud/js/cloud-provider-workspace-actions.js");
const ceilings = read("botserver/crates/botbilling/src/partner_quota/ceilings.rs");
const resolver = read("botserver/crates/botbilling/src/partner_quota/store.rs");
const toast = read("botserver/crates/botbilling/src/partner_quota/tests.rs");

// Existing resolver/ceiling contracts stay the single source of truth.
assert.ok(ceilings.includes("PlatformCeilings::default") && ceilings.includes("check_policy"));
assert.ok(ceilings.includes("CeilingExceeded") && ceilings.includes("OperatorOverride"));
assert.ok(resolver.includes("pin_contract_snapshot") && resolver.includes("load_offer_revision_snapshot"));
assert.ok(resolver.includes("PinnedSnapshotMissing"));

// Activation helper now has real database callers on both settlement paths.
assert.ok(activation.includes("pub fn activate_quote_contract"));
assert.ok(activation.includes("pub fn quote_partner_plan_key"));
assert.ok(activation.includes("resolve_quote_activation_context"));
assert.ok(activation.includes("pin_provider_offer_to_contract("), "reuses scoped pin helper with audit");
assert.ok(activation.includes("encode_partner_plan_key"));
assert.ok(activation.includes('email: "system:checkout"'), "service settlement actor is attributable");
assert.ok(activation.includes("provider_branch_id != context.seller_branch_id"), "branch mismatch rejected");

assert.ok(quoteCheckout.includes('"offer_id".to_string()'));
assert.ok(quoteCheckout.includes('"plan".to_string(), quote.entitlement_plan.clone()'));
const settlement = read("botserver/crates/botcloud/src/api/checkout_settlement.rs");
for (const source of [checkoutSuccess, webhook]) {
  assert.ok(source.includes("resolve_quote_activation_context"), "settlement resolves signed activation context");
  assert.ok(source.includes("quote_partner_plan_key"), "settlement derives partner plan key");
  assert.ok(source.includes("activate_with_partner"), "settlement passes partner binding to subscription activation");
  assert.ok(source.includes("partner_plan_key.as_deref()"), "subscription stores partner key");
  assert.ok(source.includes("activate_quote_contract"), "settlement pins accepted revision");
  assert.ok(source.includes("context.customer_branch_id"), "quote contract belongs to buyer branch");
  assert.ok(source.includes("subscription_branch_id"), "subscription uses verified customer branch");
}
assert.ok(settlement.includes("plan_key_override,"), "subscription stores partner key override");
assert.ok(settlement.includes("subscription_branch_id.unwrap_or(invoice.branch_id)"), "subscription uses verified customer branch");
assert.ok(slugify.includes("pub plan_key_override: Option<&'a str>"));
assert.ok(slugify.includes("Some(explicit) if !explicit.trim().is_empty() => explicit.trim().to_string()"));

// Audit visibility API is mounted and scoped to provider Products read.
assert.ok(products.includes("list_provider_partner_plan_audit"));
assert.ok(products.includes("crate::partner_plan::list_partner_plan_audit"));
assert.ok(routes.includes('"/api/cloud/provider/workspaces/:provider_org_id/plans/audit"'));
assert.ok(routes.includes("get(list_provider_partner_plan_audit)"));
assert.ok(publish.includes("list_partner_plan_audit"));

// A published offer revision validates/ seals structured policy and audit.
assert.ok(publish.includes("prepare_offer_requirements"));
assert.ok(publish.includes("offer_quota_payload"));
assert.ok(publish.includes("offer_revision_publish") && publish.includes("partner_quota_pin"));
assert.ok(products.includes("prepared_requirements.requirements"));
assert.ok(products.includes('"quota_policy": prepared_requirements'));

// The partner publish form sends an object, never a JSON array.
assert.ok(actions.includes("requirements: {}"), "provider offer form sends a valid object");
assert.ok(!actions.includes("requirements: []"), "provider offer form must not send an array");

// The billing docs describe activation pinning and operator audit visibility.
const billing = read("botbook/src/07-user-interface/apps/billing.md");
assert.ok(billing.includes("partner:<offer_id>:<revision>"));
assert.ok(billing.includes("plans/audit"));
assert.ok(billing.includes("webhook settlement"));

// Existing pure tests cover two providers, ceilings, revision pinning and scope.
assert.ok(toast.includes("partner_policy_above_platform_ceiling_is_rejected_unless_operator_tier_allows"));
assert.ok(toast.includes("revision") || toast.includes("pinned"));

console.log("issue 4655 partner quota activation/audit offline contract: PASS");
