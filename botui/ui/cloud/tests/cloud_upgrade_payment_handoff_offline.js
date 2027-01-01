"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const compare = require("../../suite/js/cloud-plan-compare.js");

const ROOT = path.resolve(__dirname, "../../../..");
const offer = {
  offer_code: "standard-usd", sku: "shared", seller_branch_id: "seller-a",
  interval: "monthly", currency: "usd", unit_amount_minor: 399, trial_days: 0, revision: 2
};
const subscription = {
  id: "sub-1", subscription_id: "sub-1", plan_id: "free",
  status: "active", revision: "2026-01-01T00:00:00Z"
};

test("checkout handoff URL stays on the quote checkout path and rejects empty ids", () => {
  assert.equal(compare.checkoutHandoffUrl("quote-123"), "/cloud/checkout?quote_id=quote-123");
  assert.equal(compare.checkoutHandoffUrl("a/b c"), "/cloud/checkout?quote_id=a%2Fb%20c");
  assert.equal(compare.checkoutHandoffUrl(""), "");
  assert.equal(compare.checkoutHandoffUrl("   "), "");
  assert.equal(compare.checkoutHandoffUrl(null), "");
});

test("402 classification always returns payment_required with explicit previous-plan message", () => {
  const fromStatus = compare.classifyUpgradeError(402, { error: "checkout required" });
  assert.equal(fromStatus.code, "payment_required");
  assert.match(fromStatus.message, /previous plan remains active/i);
  const withQuote = compare.classifyUpgradeError(402, {
    error: "Payment confirmation is required before activating Standard; complete checkout for this quote first",
    quote_id: "quote-9"
  });
  assert.equal(withQuote.code, "payment_required");
  assert.equal(withQuote.checkoutUrl, "/cloud/checkout?quote_id=quote-9");
});

test("performUpgrade attaches quote checkout handoff on server 402", async () => {
  const calls = [];
  const request = async (url, init) => {
    calls.push({ url, body: init.body ? JSON.parse(init.body) : null });
    if (url.endsWith("/quotes")) {
      return { ok: true, status: 201, data: { quote: {
        quote_id: "quote-abc", quote_revision: 1, period: "monthly", currency: "USD"
      } } };
    }
    return {
      ok: false, status: 402,
      data: { success: false, error: "Payment confirmation is required before activating Standard; complete checkout for this quote first" }
    };
  };
  const result = await compare.performUpgrade({
    model: { subscription, offer, period: "monthly", currency: "usd" },
    subscription, offer, request, randomFn: () => "r1"
  });
  assert.equal(result.ok, false);
  assert.equal(result.stage, "upgrade");
  assert.equal(result.status, 402);
  assert.equal(result.error.code, "payment_required");
  assert.equal(result.error.checkoutUrl, "/cloud/checkout?quote_id=quote-abc");
  assert.equal(result.payload.quote_id, "quote-abc");
  assert.equal(calls.length, 2);
  assert.equal(calls[1].url, "/api/ui/billing/subscription/upgrade");
});

test("checkout handoff label is localized in every Cloud locale catalog", () => {
  for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
    const catalog = fs.readFileSync(path.join(ROOT, `botlib/locales/${locale}/cloud.ftl`), "utf8");
    assert.match(catalog, /^cloud-plan-review-continue-checkout = \S/m, `${locale} has handoff label`);
  }
});
