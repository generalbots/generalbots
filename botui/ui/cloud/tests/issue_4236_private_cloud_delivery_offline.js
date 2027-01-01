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
const deploymentUi = read("botui/ui/cloud/js/private-cloud-deployments.js");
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
  '/cloud/js/private-cloud-deployments.js',
  '/cloud/js/cloud-private-cloud.js',
  '/cloud/css/cloud-private-cloud.css',
  'id="private-cloud-deployments-status"'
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
const files = [page, controller, deploymentUi, helper, plansJs, signupHtml, dashboard];
const keys = Array.from(new Set(files.join("\n").match(/cloud-(?:private-cloud|migrations)-[a-z0-9-]+/g) || []));
assert.ok(keys.filter((key) => key.startsWith("cloud-private-cloud-")).length >= 50);
for (const locale of locales) {
  const text = read(`botlib/locales/${locale}/cloud.ftl`) + "\n" + read(`botlib/locales/${locale}/login.ftl`) + "\n" + read(`botlib/locales/${locale}/cloud-migrations.ftl`);
  for (const key of keys) {
    assert.ok(new RegExp(`^${key} = .+$`, "m").test(text), `${locale} missing ${key}`);
  }
}

// Deployment transition UI actions and payload validation.
assert.equal(P.transitionEndpoint("org/1", "dep-2"),
  "/api/cloud/organizations/org%2F1/private-cloud/deployments/dep-2/transition");
assert.deepEqual(P.deploymentActions({ status: "requested", deployment_mode: "provider_managed", ownership: "provider_dedicated" }).map((a) => a.action),
  ["approve", "cleanup"]);
assert.deepEqual(P.deploymentActions({ status: "approved", deployment_mode: "provider_managed", ownership: "provider_dedicated" }).map((a) => a.action),
  ["begin_provisioning", "begin_validation", "needs_attention", "cleanup"]);
assert.deepEqual(P.deploymentActions({ status: "approved", deployment_mode: "customer_managed", ownership: "customer_infrastructure" }).map((a) => a.action),
  ["begin_validation", "needs_attention"]);
assert.deepEqual(P.deploymentActions({ status: "needs_attention", deployment_mode: "provider_managed", ownership: "provider_dedicated" }).map((a) => a.action),
  ["resume_provisioning", "resume_validation", "cleanup"]);
assert.deepEqual(P.deploymentActions({ status: "validating", deployment_mode: "provider_managed", ownership: "provider_dedicated" }).map((a) => a.action),
  ["complete_validation", "needs_attention", "cleanup"]);
assert.equal(P.deploymentActions({ status: "cleaned_up", deployment_mode: "provider_managed", ownership: "provider_dedicated" }).length, 0);

