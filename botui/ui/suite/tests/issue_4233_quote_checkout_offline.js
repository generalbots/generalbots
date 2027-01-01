#!/usr/bin/env node
"use strict";

/*
 * #4233 — quote-bound checkout offline regression. Pins:
 *  - the browser renders only server quote snapshots (seller/issuer/due-now/
 *    recurring/terms/revision) and never derives checkout totals from a URL;
 *  - confirmation reuses one idempotency key per quote revision and reloads
 *    the quote for renewed consent when price/revision/terms changed;
 *  - missing settlement/processor price blocks payment with a localized error;
 *  - RBAC admits authenticated quote APIs and keeps confirm/checkout admin-only;
 *  - the public offer projection carries the seller branch binding;
 *  - new copy exists in all ten catalogs.
 * Run: node botui/ui/suite/tests/issue_4233_quote_checkout_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const Q = require(path.join(ROOT, "botui/ui/cloud/js/cloud-quote.js"));
const checkoutJs = read("botui/ui/cloud/js/cloud-checkout.js");
const plansJs = read("botui/ui/cloud/js/cloud-plans.js");
const checkoutHtml = read("botui/ui/cloud/checkout.html");
const plansHtml = read("botui/ui/cloud/plans.html");
const offersHtml = read("botui/ui/cloud/offers.html");
const calcJs = read("botui/ui/cloud/js/store/02_calc.js");
const checkoutCss = read("botui/ui/cloud/css/cloud-checkout.css");
const rbac = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs");
const billingApi = read("botserver/crates/botcloud/src/api/billing_api.rs");
const seed = read("botserver/crates/botproducts/src/cloud_offers_seed.rs");
const orgs = read("botserver/crates/botcloud/src/api/orgs.rs");
const quoteApi = read("botserver/crates/botcloud/src/api/quote_api.rs");
const quoteCheckout = read("botserver/crates/botcloud/src/api/quote_checkout.rs");

// Server offer projection binds the seller branch and only published revisions.
const offer = {
  offer_code: "shared",
  revision: 2,
  sku: "shared",
  entitlement_plan: "shared",
  interval: "monthly",
  currency: "usd",
  unit_amount_minor: 399,
  seller_branch_id: "11111111-1111-1111-1111-111111111111",
  public_name: "Standard"
};
const legacy = { offers: [{ id: "shared-solo", monthly_price: 3.99 }] };
assert.deepStrictEqual(Q.publishedOffers(legacy), []);
const published = Q.publishedOffers({
  projection: "products_published_revisions",
  offers: [offer]
});
assert.strictEqual(published.length, 1);
assert.ok(Q.selectPublishedOffer(published, "shared", "monthly"));
assert.strictEqual(Q.selectPublishedOffer(published, "shared", "yearly"), null);
const checkoutUrl = Q.quoteCheckoutUrl(offer);
assert.match(checkoutUrl, /^\/cloud\/checkout\?offer=shared&seller=11111111-1111-1111-1111-111111111111/);
assert.match(checkoutUrl, /period=monthly/);
assert.match(checkoutUrl, /revision=2/);
assert.ok(!/payload|total=/.test(checkoutUrl), "selection URL carries no price/total");

// Server quote snapshot is the only source of order review values.
const quote = {
  quote_id: "22222222-2222-2222-2222-222222222222",
  quote_revision: 2,
  offer_revision: 2,
  seller_name: "Seller Co",
  legal_issuer: "Seller Legal LLC",
  offer_code: "shared",
  currency: "usd",
  period: "monthly",
  subtotal_minor: 399,
  discount_minor: 0,
  tax_minor: 0,
  total_minor: 399,
  due_now_minor: 399,
  recurring_amount_minor: 399,
  next_charge_date: "2027-01-21",
  trial_days: 14,
  tax_basis: "exclusive",
  terms_version: "2026-12",
  valid_until: "2026-12-21T23:00:00Z",
  status: "review",
  lines: [{ description: "Standard monthly", quantity: 1, amount_minor: 399 }]
};
assert.doesNotMatch(Q.renderReviewHtml(quote, { externalStatus: true }), /data-order-state/);
assert.match(Q.renderReviewHtml(quote), /data-order-state/);
assert.match(checkoutJs, /externalStatus: true/);
assert.match(checkoutJs, /result.data.error === "csrf_validation_failed"/);
const html = Q.renderReviewHtml(quote, {
  t: (key, fallback) => fallback || key,
  requiresConsent: true,
  consentChecked: false
});
for (const needle of [
  'class="order-review"',
  "Sold by",
  "Legal issuer",
  "Due now",
  "Recurring",
  "Next charge",
  "Terms version",
  "Quote revision",
  "Valid until",
  "data-order-due-now",
  "data-order-issuer",
  "data-order-terms",
  "id=\"quote-consent\"",
  "role=\"status\"",
  "aria-live=\"polite\"",
  "Standard monthly"
]) {
  assert.ok(html.includes(needle), `order review must include ${needle}`);
}
assert.match(html, /Seller Co/);
assert.match(html, /Seller Legal LLC/);
assert.match(html, /data-quote-revision="2"/);
assert.match(html, /data-offer-revision="2"/);

// Idempotency key is stable per quote revision and changes with the revision.
const storeData = {};
const storage = {
  getItem: (key) => (Object.prototype.hasOwnProperty.call(storeData, key) ? storeData[key] : null),
  setItem: (key, value) => {
    storeData[key] = String(value);
  }
};
const key1 = Q.ensureIdempotencyKey(storage, quote, () => "rand-a");
const key2 = Q.ensureIdempotencyKey(storage, quote, () => "rand-b");
assert.strictEqual(key1, key2, "retry/reload reuses the same idempotency key");
const nextQuote = Object.assign({}, quote, { quote_revision: 3, total_minor: 499 });
const key3 = Q.ensureIdempotencyKey(storage, nextQuote, () => "rand-c");
assert.notStrictEqual(key1, key3, "a new quote revision gets a new key");
assert.deepStrictEqual(Q.buildConfirmBody(quote, key1), {
  quote_revision: 2,
  expected_offer_revision: 2,
  idempotency_key: key1
});

// Renewed consent is required when price/revision/terms changed.
assert.strictEqual(Q.requiresRenewedConsent(quote, nextQuote), true);
assert.strictEqual(Q.requiresRenewedConsent(quote, Object.assign({}, quote)), false);

// Refusals map to localized messages and reload only for repriced/renewed quotes.
const settlement = Q.classifyConfirmError(409, {
  message: "checkout refused: settlement profile missing"
});
assert.strictEqual(settlement.code, "settlement_profile_missing");
assert.strictEqual(settlement.reloadQuote, false);
assert.match(settlement.messageKey, /settlement-missing/);
const rustSettlement = Q.classifyConfirmError(409, {
  message: "checkout refused: Refused(QuoteService(MissingSettlementProfile))"
});
assert.strictEqual(rustSettlement.code, "settlement_profile_missing");
const priceMissing = Q.classifyConfirmError(409, {
  message: "checkout refused: processor price missing"
});
assert.strictEqual(priceMissing.code, "processor_price_missing");
const rustPrice = Q.classifyConfirmError(409, {
  message: "checkout refused: Refused(ProcessorPriceMissing)"
});
assert.strictEqual(rustPrice.code, "processor_price_missing");
const stale = Q.classifyConfirmError(409, {
  message: "checkout refused: QuoteRevisionMismatch { expected: 1, actual: 2 }"
});
assert.strictEqual(stale.reloadQuote, true);
assert.match(stale.messageKey, /revision-changed/);
const terms = Q.classifyConfirmError(409, {
  message: "checkout refused: TermsVersionChanged"
});
assert.strictEqual(terms.reloadQuote, true);

// Client modules use server quotes and reject the legacy serialized payload.
assert.match(checkoutJs, /requestJson\("\/quotes"/);
assert.match(checkoutJs, /\/quotes\/" \+ encodeURIComponent\(quote\.quote_id\) \+ "\/confirm"/);
assert.match(checkoutJs, /Q\.buildConfirmBody\(quote, key\)/);
assert.match(checkoutJs, /Q\.ensureIdempotencyKey\(window\.sessionStorage, quote\)/);
assert.match(checkoutJs, /Q\.renderReviewHtml\(quote/);
assert.match(checkoutJs, /requiresRenewedConsent/);
assert.match(checkoutJs, /X-CSRF-Token/);
assert.match(checkoutJs, /csrf_token=/);
assert.match(
  checkoutJs,
  /quoteClosed\(quote\)[\s\S]*?cloud-quote-already-confirmed/,
  "reloading an accepted quote must show the confirmed state, not a loading message"
);
assert.ok(!/params\.get\('payload'\)/.test(checkoutJs), "checkout must not parse the legacy payload");
assert.ok(!/payload\.total/.test(checkoutJs), "checkout must not render client totals");
assert.match(plansJs, /publishedOffers/);
assert.match(plansJs, /quoteCheckoutUrl\(offer\)/);
assert.ok(!/checkout\?payload=/.test(plansJs), "plans must not send serialized price payloads");
assert.ok(!/monthlyAmount \* 12 \* 0\.8/.test(plansJs), "plans must not calculate yearly prices locally");
assert.ok(!/checkout\?payload=/.test(offersHtml));
assert.ok(!/checkout\?payload=/.test(calcJs));
assert.ok(!/checkout\?payload=/.test(orgs), "org creation must route via quote selection, not payload");

assert.ok(
  checkoutHtml.indexOf("/cloud/js/cloud-quote.js") >= 0 &&
    checkoutHtml.indexOf("/cloud/js/cloud-quote.js") <
      checkoutHtml.indexOf("/cloud/js/cloud-checkout.js"),
  "checkout loads quote helpers before the checkout controller"
);
assert.match(checkoutHtml, /id="checkout-submit"/);
assert.match(checkoutHtml, /id="checkout-status"[^>]*role="status"/);
assert.match(plansHtml, /\/cloud\/js\/cloud-quote\.js/);
assert.match(checkoutCss, /\.order-review dl\s*\{[\s\S]*grid-template-columns/);
assert.match(checkoutCss, /min-block-size:\s*44px/);
assert.match(checkoutCss, /@media \(max-width: 420px\)/);
assert.match(checkoutCss, /:focus-visible/);

// RBAC catalogue admits the quote routes and keeps private writes gated.
assert.match(rbac, /RoutePermission::new\("\/api\/cloud\/quotes", "POST", ""\)/);
assert.match(rbac, /RoutePermission::new\("\/api\/cloud\/quotes\/\*\*", "GET", ""\)/);
assert.match(
  rbac,
  /RoutePermission::new\("\/api\/cloud\/quotes\/\*\*", "POST", ""\)[\s\S]*?with_roles\(vec!\["Admin"\.into\(\), "SuperAdmin"\.into\(\)\]\)/
);
assert.match(rbac, /RoutePermission::new\("\/api\/cloud\/checkout", "POST", ""\)/);
assert.match(rbac, /RoutePermission::new\("\/api\/cloud\/checkout\/success", "GET", ""\)/);
assert.match(rbac, /RoutePermission::new\("\/api\/cloud\/provider\/offers", "GET", ""\)/);

// The public confirm endpoint must run the full order/invoice/session path,
// not a second divergent confirmation that leaves the order without invoice.
assert.match(quoteApi, /super::quote_checkout::handle_quote_checkout/);
assert.match(quoteApi, /quote_revision: Some\(body\.quote_revision\)/);
assert.match(quoteApi, /idempotency_key: Some\(body\.idempotency_key\)/);
assert.match(quoteCheckout, /quote_id,/);
assert.match(quoteCheckout, /voucher_remaining_uses: opaque\.voucher_remaining_uses/);
assert.match(quoteCheckout, /org_id: quote\.seller_branch_id/);
assert.match(
  quoteCheckout,
  /confirmation\.existing && confirmation\.order\.invoice_id\.is_some\(\)/,
  "retrying an accepted order without an invoice must continue the invoice path"
);
const checkoutSuccess = read("botserver/crates/botcloud/src/api/checkout_success.rs");
const checkoutBinding = read("botserver/crates/botcloud/src/api/checkout_binding.rs");
assert.match(checkoutSuccess, /authenticated_invoice_org_id/);
assert.match(checkoutSuccess, /invoice\.org_id == invoice\.branch_id/);
assert.match(quoteCheckout, /checkout_commit_lock/);
assert.match(quoteCheckout, /drop\(commit_guard\);\s*drop\(conn\);/);
assert.ok(
  quoteCheckout.indexOf("drop(conn);") > 0 &&
    quoteCheckout.indexOf("drop(conn);") < quoteCheckout.indexOf(".create_customer("),
  "checkout must release the DB connection before remote processor calls"
);
assert.match(checkoutBinding, /pub\(crate\) fn legacy_processor_scope_required/);
assert.match(checkoutSuccess, /legacy_processor_scope_required\(has_quote_metadata\)/);
assert.match(checkoutSuccess, /has_quote_metadata[\s\S]*?contains_key\("quote_id"\)/);
assert.ok(
  !/service\.confirm_quote\(ConfirmQuoteRequest/.test(quoteApi),
  "confirm endpoint must not bypass the durable invoice/session flow"
);

// Public offer projection carries seller_branch_id for quote creation.
assert.match(seed, /pub fn all_public_offers_with_seller/);
assert.match(billingApi, /CloudOfferStore::published_catalog\(&mut conn, chrono::Utc::now\(\)\)/);
assert.ok(billingApi.includes("ListedOffer { seller_branch_id, offer }"));

// All ten catalogs carry the new localized copy.
const required = [
  "cloud-review-order",
  "cloud-sold-by",
  "cloud-legal-issuer",
  "cloud-due-now",
  "cloud-next-charge",
  "cloud-terms-version",
  "cloud-quote-revision",
  "cloud-review-consent-label",
  "cloud-quote-expired",
  "cloud-quote-revision-changed",
  "cloud-checkout-settlement-missing",
  "cloud-plans-unavailable",
  "cloud-quote-trial"
];
for (const locale of ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/cloud.ftl`);
  for (const key of required) {
    assert.ok(new RegExp(`^${key} = \\S`, "m").test(catalog), `${locale} has ${key}`);
  }
}

console.log("issue 4233 quote-bound checkout: PASS");
