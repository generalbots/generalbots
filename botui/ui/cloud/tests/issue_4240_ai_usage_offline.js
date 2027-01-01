"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../..");
const page = fs.readFileSync(path.join(root, "botui/ui/cloud/llm.html"), "utf8");
const renderer = fs.readFileSync(path.join(root, "botui/ui/cloud/js/cloud-ai-usage.js"), "utf8");
const api = fs.readFileSync(path.join(root, "botserver/crates/botcloud/src/ai_subscription/api.rs"), "utf8");
const store = fs.readFileSync(path.join(root, "botserver/crates/botcloud/src/ai_subscription/store_summary.rs"), "utf8");
const sandbox = { window: {}, globalThis: {}, Number, String };
vm.runInNewContext(renderer, sandbox);
const render = sandbox.window.CloudAiUsage.render;
const translate = (_key, fallback, values) => fallback.replace(/\{(\w+)\}/g, (_, name) => String(values && values[name]));

const summary = (overrides = {}) => Object.assign({
  allowance_mode: "limited", included_units: 100, used_included_units: 70,
  total_remaining_units: 30, unlimited_advertised: false,
  provider_org_id: "Seller A", as_of: "2026-05-01T12:00:00Z", period_end: "2026-06-01T00:00:00Z",
  key_ownership: "provider_paid", next_use_charge: { kind: "prepaid" }, topup_review_pending_units: 0
}, overrides);

const limited = render(summary(), translate);
assert.match(limited, /<meter/);
assert.match(limited, /30 units remaining/);
assert.match(limited, /Provider-funded inference/);
assert.match(limited, /Next use: prepaid credits/);
assert.match(limited, /2026-06-01/);
assert.match(limited, /Spending cap/);
assert.doesNotMatch(limited, /prompt|response|secret|attachment/i);

for (const value of [
  summary({ allowance_mode: "unlimited", unlimited_advertised: true, included_units: null }),
  summary({ allowance_mode: "limited", included_units: 0 }),
  summary({ allowance_mode: "unknown", included_units: null })
]) assert.doesNotMatch(render(value, translate), /<meter/);
assert.match(render(summary({ allowance_mode: "unlimited", unlimited_advertised: true }), translate), /Unlimited included usage/);
assert.match(render(summary({ allowance_mode: "limited", included_units: 0 }), translate), /No included units/);
assert.match(render(summary({ allowance_mode: "unknown", included_units: null }), translate), /Allowance not available/);
assert.match(render(summary({ key_ownership: "byok", next_use_charge: { kind: "byok" } }), translate), /your provider key \(BYOK\)/i);
assert.match(render(summary({ next_use_charge: { kind: "overage_requires_consent" } }), translate), /overage requires consent/);
assert.match(render(summary({ provider_name: "<img src=x>", provider_org_id: null }), translate), /&lt;img src=x&gt;/);
assert.match(render(null), /role="status"/);
assert.match(sandbox.window.CloudAiUsage.renderSubscriptions([], null, translate), /No active AI subscriptions/);
assert.match(sandbox.window.CloudAiUsage.renderSubscriptions(["00000000-0000-4000-8000-000000000001"], "00000000-0000-4000-8000-000000000001", translate), /00000000-0000-4000-8000-000000000001/);

