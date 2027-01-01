#!/usr/bin/env node
"use strict";

/*
 * #4655 — provider workspace quota_policy inputs/display/audit and runtime
 * enforcement wiring for pinned partner storage and LLM limits.
 * Run: node botui/ui/cloud/tests/issue_4655_partner_quota_runtime_ui_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const actions = read("botui/ui/cloud/js/cloud-provider-workspace-actions.js");
const workspace = read("botui/ui/cloud/js/cloud-provider-workspace.js");
const render = require(path.join(ROOT, "botui/ui/cloud/js/cloud-provider-workspace-render.js"));
const t = (key, fallback, params) => {
  let text = fallback == null ? key : fallback;
  if (params) Object.keys(params).forEach((name) => {
    text = String(text).split("{" + name + "}").join(String(params[name]));
  });
  return text;
};
const esc = (value) => String(value == null ? "" : value).replace(/[&<>"']/g, (ch) => ({
  "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"
})[ch]);

/* Offer form exposes structured quota_policy inputs and posts an object. */
const productsHtml = render.renderProducts([], [{
  id: "offer-1", name: "Growth", amount: "49", currency: "USD", billing_period: "monthly", revision: 2,
  quota_policy: {
    present: true, valid: true, schema_version: 1, policy_sha256: "abcdef0123456789abcdef",
    policy: {
      storage_bytes: 5 * 1024 * 1024 * 1024, bots: 5, users: 5, apps: 5, kb_documents: 50,
      messages_per_day: 200, api_calls_per_day: 2000, emails_per_day: 100, builds_per_day: 20,
      uploads_per_hour: 30, llm_tokens_per_day: 100000, llm_tokens_per_month: 2000000,
      llm_spend_micros_per_day: 1000000, llm_spend_micros_per_month: 10000000,
      throughput_per_minute: 120, concurrency: 5, reset: { period: "daily", timezone: "UTC" }
    }
  }
}], true, t, esc, { offers: [], packs: [] }, [{
  action: "partner_quota_pin", entity: "billing_recurring", entity_id: "contract-1",
  created_at: "2026-12-20T12:00:00Z",
  details: { offer_revision: 1, policy_sha256: "abcdef0123456789abcdef", outcome: "pinned" }
}, {
  action: "offer_revision_publish", entity: "provider_offer", entity_id: "offer-1",
  created_at: "2026-12-19T12:00:00Z",
  details: { plan: "growth", revision: 2, quota_policy_sha256: "abcdef0123456789abcdef" }
}]);
for (const token of [
  'id="provider-offer-quota-enabled"',
  'id="provider-offer-quota-storage-bytes"',
  'id="provider-offer-quota-bots"',
  'id="provider-offer-quota-llm-tokens-per-day"',
  'id="provider-offer-quota-llm-tokens-per-month"',
  'id="provider-offer-quota-llm-spend-micros-per-day"',
  'id="provider-offer-quota-llm-spend-micros-per-month"',
  'id="provider-offer-quota-reset-period"',
  'id="provider-offer-quota-reset-timezone"',
  'data-offer-quota="valid"',
  'data-quota-field="storage_bytes"',
  'data-quota-field="llm_tokens_per_day"',
  'data-provider-plan-audit="1"',
  'data-plan-audit-action="partner_quota_pin"',
  "Offer revision published"
]) assert.ok(productsHtml.includes(token), "missing " + token);

/* Missing/tampered policies render explicit warnings, not misleading values. */
const tampered = render.renderQuotaPolicy({ present: true, valid: false, error: "SnapshotHashMismatch" }, t, esc);
assert.ok(tampered.includes('data-offer-quota="invalid"') && tampered.includes("SnapshotHashMismatch"));
assert.ok(render.renderQuotaPolicy({ present: false, valid: true }, t, esc).includes('data-offer-quota="none"'));

/* Actions send requirements.quota_policy as an object and load plan audit. */
for (const token of [
  "readQuotaPolicy",
  "quota_policy",
  "provider-offer-quota-llm-tokens-per-day",
  "provider-offer-quota-llm-spend-micros-per-month",
  "/plans/audit",
  "st.cache.planAudit",
  "requirements: {}"
]) assert.ok(actions.includes(token), "actions missing " + token);
assert.ok(!actions.includes("requirements: []"));
assert.ok(workspace.includes("state.cache.planAudit || []"), "renderer receives loaded audit entries");

/* Runtime enforcement paths resolve pinned partner policy before catalog. */
const ledger = read("botserver/crates/botdrive/src/storage_ledger.rs");
for (const token of [
  "resolve_partner_contract_with_conn",
  "ContractResolutionInput",
  "resolve_storage_limit_for_contract",
  "pin.storage_limit()",
  "pinned_partner_storage_cap_overrides_platform_catalog_limit"
]) assert.ok(ledger.includes(token), "storage ledger missing " + token);

const llmCommon = read("botserver/crates/botbilling/src/llm_budget/store/common.rs");
const llmReserve = read("botserver/crates/botbilling/src/llm_budget/store/reserve.rs");
const llmSettle = read("botserver/crates/botbilling/src/llm_budget/store/settle.rs");
const llmSummary = read("botserver/crates/botbilling/src/llm_budget/store/summary.rs");
for (const source of [llmCommon, llmReserve, llmSettle, llmSummary]) {
  assert.ok(source.includes("resolve_llm_budget"), "LLM budget path does not resolve pinned policy");
}
assert.ok(llmCommon.includes("pin.llm_allowance()"));
assert.ok(!llmReserve.includes("LlmAllowance::for_plan"), "reserve must use pinned allowance");
assert.ok(!llmSummary.includes("LlmAllowance::for_plan(Some(&plan_id))"), "summary must use pinned allowance");
assert.ok(read("botserver/crates/botbilling/src/llm_budget/tests.rs")
  .includes("pinned_partner_llm_limits_override_platform_catalog_allowance"));

/* All ten locale catalogs cover the new quota form/display/audit keys. */
const requiredKeys = [
  "cloud-provider-offer-quota-legend",
  "cloud-provider-offer-quota-enable",
  "cloud-provider-offer-quota-storage-bytes",
  "cloud-provider-offer-quota-llm-tokens-per-day",
  "cloud-provider-offer-quota-llm-spend-micros-per-month",
  "cloud-provider-offer-quota-reset-period",
  "cloud-provider-offer-quota-valid",
  "cloud-provider-offer-quota-invalid-policy",
  "cloud-provider-plan-audit-title",
  "cloud-provider-plan-audit-empty",
  "cloud-provider-plan-audit-action-offer-publish",
  "cloud-provider-plan-audit-action-quota-pin"
];
for (const locale of ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"]) {
  const text = read(`botlib/locales/${locale}/cloud-provider-workspace.ftl`);
  for (const key of requiredKeys) {
    assert.ok(new RegExp(`^${key}\\s*=`, "m").test(text), `${locale} missing ${key}`);
  }
}

console.log("issue 4655 partner quota runtime/UI offline contract: PASS");
