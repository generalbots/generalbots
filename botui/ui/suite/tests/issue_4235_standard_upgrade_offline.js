#!/usr/bin/env node
"use strict";

/*
 * #4235 — Standard in-place comparison/upgrade offline regression. Pins:
 *  - Standard resolves to the persisted `shared` tier for plans, offers and
 *    checkout selection;
 *  - one comparison model separates display labels, offers and limits and
 *    renders numeric/unlimited/unknown honestly;
 *  - opening/previewing never creates a trial or charge; only the explicit
 *    upgrade action posts quote-bound, revision-bound, idempotent requests;
 *  - unchanged existing Standard, trial-used, cancelled and no-subscription
 *    states never fabricate success;
 *  - Cloud plans, Suite Settings and the public compare fragment all expose
 *    the transition entry points and localized keys in all ten catalogs.
 * Run: node botui/ui/suite/tests/issue_4235_standard_upgrade_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const C = require(path.join(ROOT, "botui/ui/suite/js/cloud-plan-compare.js"));

const plans = {
  free: {
    id: "free",
    name: "Free",
    limits: { messages_per_day: 10, storage_mb: 20, bots: 1, api_calls_per_day: 100, kb_documents: 10, apps: null }
  },
  shared: {
    id: "shared",
    technical_id: "shared",
    display_name: "Standard",
    name: "Standard",
    aliases: ["standard"],
    limits: { messages_per_day: null, storage_mb: 51200, bots: 5, users: 5, api_calls_per_day: null, kb_documents: 100, apps: 5 }
  },
  "private-cloud": {
    id: "private-cloud",
    name: "Private Cloud",
    limits: { messages_per_day: null, storage_mb: null, bots: null, users: null }
  }
};

const offer = {
  offer_code: "shared",
  revision: 2,
  sku: "shared",
  entitlement_plan: "shared",
  interval: "monthly",
  currency: "usd",
  unit_amount_minor: 399,
  tax_basis: "exclusive",
  trial_days: 14,
  seller_branch_id: "11111111-1111-1111-1111-111111111111",
  seller_name: "Provider A"
};
const yearlyOffer = Object.assign({}, offer, {
  offer_code: "shared-yearly",
  revision: 1,
  interval: "yearly",
  unit_amount_minor: 3990
});
const offers = [offer];

function model(overrides) {
  return C.buildModel(Object.assign({
    plans,
    offers,
    organizations: { organizations: [{ id: "o1", plan: "free", bots_count: 1 }] },
    services: {
      services: [{
        id: "22222222-2222-2222-2222-222222222222",
        subscription_id: "22222222-2222-2222-2222-222222222222",
        plan_id: "free",
        display_name: "Free",
        status: "active",
        revision: "2026-12-20T10:00:00Z",
        amount_minor: 0,
        currency: "USD",
        term: "monthly",
        description: "free - active"
      }]
    },
    signedIn: true,
    period: "monthly",
    now: "2026-12-23T12:00:00Z"
  }, overrides || {}));
}

// Alias resolution: Standard is only the public label of persisted shared.
assert.strictEqual(C.canonicalPlanId("standard"), "shared");
assert.strictEqual(C.canonicalPlanId(" Standard "), "shared");
assert.strictEqual(C.canonicalPlanId("shared"), "shared");
assert.strictEqual(C.displayPlanName("standard", plans), "Standard");
assert.strictEqual(C.displayPlanName("shared", plans), "Standard");
assert.ok(C.offerMatchesPlan(offer, "standard"));
assert.ok(C.selectPublishedOffer(offers, "standard", "monthly"));
assert.strictEqual(C.selectPublishedOffer(offers, "standard", "yearly"), null);
assert.deepStrictEqual(C.availablePeriods(offers, "standard"), ["monthly"]);
assert.deepStrictEqual(C.availablePeriods([offer, yearlyOffer], "standard"), ["monthly", "yearly"]);
assert.deepStrictEqual(C.publishedOffers({ offers: [{ id: "legacy" }] }), []);

// Numeric vs unlimited vs unknown values are kept distinct.
assert.deepStrictEqual(C.formatLimitValue(5), { kind: "numeric", text: "5" });
assert.strictEqual(C.formatLimitValue(null).kind, "unlimited");
assert.strictEqual(C.formatLimitValue(undefined).kind, "unknown");
assert.strictEqual(C.formatLimitValue(NaN).kind, "unknown");
assert.strictEqual(C.formatStorageValue(51200).text, "50 GB");
assert.strictEqual(C.formatStorageValue(null).kind, "unlimited");
assert.strictEqual(C.formatStorageValue(undefined).kind, "unknown");

// Statuses accepted by the issue: guest, trial-eligible, previous-trial,
// existing Shared, cancelled and Private.
assert.strictEqual(model({ signedIn: false, services: null, organizations: null }).status, "guest");
assert.strictEqual(model().status, "trial_eligible");
assert.strictEqual(model({
  services: { services: [Object.assign({}, model().subscription, {
    previous_trial_end: "2026-09-01T00:00:00Z",
    description: "shared - 14 Day Trial"
  })] }
}).status, "trial_used");
assert.strictEqual(model({
  organizations: { organizations: [{ plan: "shared", bots_count: 2 }] },
  services: { services: [{ id: "s", plan_id: "shared", status: "active", revision: "r1", description: "shared - active" }] }
}).status, "existing_standard");
assert.strictEqual(model({
  services: { services: [Object.assign({}, model().subscription, { status: "cancelled", plan_id: "shared" })] }
}).status, "cancelled");
assert.strictEqual(model({
  organizations: { organizations: [{ plan: "private-cloud" }] },
  services: { services: [] }
}).status, "private");

// Preview (model + render) is pure: no fetch/POST and no trial creation.
const freeModel = model();
const freeHtml = C.renderCompareHtml(freeModel, {
  t: (key, fallback, params) => {
    let text = fallback == null ? key : String(fallback);
    if (params) Object.keys(params).forEach((name) => { text = text.split("{" + name + "}").join(String(params[name])); });
    return text;
  }
});
for (const needle of [
  'role="dialog"',
  'aria-modal="true"',
  'aria-labelledby="plan-review-title"',
  'data-plan-review-status',
  'data-plan-review-seller',
  'data-plan-review-tax',
  'data-plan-review-recurring',
  'data-plan-review-due-today',
  'data-plan-review-payment',
  'data-plan-review-trial',
  'data-plan-review-trial-end',
  'data-plan-review-cancel',
  'data-plan-upgrade',
  'data-plan-review-stay',
  "Stay on Free",
  "Compare Standard",
  "Provider A",
  "Tax excluded",
  "14-day free trial eligible (not started until you confirm)",
  "No payment required today.",
  "Cancel anytime from Billing before the next renewal."
]) {
  assert.ok(freeHtml.includes(needle), `compare panel must include ${needle}`);
}
assert.match(freeHtml, /data-plan-review-due-today>[^<]*\$0\.00/);
assert.match(freeHtml, /data-plan-review-recurring>[^<]*\$3\.99/);
assert.match(freeHtml, /data-value-kind="unlimited"/);
assert.match(freeHtml, /data-value-kind="unknown"/);

const existingModel = model({
  organizations: { organizations: [{ plan: "shared", bots_count: 2 }] },
  services: { services: [{ id: "s", plan_id: "shared", status: "active", revision: "r1", description: "shared - active" }] }
});
const existingHtml = C.renderCompareHtml(existingModel, { t: (key, fallback) => fallback || key });
assert.ok(existingHtml.includes("You already have Standard. Your rate, term and renewal stay unchanged."));
assert.ok(!existingHtml.includes("data-plan-upgrade"), "existing Standard has no upgrade action");

const usedModel = model({
  services: { services: [Object.assign({}, model().subscription, {
    previous_trial_end: "2026-09-01T00:00:00Z",
    description: "shared - 14 Day Trial"
  })] }
});
const usedHtml = C.renderCompareHtml(usedModel, { t: (key, fallback) => fallback || key });
assert.match(usedHtml, /data-plan-review-due-today>[^<]*\$3\.99/);
assert.ok(usedHtml.includes("Payment method required."));
assert.ok(usedHtml.includes("Trial not available"));

// A missing offer cannot establish payment requirements or a used trial.
const unavailable = C.renderCompareHtml(model({ offers: [] }));
assert.ok(!unavailable.includes("a trial was already used"));
assert.ok(!unavailable.includes("Payment method required."));
assert.ok(unavailable.includes("data-plan-review-trial>Unknown"));
assert.ok(unavailable.includes("data-plan-review-payment>Unknown"));
const noTrial = C.renderCompareHtml(model({ offers: [{ ...offer, trial_days: 0 }] }));
assert.ok(noTrial.includes("data-plan-review-trial>None"));
assert.ok(!noTrial.includes("a trial was already used"));

// Yearly pricing appears only when the seller publishes an annual offer.
const monthlyOnly = model({ period: "yearly", offers: [offer] });
assert.strictEqual(monthlyOnly.period, "monthly");
const monthlyOnlyHtml = C.renderCompareHtml(monthlyOnly, { t: (key, fallback) => fallback || key });
assert.ok(monthlyOnlyHtml.includes("Annual term is not published"));
const yearlyModel = model({ period: "yearly", offers: [offer, yearlyOffer] });
assert.strictEqual(yearlyModel.period, "yearly");
assert.strictEqual(yearlyModel.amountMinor, 3990);

// Idempotency key is stable per subscription/revision/quote and retryable.
const storeData = {};
const storage = {
  getItem: (key) => (Object.prototype.hasOwnProperty.call(storeData, key) ? storeData[key] : null),
  setItem: (key, value) => { storeData[key] = String(value); }
};
const sub = freeModel.subscription;
const quote = {
  quote_id: "33333333-3333-3333-3333-333333333333",
  valid_until: "2026-12-23T12:30:00Z",
  period: "monthly",
  currency: "usd"
};
const key1 = C.ensureUpgradeKey(storage, sub, quote.quote_id, () => "a");
const key2 = C.ensureUpgradeKey(storage, sub, quote.quote_id, () => "b");
assert.strictEqual(key1, key2);
const payload = C.buildUpgradePayload(sub, quote, key1, { period: "monthly", currency: "usd" });
assert.strictEqual(payload.plan_id, "standard");
assert.strictEqual(payload.subscription_id, sub.id);
assert.strictEqual(payload.expected_revision, sub.revision);
assert.strictEqual(payload.quote_id, quote.quote_id);
assert.ok(!Object.prototype.hasOwnProperty.call(payload, "quote_expires_at"),
  "client must not send a trusted quote expiry hint");
assert.strictEqual(payload.idempotency_key, key1);
assert.strictEqual(payload.term, "monthly");
assert.strictEqual(payload.currency, "USD");

// Error classification keeps the previous plan and never claims success.
assert.strictEqual(C.classifyUpgradeError(409, { error: "Payment was declined" }).code, "payment_declined");
assert.strictEqual(C.classifyUpgradeError(409, { error: "Payment settlement confirmation is required before activating Standard" }).code, "settlement_required");
assert.strictEqual(C.classifyUpgradeError(409, { error: "A recorded trial voucher is required before starting a Standard trial" }).code, "trial_voucher_required");
assert.strictEqual(C.classifyUpgradeError(409, { error: "Quote expired" }).code, "quote_expired");
assert.strictEqual(C.classifyUpgradeError(409, { error: "Subscription changed in another tab" }).reload, true);
assert.strictEqual(C.classifyUpgradeError(404, { error: "Subscription not found for this account" }).code, "subscription_missing");
assert.strictEqual(C.classifyUpgradeError(401, { error: "Missing" }).code, "sign_in");

function fakeRequest(handler) {
  const calls = [];
  const request = (url, init) => {
    calls.push({ url, init, body: init && init.body ? JSON.parse(init.body) : null });
    return Promise.resolve(handler(url, init, calls.length));
  };
  request.calls = calls;
  return request;
}

// No matching subscription -> zero requests, no fabricated success.
const noSubModel = model({ services: { services: [] } });
const noSubRequest = fakeRequest(() => { throw new Error("must not request"); });
const asyncResults = (async function () {
  let result = await C.performUpgrade({ model: noSubModel, subscription: null, offer, request: noSubRequest });
  assert.strictEqual(noSubRequest.calls.length, 0);
  assert.strictEqual(result.ok, false);
  assert.strictEqual(result.error.code, "subscription_missing");

// Quote creation refusal stops before the upgrade POST.
const quoteFailer = fakeRequest(() => ({ ok: false, status: 409, data: { error: "offer cannot be priced" } }));
  result = await C.performUpgrade({ model: freeModel, subscription: sub, offer, request: quoteFailer });
  assert.strictEqual(quoteFailer.calls.length, 1);
  assert.strictEqual(quoteFailer.calls[0].url, "/api/cloud/quotes");
  assert.strictEqual(result.ok, false);
  assert.strictEqual(result.stage, "quote");

// Declined payment keeps the previous plan and returns no success.
const declineRequest = fakeRequest((url) => {
  if (url === "/api/cloud/quotes") return { ok: true, status: 200, data: { quote } };
  return { ok: false, status: 409, data: { success: false, error: "Payment was declined; the previous plan remains active" } };
});
  result = await C.performUpgrade({ model: freeModel, subscription: sub, offer, request: declineRequest, storage });
  assert.strictEqual(declineRequest.calls.length, 2);
  assert.strictEqual(declineRequest.calls[1].url, "/api/ui/billing/subscription/upgrade");
  assert.strictEqual(result.ok, false);
  assert.strictEqual(result.error.code, "payment_declined");
  assert.match(result.error.message, /previous plan remains active/i);

// Accepted upgrade posts exact revision/quote/idempotency and reports success once.
const acceptRequest = fakeRequest((url) => {
  if (url === "/api/cloud/quotes") return { ok: true, status: 200, data: { quote } };
  return { ok: true, status: 200, data: { success: true, changed: true, status: "applied", revision: "2026-12-23T12:00:01Z" } };
});
  result = await C.performUpgrade({ model: freeModel, subscription: sub, offer, request: acceptRequest, storage });
  assert.strictEqual(acceptRequest.calls.length, 2);
  assert.strictEqual(acceptRequest.calls[0].url, "/api/cloud/quotes");
  assert.strictEqual(acceptRequest.calls[0].body.seller_branch_id, offer.seller_branch_id);
  assert.strictEqual(acceptRequest.calls[0].body.sku, "shared");
  assert.strictEqual(acceptRequest.calls[1].url, "/api/ui/billing/subscription/upgrade");
  assert.deepStrictEqual(acceptRequest.calls[1].body, Object.assign({}, payload, {
    idempotency_key: result.payload.idempotency_key
  }));
  assert.strictEqual(result.ok, true);
  assert.strictEqual(result.changed, true);
  return result;
})();

// Static UI/API contracts for the browser entry points.
const plansHtml = read("botui/ui/cloud/plans.html");
const plansJs = read("botui/ui/cloud/js/cloud-plans.js");
const quoteJs = read("botui/ui/cloud/js/cloud-quote.js");
const compareJs = read("botui/ui/suite/js/cloud-plan-compare.js");
const compareCss = read("botui/ui/suite/css/plan-compare.css");
const settingsIndex = read("botui/ui/suite/settings/index.html");
const workspaceCard = read("botui/ui/suite/settings/settings-workspace-card.js");
const settingsActions = read("botui/ui/suite/settings/settings-actions.js");
const cloudUi = read("botserver/crates/botcloud/src/cloud_ui.rs");
const cloudProxy = read("botui/src/ui_server/cloud.rs");
const checkout = read("botserver/crates/botcloud/src/api/checkout.rs");
const catalog = read("botserver/crates/botcloud/src/api/catalog.rs");
const apiMod = read("botserver/crates/botcloud/src/api/mod.rs");
const routesPublic = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs");
const billingUi = read("botserver/crates/botbilling/src/billing_ui/handle_subscription_upgrade.rs");
const billingUiMod = read("botserver/crates/botbilling/src/billing_ui/mod.rs");
const billingAdmin = read("botserver/crates/botbilling/src/billing_admin/handle_subscription_upgrade.rs");
const upgradePolicy = read("botserver/crates/botbilling/src/plans/upgrade.rs");
const upgradeStore = read("botserver/crates/botbilling/src/plans/upgrade_store.rs");
const upgradeMigration = read("botserver/migrations/7.2.6-billing-standard-upgrade/up.sql");
const billingSchema = read("botschema/src/billing/upgrade.rs");

for (const needle of [
  'id="plan-review"',
  'class="plan-invite"',
  'data-plan-compare="shared"',
  'hx-get="/cloud/partials/plans/standard/compare"',
  'hx-target="#plan-review"',
  'aria-controls="plan-review"',
  'data-i18n="cloud-compare-standard"',
  'data-i18n="cloud-stay-free"',
  'data-i18n="cloud-welcome-standard"',
  'id="period-control" hidden'
]) {
  assert.ok(plansHtml.includes(needle), `plans.html must include ${needle}`);
}
assert.ok(plansHtml.indexOf("/cloud/js/cloud-quote.js") < plansHtml.indexOf("/suite/js/cloud-plan-compare.js"));
assert.ok(plansHtml.indexOf("/suite/js/cloud-plan-compare.js") < plansHtml.indexOf("/cloud/js/cloud-plans.js"));
assert.ok(!/cloud-period-discount|−20%/.test(plansHtml), "plans must not claim an unpublised annual discount");
assert.match(plansJs, /function openCompare\(/);
assert.match(plansJs, /maybeOpenFromQuery/);
assert.match(plansJs, /data-plan-compare/);
assert.match(plansJs, /data-plan-compare-fragment/);
assert.ok(!/monthlyAmount \* 12 \* 0\.8/.test(plansJs));
assert.ok(!/location\.replace\(['"]\/store/.test(plansJs));
assert.match(quoteJs, /function canonicalPlanId/);
assert.match(quoteJs, /canonicalPlanId\(offer\.sku\)/);

assert.match(compareCss, /\.plan-review-panel/);
assert.match(compareCss, /min-block-size:\s*44px/);
assert.match(compareCss, /:focus-visible/);
assert.match(compareCss, /@media \(max-width: 640px\)/);
assert.match(compareCss, /--id-accent-soft/);
assert.match(compareJs, /role=\\"dialog\\"|role="dialog"/);
assert.match(compareJs, /never starts a trial|never start a trial|never starts/);

assert.match(settingsIndex, /\/suite\/js\/cloud-plan-compare\.js/);
assert.match(settingsIndex, /\/suite\/css\/plan-compare\.css/);
assert.match(workspaceCard, /GBPlanCompare\.openPanel/);
assert.match(workspaceCard, /replace\(\/\\bshared\\b\/gi, "Standard"\)/);
assert.ok(settingsActions.includes("/plans?plan=standard&compare=1"));
assert.ok(!settingsActions.includes("'/cloud/billing'"));

assert.match(cloudUi, /\/cloud\/partials\/plans\/standard\/compare/);
assert.match(cloudUi, /standard_compare_partial/);
assert.match(cloudUi, /data-plan-compare-fragment/);
assert.match(cloudProxy, /rest == "plans\/standard\/compare"/);
assert.match(cloudProxy, /suite\/js\/cloud-plan-compare\.js/);
assert.match(cloudProxy, /suite\/css\/plan-compare\.css/);

assert.match(checkout, /canonical_plan_id\(&plan_id\)/);
assert.match(checkout, /"technical_id": id/);
assert.match(checkout, /"aliases": aliases/);
assert.match(checkout, /"display_name": plan\.name/);
assert.match(checkout, /"api_calls_per_day"/);
assert.match(checkout, /"kb_documents"/);
assert.match(checkout, /"apps"/);
assert.match(catalog, /"plan_id": plan_id/);
assert.match(catalog, /"revision": revision\.to_rfc3339\(\)/);
assert.match(catalog, /"trial_end": trial_end/);
assert.match(catalog, /"previous_trial_end": previous_trial_end/);
assert.match(apiMod, /\/api\/cloud\/subscriptions/);
assert.match(routesPublic, /RoutePermission::new\("\/api\/cloud\/subscriptions", "GET", ""\)/);
assert.match(routesPublic, /RoutePermission::new\("\/api\/cloud\/services\/\*\*", "POST", ""\)/);
assert.match(read("botserver/crates/botcloud/src/api/billing_api.rs"), /UPDATE billing_recurring/);

assert.match(billingUiMod, /pub\(crate\) struct UpgradeRequest/);
assert.match(billingUi, /perform_subscription_upgrade/);
assert.match(billingUi, /"A server-priced quote_id is required"/);
assert.match(billingUi, /EmptyIdempotencyKey/);
assert.match(billingUi, /load_upgrade_receipt/);
assert.match(billingUi, /insert_upgrade_receipt/);
assert.match(billingUi, /load_durable_quote/);
assert.match(billingUi, /load_upgrade_evidence/);
assert.match(billingUi, /verify_quote_against_published_offer/);
assert.match(billingUi, /updated_at\.eq\(expected_revision\)/);
assert.ok(!/OnceLock|HashMap/.test(billingUi), "upgrade receipts must be durable PostgreSQL, not process-local");
assert.match(billingAdmin, /crate::billing_ui::perform_subscription_upgrade/);
assert.match(upgradePolicy, /QuoteMismatch/);
assert.match(upgradePolicy, /TrialVoucherRequired/);
assert.match(upgradePolicy, /SettlementRequired/);
assert.match(upgradePolicy, /PaymentDeclined/);
assert.match(upgradeStore, /persist_quote_snapshot/);
assert.match(upgradeStore, /verify_offer_revision_payload/);
assert.match(upgradeStore, /load_upgrade_evidence/);
assert.match(upgradeStore, /insert_upgrade_receipt/);
assert.match(billingUi, /branch_from_jwt/);
assert.ok(!/get_bot_context/.test(billingUi), "upgrade writes must not fall back to a default branch");
assert.match(upgradeMigration, /billing_subscription_quotes/);
assert.match(upgradeMigration, /billing_subscription_quote_evidence/);
assert.match(upgradeMigration, /PRIMARY KEY \(branch_id, idempotency_key\)/);
assert.match(upgradeMigration, /trial_voucher/);
assert.match(upgradeMigration, /settlement_confirmed/);
assert.match(upgradeMigration, /settlement_declined/);
assert.match(billingSchema, /billing_subscription_quotes/);
assert.match(billingSchema, /billing_subscription_upgrade_receipts/);
assert.match(read("botserver/crates/botbilling/src/plans_tests/standard_upgrade.rs"), /upgrade_requires_a_non_nil_server_quote_id/);

// All ten catalogs carry the new compare/upgrade copy.
const locales = ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"];
const requiredKeys = [
  "cloud-welcome-standard",
  "cloud-compare-standard",
  "cloud-stay-free",
  "cloud-plan-review-current",
  "cloud-plan-review-provider",
  "cloud-plan-review-taxes",
  "cloud-plan-review-payment",
  "cloud-plan-review-trial",
  "cloud-plan-review-trial-end",
  "cloud-plan-review-cancel",
  "cloud-plan-review-upgrade",
  "cloud-plan-review-signin",
  "cloud-plan-review-help",
  "cloud-plan-review-no-subscription",
  "cloud-plan-review-no-annual",
  "cloud-plan-review-unlimited",
  "cloud-plan-review-unknown"
];
for (const locale of locales) {
  const catalogText = read(`botlib/locales/${locale}/cloud.ftl`);
  for (const key of requiredKeys) {
    assert.ok(new RegExp(`^${key} = .+$`, "m").test(catalogText), `${locale} missing ${key}`);
  }
}

asyncResults.then(() => {
  console.log("[PASS] issue #4235 Standard comparison/upgrade offline regression");
  process.exit(0);
}).catch((error) => {
  console.error("[FAIL]", error);
  process.exit(1);
});
