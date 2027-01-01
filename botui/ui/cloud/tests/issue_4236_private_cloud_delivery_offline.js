"use strict";

/*
 * #4236 — Private Cloud quote requests, provider-managed deployments and
 * customer-managed installations offline regression. Pins:
 *  - buying mode is separate from deployment mode and only enabled modes show;
 *  - quote requests validate contact consent/idempotency and never charge/order;
 *  - configured orders validate SKU, region, options and customer readiness;
 *  - deployment readiness distinguishes infrastructure and workspace readiness;
 *  - signup/plans/Home/API wiring and all ten locale catalogs.
 * Run: node botui/ui/cloud/tests/issue_4236_private_cloud_delivery_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const P = require("../js/private-cloud-delivery.js");

const managed = {
  id: "private-cloud-provider-managed",
  plan: "private-cloud",
  seller: "General Bots",
  provider: "General Bots",
  display_name: "Private Cloud — provider-managed",
  enabled_modes: [{ purchase: "request_quote", deployment: "provider_managed" }],
  allowed_regions: ["us", "eu", "br"],
  supported_skus: ["vps-small", "gpu-basic"],
  supported_options: ["byok"],
  price: { kind: "request_pricing" },
  minimum_configuration: null,
  comparison: { operator_upgrades_backups: "Provider", support: "Provider support" }
};
const customer = {
  id: "private-cloud-customer-managed",
  plan: "private-cloud",
  seller: "General Bots",
  provider: "Customer infrastructure",
  display_name: "Private Cloud — customer-managed",
  enabled_modes: [{ purchase: "request_quote", deployment: "customer_managed" }],
  allowed_regions: ["eu"],
  supported_skus: ["vps-small"],
  supported_options: ["byok"],
  price: { kind: "request_pricing" },
  minimum_configuration: null,
  comparison: { operator_upgrades_backups: "Customer", support: "Support plan" }
};
const offers = [managed, customer];

test_effectivePrice();
function test_effectivePrice() {
  assert.deepEqual(P.effectivePrice(managed), { kind: "request_pricing" });
  const priced = Object.assign({}, managed, {
    price: { kind: "starting_at", amount_cents: 9900, currency: "USD" },
    minimum_configuration: {
      sku: "vps-small", region: "us", purchase_mode: "fixed_order",
      deployment_mode: "provider_managed", monthly_cents: 9900, currency: "USD"
    }
  });
  assert.deepEqual(P.effectivePrice(priced), { kind: "starting_at", amount_cents: 9900, currency: "USD" });
  assert.equal(P.priceText(priced), "From USD 99.00");
  assert.equal(P.priceText(managed), "Request pricing");
  assert.deepEqual(P.effectivePrice(Object.assign({}, priced, {
    minimum_configuration: Object.assign({}, priced.minimum_configuration, { monthly_cents: 100 })
  })), { kind: "request_pricing" });
}

assert.deepEqual(P.offersFromPlans({ private_cloud_offers: offers }).length, 2);
assert.equal(P.offersFromPlans({ plans: {} }).length, 0);
assert.equal(P.findOffer(offers, "PRIVATE-CLOUD-CUSTOMER-MANAGED").id, customer.id);
assert.equal(P.findOffer(offers, "missing"), null);
assert.equal(P.modeEnabled(managed, "request_quote", "provider_managed"), true);
assert.equal(P.modeEnabled(managed, "request_quote", "customer_managed"), false);
assert.equal(P.modeEnabled(managed, "fixed_order", "provider_managed"), false);
assert.equal(P.regionAllowed(customer, "EU"), true);
assert.equal(P.regionAllowed(customer, "us"), false);

// Quote request: minimal requirements, explicit consent and stable idempotency.
const quoteInput = {
  offer_id: managed.id,
  deployment_mode: "provider_managed",
  contact_name: "Alice",
  contact_email: "alice@example.test",
  region: "eu",
  capacity: "4 vCPU",
  contact_consent: true,
  idempotency_key: "key-1"
};
const quote = P.buildQuoteRequest(quoteInput, offers);
assert.equal(quote.ok, true);
assert.equal(quote.payload.contact_consent, true);
assert.equal(quote.payload.offer_id, managed.id);
assert.equal(quote.payload.idempotency_key, "key-1");
const missingConsent = P.buildQuoteRequest(Object.assign({}, quoteInput, { contact_consent: false }), offers);
assert.equal(missingConsent.ok, false);
assert.ok(missingConsent.errors.includes("contact_consent_required"));
const wrongMode = P.buildQuoteRequest(Object.assign({}, quoteInput, { deployment_mode: "customer_managed" }), offers);
assert.ok(wrongMode.errors.includes("mode_not_enabled"));
const wrongRegion = P.buildQuoteRequest(Object.assign({}, quoteInput, { region: "us", deployment_mode: "customer_managed", offer_id: customer.id }), offers);
assert.ok(wrongRegion.errors.includes("region_not_approved"));
const badEmail = P.buildQuoteRequest(Object.assign({}, quoteInput, { contact_email: "not-an-email" }), offers);
assert.ok(badEmail.errors.includes("contact_email_invalid"));

const storeData = {};
const storage = {
  getItem: (key) => Object.prototype.hasOwnProperty.call(storeData, key) ? storeData[key] : null,
  setItem: (key, value) => { storeData[key] = String(value); }
};
const k1 = P.ensureQuoteKey(storage, quoteInput, () => "a");
const k2 = P.ensureQuoteKey(storage, quoteInput, () => "b");
assert.equal(k1, k2);
assert.match(k1, /^gbpc-/);
assert.equal(P.quoteEndpoint("org/1"), "/api/cloud/organizations/org%2F1/private-cloud/quote-requests");
assert.equal(P.deploymentsEndpoint("org/1"), "/api/cloud/organizations/org%2F1/private-cloud/deployments");

// Configured orders: only the enabled target mode; customer-managed needs readiness.
const fixedManaged = Object.assign({}, managed, {
  enabled_modes: [
    { purchase: "request_quote", deployment: "provider_managed" },
    { purchase: "fixed_order", deployment: "provider_managed" }
  ]
});
const fixedCustomer = Object.assign({}, customer, {
  enabled_modes: [{ purchase: "fixed_order", deployment: "customer_managed" }]
});
const fixedOffers = [fixedManaged, fixedCustomer];
const orderInput = {
  offer_id: fixedManaged.id,
  deployment_mode: "provider_managed",
  sku: "vps-small",
  region: "eu",
  operating_party: "General Bots",
  quoted_price_cents: 9900,
  currency: "usd",
  options: ["byok"]
};
const order = P.buildConfiguredOrder(orderInput, fixedOffers);
assert.equal(order.ok, true);
assert.equal(order.payload.purchase_mode, "fixed_order");
assert.equal(order.payload.currency, "USD");
assert.equal("customer_managed_readiness" in order.payload, false);
const noFixed = P.buildConfiguredOrder(Object.assign({}, orderInput, { offer_id: managed.id }), offers);
assert.ok(noFixed.errors.includes("mode_not_enabled"));
const badSku = P.buildConfiguredOrder(Object.assign({}, orderInput, { sku: "vps-enterprise" }), fixedOffers);
assert.ok(badSku.errors.includes("sku_not_supported"));
const badOption = P.buildConfiguredOrder(Object.assign({}, orderInput, { options: ["gpu"] }), fixedOffers);
assert.ok(badOption.errors.includes("option_not_supported"));
const badRegion = P.buildConfiguredOrder(Object.assign({}, orderInput, { region: "asia" }), fixedOffers);
assert.ok(badRegion.errors.includes("region_not_approved"));
const customerOrder = {
  offer_id: fixedCustomer.id,
  deployment_mode: "customer_managed",
  sku: "vps-small",
  region: "eu",
  operating_party: "Alice Corp",
  quoted_price_cents: 0,
  currency: "USD",
  options: [],
  customer_managed_readiness: { region_ok: true, network_ok: true, capacity_ok: true, ownership_ok: true }
};
const managedCustomerOrder = P.buildConfiguredOrder(customerOrder, fixedOffers);
assert.equal(managedCustomerOrder.ok, true);
assert.equal(managedCustomerOrder.payload.customer_managed_readiness.region_ok, true);
const missingReadiness = P.buildConfiguredOrder(Object.assign({}, customerOrder, {
  customer_managed_readiness: { region_ok: true, network_ok: false, capacity_ok: true, ownership_ok: true }
}), fixedOffers);
assert.ok(missingReadiness.errors.includes("customer_readiness_network_ok"));

// Deployment readiness distinguishes infrastructure from workspace readiness.
const attention = P.deploymentReadiness({
  status: "needs_attention",
  infrastructure_ready: true,
  workspace_ready: false,
  config: { missing_prerequisites: ["network ingress"] }
});
assert.equal(attention.needsAttention, true);
assert.equal(attention.infrastructureReady, true);
assert.equal(attention.workspaceReady, false);
assert.equal(attention.ready, false);
assert.deepEqual(attention.missingPrerequisites, ["network ingress"]);
assert.equal(P.deploymentReadiness({ status: "ready", infrastructure_ready: true, workspace_ready: true }).ready, true);
assert.equal(P.deploymentReadiness({ status: "ready", infrastructure_ready: true, workspace_ready: false }).ready, false);

// Static wiring: signup/plans/Home/API/UI and all ten locale catalogs.
const signupHtml = read("botui/ui/login/signup.html");
const loginAuth = read("botui/ui/login/js/cloud-auth.js");
const cloudAuth = read("botui/ui/cloud/js/cloud-auth.js");
const plansHtml = read("botui/ui/cloud/plans.html");
const plansJs = read("botui/ui/cloud/js/cloud-plans.js");
const dashboard = read("botui/ui/cloud/dashboard.html");
const sidebar = read("botui/ui/cloud/partials/sidebar.html");
const page = read("botui/ui/cloud/private-cloud.html");
const controller = read("botui/ui/cloud/js/cloud-private-cloud.js");
const helper = read("botui/ui/cloud/js/private-cloud-delivery.js");
const api = read("botserver/crates/botcloud/src/api/checkout.rs");
const css = read("botui/ui/cloud/css/cloud-private-cloud.css");
const cssChoice = /\.delivery-choice\s*\{[\s\S]*?\}/.exec(css);
assert.ok(cssChoice, "delivery-choice styles exist");
assert.ok(signupHtml.includes("Request pricing"));
assert.ok(signupHtml.includes("Provider-managed or customer-managed"));
assert.ok(signupHtml.includes("private_deployment_mode"));
assert.ok(!/configure and purchase a VPS/i.test(signupHtml));
assert.ok(loginAuth.includes("'/private-cloud'") && loginAuth.includes("private_deployment_mode"));
assert.ok(cloudAuth.includes("'/private-cloud'"));
assert.ok(plansHtml.includes("/cloud/js/private-cloud-delivery.js"));
assert.ok(plansHtml.includes("window.location.replace('/private-cloud')"));
assert.ok(plansJs.includes("private_cloud_offers"));
assert.ok(plansJs.includes("/private-cloud"));
assert.ok(dashboard.includes('href="/private-cloud"'));
assert.ok(sidebar.includes('href="/private-cloud"'));
assert.ok(page.includes("data-private-cloud-page"));
for (const needle of [
  'id="private-cloud-org"',
  'id="private-cloud-offers"',
  'id="private-cloud-modes"',
  'id="private-cloud-compare"',
  'id="private-cloud-quote-form"',
  'id="private-cloud-order-form"',
  'id="private-cloud-requests"',
  'id="private-cloud-deployments"',
  'name="contact_consent"',
  'data-customer-readiness',
  '/cloud/js/private-cloud-delivery.js',
  '/cloud/js/cloud-private-cloud.js',
  '/cloud/css/cloud-private-cloud.css'
]) assert.ok(page.includes(needle), `Private Cloud page must include ${needle}`);
assert.equal(P.offersFromPlans({ private_cloud_offers: offers }).length, 2);
assert.ok(controller.includes("buildQuoteRequest"));
assert.ok(controller.includes("buildConfiguredOrder"));
assert.ok(controller.includes("X-CSRF-Token"));
assert.ok(helper.includes("request_quote") && helper.includes("provider_managed") && helper.includes("customer_managed"));
assert.ok(api.includes('"private_cloud_offers"'));
assert.ok(api.includes("default_private_cloud_catalog"));
assert.ok(css.includes("min-block-size: 44px"));
assert.ok(css.includes(":focus-visible"));
assert.ok(css.includes("--id-surface-solid"));
assert.ok(css.includes("@media (max-width: 40rem)"));
assert.ok(css.includes("prefers-reduced-motion"));

const locales = ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"];
const files = [page, controller, helper, plansJs, signupHtml, dashboard];
const keys = Array.from(new Set(files.join("\n").match(/cloud-(?:private-cloud|migrations)-[a-z0-9-]+/g) || []));
assert.ok(keys.filter((key) => key.startsWith("cloud-private-cloud-")).length >= 50);
for (const locale of locales) {
  const text = read(`botlib/locales/${locale}/cloud.ftl`) + "\n" + read(`botlib/locales/${locale}/login.ftl`);
  for (const key of keys) {
    assert.ok(new RegExp(`^${key} = .+$`, "m").test(text), `${locale} missing ${key}`);
  }
}

console.log("[PASS] issue #4236 Private Cloud delivery offline regression");