const paymentRequired = P.buildTransitionPayload("begin_provisioning", { note: "paid" });
assert.equal(paymentRequired.ok, false);
assert.ok(paymentRequired.errors.includes("payment_required"));
const provisioning = P.buildTransitionPayload("resume_provisioning", { payment_received: true, note: "retry" });
assert.equal(provisioning.ok, true);
assert.equal(provisioning.payload.action, "resume_provisioning");
assert.equal(provisioning.payload.payment_received, true);
assert.equal(provisioning.payload.note, "retry");
const validationMissing = P.buildTransitionPayload("complete_validation", { health_ok: true, ownership_ok: false, routing_ok: true });
assert.ok(validationMissing.errors.includes("validation_required"));
const validationOk = P.buildTransitionPayload("validate", { health_ok: true, ownership_ok: true, routing_ok: true });
assert.equal(validationOk.ok, true);
assert.equal(validationOk.payload.action, "complete_validation");
assert.deepEqual(validationOk.payload.validation, { health_ok: true, ownership_ok: true, routing_ok: true });
const cleanupMissing = P.buildTransitionPayload("cleanup", { owned_by_seller: true, unused: true, approval_granted: false });
assert.ok(cleanupMissing.errors.includes("cleanup_required"));
const cleanupOk = P.buildTransitionPayload("cleanup", { owned_by_seller: true, unused: true, approval_granted: true });
assert.equal(cleanupOk.ok, true);
assert.equal(cleanupOk.payload.approval_granted, true);
const Ui = require("../js/private-cloud-deployments.js");
const rendered = Ui.renderDeployments([
  { id: "dep-1", offer_id: "private-cloud", provider: "General Bots", status: "needs_attention",
    deployment_mode: "provider_managed", ownership: "provider_dedicated", infrastructure_ready: true, workspace_ready: false,
    config: { missing_prerequisites: ["network ingress"] } }
], (key, fallback) => fallback || key, (v) => String(v == null ? "" : v), P);
assert.ok(rendered.includes('data-deployment-action="resume_provisioning"'), "retry provisioning action rendered");
assert.ok(rendered.includes('data-deployment-action="resume_validation"'), "resume validation action rendered");
assert.ok(rendered.includes('data-deployment-action="cleanup"'), "cleanup action rendered");
assert.ok(rendered.includes('data-deployment-payment') && rendered.includes('data-deployment-cleanup'));
assert.ok(deploymentUi.includes("transitionEndpoint") && deploymentUi.includes("/transition") === false, "transition endpoint built via helper");
assert.ok(controller.includes("bindDeploymentActions") && controller.includes("renderDeployments"));
assert.ok(!/\b(?:alert|confirm|prompt)\s*\(/.test(controller + deploymentUi + helper), "no native browser dialogs in Private Cloud UI");

console.log("[PASS] issue #4236 Private Cloud delivery offline regression");


const test = require("node:test");
const delivery = P;
const ui = require("../js/cloud-private-cloud.js");
const root = ROOT;
const cloudUi = path.join(root, "botui/ui/cloud");
const signup = path.join(root, "botui/ui/login/signup.html");

const catalog = {
  offers: [
    {
      id: "private-cloud-provider-managed",
      seller: "General Bots",
      provider: "General Bots",
      display_name: "Private Cloud — provider-managed",
      enabled_modes: [{ purchase: "request_quote", deployment: "provider_managed" }],
      allowed_regions: ["us", "eu", "br"],
      price: { kind: "request_pricing" },
      minimum_configuration: null,
      comparison: {
        operator_upgrades_backups: "Provider operates upgrades and backups",
        support: "Provider support",
        network_requirements: "Public ingress"
      }
    },
    {
      id: "private-cloud-customer-managed",
      seller: "General Bots",
      provider: "Customer infrastructure",
      display_name: "Private Cloud — customer-managed",
      enabled_modes: [{ purchase: "request_quote", deployment: "customer_managed" }],
      allowed_regions: ["us", "eu"],
      price: { kind: "request_pricing" },
      minimum_configuration: null,
      comparison: {
        operator_upgrades_backups: "Customer operates upgrades",
        support: "Customer support plan",
        network_requirements: "Customer ingress"
      }
    }
  ]
};

test("quote request helper enforces explicit mode, region, consent and idempotency", () => {
  const offer = catalog.offers[0];
  const base = {
    offer_id: offer.id,
    deployment_mode: "provider_managed",
    contact_name: "Ada Lovelace",
    contact_email: "ada@example.test",
    company: "Engine Ltd",
    region: "eu",
    capacity: "8",
    data_residency: "EU",
    network_requirements: "none",
    notes: "SSO",
    contact_consent: true,
    idempotency_key: "key-1"
  };
  const ok = delivery.buildQuoteRequest(base, catalog.offers);
  assert.equal(ok.ok, true);
  assert.equal(ok.payload.deployment_mode, "provider_managed");
  assert.equal(ok.payload.idempotency_key, "key-1");
  assert.equal(ok.payload.contact_consent, true);

  const noConsent = delivery.buildQuoteRequest({ ...base, contact_consent: false }, catalog.offers);
  assert.equal(noConsent.ok, false);
  assert.ok(noConsent.errors.includes("contact_consent_required"));

  const wrongMode = delivery.buildQuoteRequest({ ...base, deployment_mode: "customer_managed" }, catalog.offers);
  assert.equal(wrongMode.ok, false);
  assert.ok(wrongMode.errors.includes("mode_not_enabled"));

  const wrongRegion = delivery.buildQuoteRequest({ ...base, region: "ap" }, catalog.offers);
  assert.equal(wrongRegion.ok, false);
  assert.ok(wrongRegion.errors.includes("region_not_approved"));

  const store = new Map();
  const storage = {
    getItem: key => (store.has(key) ? store.get(key) : null),
    setItem: (key, value) => store.set(key, value)
  };
  const first = delivery.idempotencyKey(storage, () => "fixed");
  const second = delivery.idempotencyKey(storage, () => "other");
  assert.equal(first, second);
  assert.match(first, /^gbu-pcq-/);
});

test("deployment request and state transitions keep modes explicit", () => {
  const ok = delivery.buildDeploymentRequest({
    offer_id: "private-cloud-provider-managed",
    purchase_mode: "fixed_order",
    deployment_mode: "provider_managed",
    sku: "vps-small",
    region: "eu",
    operating_party: "General Bots",
    quoted_price_cents: 9900,
    currency: "usd"
  });
  assert.equal(ok.ok, true);
  assert.equal(ok.payload.purchase_mode, "fixed_order");
  assert.equal(ok.payload.currency, "USD");
  assert.equal(delivery.buildDeploymentRequest({
    offer_id: "x", purchase_mode: "request_quote", deployment_mode: "provider_managed",
    sku: "vps-small", region: "eu", operating_party: "x", quoted_price_cents: 0
  }).ok, false);

  assert.deepEqual(delivery.deploymentActions("requested"), ["approve", "cleanup"]);
  assert.ok(delivery.deploymentActions("validating").includes("complete_validation"));
  assert.ok(delivery.deploymentActions("needs_attention").includes("resume_validation"));
  assert.deepEqual(delivery.deploymentActions("cleaned_up"), []);
  assert.ok(delivery.deploymentStatusKey("needs_attention").startsWith("cloud-pc-deployment-status-"));
  assert.equal(delivery.quoteStatusKey("in_review"), "cloud-pc-status-in-review");
  assert.equal(delivery.findOffer(catalog.offers, "request_quote", "customer_managed").id,
    "private-cloud-customer-managed");
  assert.equal(delivery.findOffer(catalog.offers, "fixed_order", "provider_managed"), null);
});

test("comparison rows expose how to buy and where it runs for both modes", () => {
  const rows = ui.comparisonRows(catalog.offers, (key, fallback) => fallback);
  const keys = rows.map(row => row.key);
  assert.ok(keys.includes("how-to-buy"));
  assert.ok(keys.includes("where-it-runs"));
  assert.ok(keys.includes("operator-upgrades-backups"));
  assert.ok(keys.includes("network-requirements"));
  assert.ok(keys.includes("price"));
  const rowsHtml = ui.renderComparisonTable(catalog.offers, (key, fallback) => fallback);
  assert.match(rowsHtml, /cloud-table-scroll/);
  assert.match(rowsHtml, /data-compare-row="how-to-buy"/);
  assert.match(rowsHtml, /data-compare-row="where-it-runs"/);
});

test("delivery UI is wired into signup, plans, Home and Private Cloud page", () => {
  const plans = fs.readFileSync(path.join(cloudUi, "plans.html"), "utf8");
  const dashboard = fs.readFileSync(path.join(cloudUi, "dashboard.html"), "utf8");
  const page = fs.readFileSync(path.join(cloudUi, "private-cloud.html"), "utf8");
  const signupHtml = fs.readFileSync(signup, "utf8");
  for (const html of [plans, dashboard, page]) {
    assert.match(html, /private-cloud-delivery\.js/);
    assert.match(html, /cloud-private-cloud\.js/);
    assert.match(html, /data-private-cloud-delivery/);
    assert.match(html, /cloud-delivery-migrations\.css/);
  }
  assert.match(page, /data-private-cloud-scope="full"/);
  assert.match(dashboard, /data-private-cloud-scope="home"/);
  assert.match(plans, /data-private-cloud-scope="compare"/);
  assert.match(signupHtml, /cloud\/js\/private-cloud-delivery\.js/);
  assert.match(signupHtml, /name="private_purchase_mode"/);
  assert.match(signupHtml, /name="private_deployment_mode"/);
  assert.match(signupHtml, /value="request_quote"/);
  assert.match(signupHtml, /value="fixed_order"/);
  assert.match(signupHtml, /value="provider_managed"/);
  assert.match(signupHtml, /value="customer_managed"/);
  const auth = fs.readFileSync(path.join(root, "botui/ui/login/js/cloud-auth.js"), "utf8");
  assert.match(auth, /private-cloud' \? '\/private-cloud'/);
});

test("all ten locales define the Private Cloud delivery keys", () => {
  const keys = [
    "cloud-pc-title", "cloud-pc-purchase-mode", "cloud-pc-deployment-mode",
    "cloud-pc-compare-title", "cloud-pc-quote-title", "cloud-pc-consent",
    "cloud-pc-deployments-title", "cloud-pc-action-approve",
    "cloud-pc-error-contact-consent-required", "cloud-pc-deployment-status-needs-attention"
  ];
  for (const locale of ["en", "es", "fr", "de", "it", "pt-BR", "ru", "ja", "ko", "zh-CN"]) {
    const file = path.join(root, "botlib/locales", locale, "cloud-private-cloud.ftl");
    const text = fs.readFileSync(file, "utf8");
    for (const key of keys) {
      assert.ok(text.includes(key + " = "), `${locale} missing ${key}`);
    }
  }
});

test("delivery pages keep accessible live status and responsive scroll regions", () => {
  const css = fs.readFileSync(path.join(cloudUi, "css/cloud-delivery-migrations.css"), "utf8");
  assert.match(css, /min-block-size: 44px/);
  assert.match(css, /max-width: 400px/);
  assert.match(css, /overflow-wrap: anywhere/);
  const source = fs.readFileSync(path.join(cloudUi, "js/cloud-private-cloud.js"), "utf8");
  assert.match(source, /role=\\"status\\" aria-live=\\"polite\\"/);
  assert.match(source, /data-pc-quote-status/);
});