assert.match(page, /cloud-ai-usage\.js/);
assert.match(page, /cloud\/ai\/subscriptions\//);
assert.match(page, /subscription_id/);
assert.match(page, /ai\/subscriptions\/mine/);
assert.match(page, /ai-subscription-picker/);
assert.match(page, /Authorization.*Bearer.*token/);
assert.equal((api.match(/pub async fn handle_my_subscriptions\(/g) || []).length, 1);
assert.match(store, /WHERE customer_org_id = \$1 AND customer_branch_id = \$2/);
assert.match(api, /Result<Json<Vec<Uuid>>/);

const keys = [
  "cloud-ai-usage-title", "cloud-ai-usage-unavailable", "cloud-ai-allowance-meter", "cloud-ai-unlimited",
  "cloud-ai-units-remaining", "cloud-ai-zero-allowance", "cloud-ai-allowance-unknown", "cloud-ai-next-included",
  "cloud-ai-next-prepaid", "cloud-ai-next-overage", "cloud-ai-next-consent", "cloud-ai-next-blocked",
  "cloud-ai-next-byok", "cloud-ai-key-byok", "cloud-ai-key-provider", "cloud-ai-key-platform",
  "cloud-ai-provider-unknown", "cloud-ai-as-of-unknown", "cloud-ai-reset-unknown", "cloud-ai-allowance-label",
  "cloud-ai-provider-label", "cloud-ai-key-label", "cloud-ai-charge-label", "cloud-ai-reset-label",
  "cloud-ai-as-of-label", "cloud-ai-topup-review-label", "cloud-ai-charge-unknown"
];
for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = fs.readFileSync(path.join(root, `botlib/locales/${locale}/cloud-pages.ftl`), "utf8");
  for (const key of keys) assert.match(catalog, new RegExp(`^${key} =`, "m"), `${locale} missing ${key}`);
}

const usageLoader = page.slice(page.indexOf("async function loadSubscriptionUsage"), page.indexOf("async function renderAiUsage"));
require("node:test")("cookie-only Directory session loads the scoped subscription list", async () => {
  const regions = { "ai-usage-panel": { setAttribute(k,v) { this[k] = v; } }, "ai-usage-status": { removeAttribute() {} }, "ai-subscription-picker-region": {} };
  const calls = [];
  await vm.runInNewContext(usageLoader + "\nloadSubscriptionUsage();", {
    token: null, URLSearchParams, gbT: translate,
    document: { getElementById: id => regions[id] },
    window: { CloudAiUsage: sandbox.window.CloudAiUsage, location: { search: "" } },
    fetch: async (url, options) => {
      calls.push({ url, options });
      return { ok: true, json: async () => [] };
    },
  });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, "/api/cloud/ai/subscriptions/mine");
  assert.equal(calls[0].options.credentials, "same-origin");
  assert.equal(calls[0].options.headers.Authorization, undefined);
  assert.match(regions["ai-usage-status"].textContent, /No AI subscriptions/);
  assert.equal(regions["ai-usage-panel"]["aria-busy"], "false");
});

const rootRead = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const pipelineBudget = rootRead("botserver/src/core/bot/pipeline/llm_budget.rs");
const hostedAdapter = rootRead("botserver/src/core/bot/pipeline/llm_subscription_budget.rs");
const hostedLedger = rootRead("botserver/crates/botcloud/src/ai_subscription/hosted_inference.rs");
assert.match(pipelineBudget, /reserve_hosted_turn/, "hosted inference reserves against the AI subscription ledger");
assert.match(pipelineBudget, /release_hosted_turn/, "failed hosted inference releases reservations");
assert.match(pipelineBudget, /settle_hosted/, "hosted inference settles actual tokens");
assert.match(pipelineBudget, /cfg\(feature = "saas"\)/, "subscription ledger bridge is feature-gated");
assert.match(hostedLedger, /reserve_hosted_inference/, "hosted adapter reserves through the AI ledger");
assert.match(hostedLedger, /settle_usage/, "hosted adapter settles actual usage");
assert.match(hostedLedger, /release_usage/, "hosted adapter releases failed attempts");
const aiSubscription = rootRead("botserver/crates/botcloud/src/ai_subscription/mod.rs");
assert.match(aiSubscription, /active_subscription_for_bot/);
assert.match(aiSubscription, /AI_INPUT_COMPONENT/);
assert.match(aiSubscription, /AI_OUTPUT_COMPONENT/);
const providerRoutes = rootRead("botserver/crates/botcloud/src/provider_workspace/routes.rs");
assert.match(providerRoutes, /\/ai\/offers/);
assert.match(providerRoutes, /\/ai\/packs/);
assert.match(providerRoutes, /\/ai\/usage/);
const providerAi = rootRead("botserver/crates/botcloud/src/provider_workspace/ai.rs");
assert.match(providerAi, /ProductsWrite/);
assert.match(providerAi, /BillingRead/);
assert.match(providerAi, /provider_usage_summary/);
const providerCustomers = rootRead("botserver/crates/botcloud/src/provider_workspace/customers.rs");
assert.match(providerCustomers, /ai_usage_ledger/);
assert.match(providerCustomers, /includes_prompt_content/);
const providerRenderer = rootRead("botui/ui/cloud/js/cloud-provider-workspace-render.js");
assert.match(providerRenderer, /provider-ai-offer-form/);
assert.match(providerRenderer, /provider-ai-pack-form/);
assert.match(providerRenderer, /provider-ai-usage/);
const providerActions = rootRead("botui/ui/cloud/js/cloud-provider-workspace-actions.js");
assert.match(providerActions, /\/ai\/offers/);
assert.match(providerActions, /\/ai\/packs/);
assert.match(providerActions, /\/ai\/usage/);
