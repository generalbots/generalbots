#!/usr/bin/env node
"use strict";
// #4240 — Cloud customer usage validation, display states and bounded GET fan-out.
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../../../..");
const Usage = require(path.join(ROOT, "botui/ui/cloud/js/cloud-ai-usage.js"));
const HTML = fs.readFileSync(path.join(ROOT, "botui/ui/cloud/llm.html"), "utf8");
const ID = (n) => `00000000-0000-4000-8000-${String(n).padStart(12, "0")}`;
function response(status, body) { return { ok: status >= 200 && status < 300, json: async () => body }; }
function usage(id) {
  return {
    subscription_id: id, customer_org_id: ID(10), seller_org_id: ID(11), provider_org_id: ID(11),
    bot_id: ID(12), offer_id: ID(13), rate_revision_id: ID(14), sku: "synthetic-ai", status: "active",
    as_of: "2026-01-01T12:00:00Z", period_start: "2026-01-01T00:00:00Z", period_end: "2026-02-01T00:00:00Z",
    reset_timezone: "UTC", allowance_mode: "limited", included_units: 100,
    allowance_meter: { limit_units: 100, used_units: 40, remaining_units: 60 }, used_included_units: 40,
    remaining_included_units: 60, prepaid_remaining_units: 15, total_remaining_units: 75,
    unlimited_advertised: false, hard_cap_units: 200, hard_cap_remaining_units: 150,
    overage_consented: false, overage_rate_micros_per_unit: 100, currency: "usd", key_ownership: "provider_paid",
    next_use_charge: { kind: "included" }, platform_fee_micros_per_unit: 0, topup_review_pending_units: 0,
    provider_can_view_prompts: false
  };
}
(async function () {
  const goodId = ID(1);
  assert(Usage.validUsage(goodId, usage(goodId)), "complete matching usage payload is accepted");
  const mismatch = usage(ID(2));
  assert(!Usage.validUsage(goodId, mismatch), "mismatched subscription ID is rejected");
  for (const field of ["status", "allowance_mode", "key_ownership"]) {
    const bad = usage(goodId); bad[field] = "unexpected";
    assert(!Usage.validUsage(goodId, bad), `${field} enum is checked`);
  }
  for (const status of ["active", "past_due", "canceled"]) { const item = usage(goodId); item.status = status; assert(Usage.validUsage(goodId, item)); }
  for (const mode of ["limited", "unlimited", "unknown"]) { const item = usage(goodId); item.allowance_mode = mode; assert(Usage.validUsage(goodId, item)); }
  for (const owner of ["byok", "provider_paid", "platform_fee"]) { const item = usage(goodId); item.key_ownership = owner; assert(Usage.validUsage(goodId, item)); }
  const charges = [
    { kind: "included" }, { kind: "prepaid" }, { kind: "overage", micros: 100, currency: "usd" },
    { kind: "overage_requires_consent", quoted_micros: 100, currency: "usd" },
    { kind: "blocked", reason: "limit" }, { kind: "byok", platform_fee_micros: 10, currency: "usd" }
  ];
  for (const charge of charges) { const item = usage(goodId); item.next_use_charge = charge; assert(Usage.validUsage(goodId, item), `charge kind ${charge.kind} is accepted`); }
  const badCharge = usage(goodId); badCharge.next_use_charge = { kind: "platform_fee" };
  assert(!Usage.validUsage(goodId, badCharge), "unsupported charge enum is rejected");
  const badCount = usage(goodId); badCount.prepaid_remaining_units = -1;
  assert(!Usage.validUsage(goodId, badCount), "negative balances are rejected");
  const badCap = usage(goodId); badCap.hard_cap_remaining_units = 201;
  assert(!Usage.validUsage(goodId, badCap), "remaining hard cap cannot exceed configured cap");
  const canReadPrompts = usage(goodId); canReadPrompts.provider_can_view_prompts = true;
  assert(!Usage.validUsage(goodId, canReadPrompts), "provider prompt access is rejected");

  const denied = await Usage.load(async () => response(403, { error: "forbidden" }), "t");
  assert.deepStrictEqual(denied, { state: "unavailable", items: [] });
  const malformed = await Usage.load(async () => response(200, ["not-a-uuid"]), "t");
  assert.deepStrictEqual(malformed, { state: "unavailable", items: [] });
  const duplicate = await Usage.load(async () => response(200, [goodId, goodId]), "t");
  assert.deepStrictEqual(duplicate, { state: "unavailable", items: [] });

  let active = 0, peak = 0;
  const ids = Array.from({ length: 11 }, (_, index) => ID(index + 20));
  const bounded = await Usage.load(async (url, options) => {
    assert.strictEqual(options.method, "GET");
    if (url.endsWith("/mine")) return response(200, ids);
    active++; peak = Math.max(peak, active);
    await new Promise((resolve) => setTimeout(resolve, 2));
    active--;
    return response(200, usage(decodeURIComponent(url.split("/").at(-2))));
  }, "synthetic", 3);
  assert.strictEqual(bounded.items.length, ids.length);
  assert(peak <= 3 && peak > 1, `detail fan-out is bounded (peak ${peak})`);

  assert(HTML.includes("usage.allowance_mode === 'limited'") && HTML.includes("usage.allowance_mode === 'unlimited'"), "unknown and unlimited allowances do not render zero as balance");
  assert(HTML.includes("usage.allowance_mode === 'limited' && Number.isSafeInteger(usage.total_remaining_units)"), "combined remaining units are visible alongside the included and prepaid breakdown");
  assert(HTML.includes("cloud-ai-usage-total-remaining"), "combined balance has a localized label");
  assert(HTML.includes("usage.hard_cap_remaining_units"), "actual remaining hard cap is shown");
  assert(HTML.includes("usage.key_ownership === 'provider_paid'") && HTML.includes("cloud-ai-usage-key-platform-fee"), "platform fees are not labeled provider-funded");
  const locales = ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"];
  const keys = ["cloud-ai-usage-included-remaining", "cloud-ai-usage-unlimited", "cloud-ai-usage-allowance-unknown",
    "cloud-ai-usage-prepaid-remaining", "cloud-ai-usage-total-remaining", "cloud-ai-usage-hard-cap-remaining", "cloud-ai-usage-no-hard-cap",
    "cloud-ai-usage-key-platform-fee", "cloud-ai-usage-charge-included", "cloud-ai-usage-charge-prepaid",
    "cloud-ai-usage-charge-overage", "cloud-ai-usage-charge-consent", "cloud-ai-usage-charge-blocked", "cloud-ai-usage-charge-byok"];
  for (const locale of locales) {
    const source = fs.readFileSync(path.join(ROOT, `botlib/locales/${locale}/cloud-pages.ftl`), "utf8");
    for (const key of keys) assert(new RegExp(`^${key}\\s*=\\s*\\S`, "m").test(source), `${locale} has ${key}`);
  }
  console.log("issue_4240_ai_usage_ui_offline: all checks passed");
})().catch((error) => { console.error(error); process.exitCode = 1; });
