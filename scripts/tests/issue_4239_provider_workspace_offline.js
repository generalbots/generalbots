#!/usr/bin/env node
"use strict";
/* #4239 — Delegated provider workspace offline regression checks.
 * Run: node scripts/tests/issue_4239_provider_workspace_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const core = require("../../botui/ui/cloud/js/cloud-provider-workspace-core.js");
const render = require("../../botui/ui/cloud/js/cloud-provider-workspace-render.js");
const main = require("../../botui/ui/cloud/js/cloud-provider-workspace.js");

const enCatalog = {};
for (const line of read("botlib/locales/en/cloud-provider-workspace.ftl").split("\n")) {
  const match = line.match(/^([a-z0-9-]+)\s*=\s*(.*)$/);
  if (match) enCatalog[match[1]] = match[2];
}
function t(key, fallback, params) {
  let text = Object.prototype.hasOwnProperty.call(enCatalog, key) ? enCatalog[key] : (fallback == null ? key : fallback);
  if (params) {
    Object.keys(params).forEach((name) => {
      text = String(text).split("{" + name + "}").join(String(params[name]));
    });
  }
  return text;
}
function esc(value) {
  return String(value == null ? "" : value).replace(/[&<>"']/g, (ch) => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"
  })[ch]);
}

assert.strictEqual(typeof main.mount, "function", "controller exports mount");

/* A -> B switch aborts in-flight requests and clears every transient surface. */
const switcher = core.createSwitcher();
const first = switcher.switchTo("provider-a");
assert.strictEqual(switcher.isCurrent(first.token, "provider-a"), true);
switcher.storeFragment("customers", ["stale"], first.token);
switcher.setSelection({ customerId: "old-customer" });
switcher.pushHistory("customers", { q: "old" });
switcher.setBadges({ failed_payments: 3 });
switcher.track("search", Promise.resolve());
assert.strictEqual(switcher.hasCachedFragments(), true);
const second = switcher.switchTo("provider-b");
assert.strictEqual(first.signal.aborted, true, "switch aborts previous provider requests");
assert.strictEqual(switcher.isCurrent(first.token, "provider-a"), false, "old generation rejected");
assert.strictEqual(switcher.isCurrent(second.token, "provider-b"), true);
assert.strictEqual(switcher.hasCachedFragments(), false, "switch clears cached fragments");
assert.strictEqual(switcher.getSelection(), null, "switch clears selection");
assert.strictEqual(switcher.popHistory(), null, "switch clears history state");
assert.strictEqual(switcher.getBadge("failed_payments"), 0, "switch clears badges");
assert.strictEqual(switcher.isPending("search"), false, "switch clears pending requests");
const third = switcher.switchTo("provider-c");
switcher.storeFragment("detail", { id: "x" }, third.token);
switcher.expireAccess();
assert.strictEqual(switcher.current(), null, "expired access clears active provider");
assert.strictEqual(switcher.isCurrent(third.token, "provider-c"), false);
assert.strictEqual(switcher.hasCachedFragments(), false);
assert.strictEqual(third.signal.aborted, true);

/* Overview: zero is not unavailable, and filtered links are preserved. */
const overview = {
  cards: {
    quotes_awaiting_follow_up: { value: 0, unavailable_reason: null, filter_url: "/cloud/provider?provider=p&view=customers&status=quote_follow_up" },
    failed_payments: { value: null, unavailable_reason: "payments_unavailable", filter_url: "/cloud/provider?provider=p&status=failed_payment" }
  }
};
const cards = core.overviewCards(overview, t);
const zero = cards.find((card) => card.key === "quotes_awaiting_follow_up");
const unavailable = cards.find((card) => card.key === "failed_payments");
assert.strictEqual(zero.value, 0, "zero metric keeps numeric zero");
assert.strictEqual(zero.unavailable, false);
assert.strictEqual(zero.filterUrl, overview.cards.quotes_awaiting_follow_up.filter_url);
assert.strictEqual(unavailable.value, null, "unavailable metric is null");
assert.strictEqual(unavailable.unavailable, true);
assert.strictEqual(unavailable.unavailableLabel, "Unavailable");
const overviewHtml = render.renderOverview(overview, t, esc);
assert(overviewHtml.includes('data-metric-state="available"'), "available state rendered");
assert(overviewHtml.includes('data-metric-state="unavailable"'), "unavailable state rendered");
assert(overviewHtml.includes(">0<"), "zero rendered distinctly");
assert(overviewHtml.includes("data-provider-filter-link"), "cards link to filtered list");

/* Query state preserves filters, cursor, timezone, currency and detail on Back. */
const query = "?provider=00000000-0000-0000-0000-000000000010&view=customers&q=acme&status=renewal_due&cursor=c1&period_days=90&timezone=America%2FSao_Paulo&currency=EUR&customer=00000000-0000-0000-0000-000000000020&step=products";
const parsed = core.parseState(query);
assert.strictEqual(parsed.providerId, "00000000-0000-0000-0000-000000000010");
assert.strictEqual(parsed.q, "acme");
assert.strictEqual(parsed.status, "renewal_due");
assert.strictEqual(parsed.cursor, "c1");
assert.strictEqual(parsed.periodDays, 90);
assert.strictEqual(parsed.timezone, "America/Sao_Paulo");
assert.strictEqual(parsed.currency, "EUR");
assert.strictEqual(parsed.customerId, "00000000-0000-0000-0000-000000000020");
assert.strictEqual(parsed.step, "products");
assert.strictEqual(core.stateQuery(parsed), query);

/* Server handoff result: local path only, blocked target keeps message key. */
assert.deepStrictEqual(core.handoffResult({ authorized: true, url: "/suite/billing/billing.html?document=x" }),
  { allowed: true, url: "/suite/billing/billing.html?document=x", messageKey: null });
assert.strictEqual(core.handoffResult({ authorized: true, url: "//evil.example/x" }).allowed, false);
assert.strictEqual(core.handoffResult({ authorized: false, message_key: "provider-handoff-blocked" }).messageKey,
  "provider-handoff-blocked");

/* Grants and role restrictions. */
const limited = core.scopesForGrant({ role: "support", extra_scopes: ["billing_read", "products_write"] });
assert.deepStrictEqual(limited.sort(), ["customers_detail", "customers_search", "support_retry", "sync_retry", "workspace_read"]);
for (const scope of ["billing_read", "billing_write", "products_read", "products_write", "finance_write", "audit_read", "xrm_read"]) {
  assert.equal(core.scopesForGrant({ role: "support", extra_scopes: [scope] }).includes(scope), false);
}
assert.strictEqual(core.safeActionAllowed({ role: "support" }, "price_change"), false);
assert.strictEqual(core.safeActionAllowed({ role: "support" }, "retry_sync"), true);
assert.strictEqual(core.safeActionAllowed({ role: "catalog_editor" }, "publish_offer"), true);
assert.strictEqual(core.safeActionAllowed({ role: "sales" }, "quote_accept"), true);
assert.strictEqual(core.safeActionAllowed({ role: "finance" }, "void_invoice"), true);
assert.strictEqual(core.safeActionAllowed({ role: "finance" }, "quote_create"), true);
assert.strictEqual(core.financialConfirmationValid({ confirmed: true, impact_acknowledged: true, reason: "approved" }), true);
assert.strictEqual(core.financialConfirmationValid({ confirmed: true, impact_acknowledged: false, reason: "approved" }), false);

/* Customer rows expose XRM handoff only when account id + scope exist. */
const customersHtml = render.renderCustomers({
  customers: [{ customer_org_id: "cust-1", xrm_account_id: "acct-1", name: "<Acme>", status: "renewal_due", plan: "pro", purchased_product: "bot", next_renewal: "2027-01-01", owner: "seller@example.com" }]
}, t, esc, true);
assert(customersHtml.includes("&lt;Acme&gt;"), "customer name escaped");
assert(customersHtml.includes('data-handoff="xrm"') && customersHtml.includes('data-object-id="acct-1"'), "XRM handoff wired");
assert(!render.renderCustomers({ customers: [{ customer_org_id: "cust-1", name: "Acme" }] }, t, esc, true).includes('data-handoff="xrm"'),
  "no XRM handoff without account id");

/* Detail: restricted fields never render quotes/invoices/documents for support. */
const detailHtml = render.renderCustomerDetail({
  customer_org_id: "cust-1", xrm_account_id: "acct-1", name: "Acme",
  service_summary: { links: 2 }, commercial_contacts: [],
  quotes: [{ id: "q1", number: "Q-1", status: "draft" }],
  invoices: [], documents_available: false,
  restriction: null,
  restricted_fields: { contacts: true, quotes: true, invoices: true, documents: true },
  usage: { available: false, reason: "forbidden", value: 98765 }
}, { timeline: [], incomplete_sync: true, can_retry: true }, { canXrm: true, canQuotes: false }, t, esc);
assert(detailHtml.includes("Restricted for your role"), "restricted role copy rendered");
assert(!detailHtml.includes("xrm_contact_id"), "restricted support contacts are not exposed");
assert(detailHtml.includes("Unavailable"), "restricted support usage stays unavailable");
assert(!detailHtml.includes("98765"), "restricted support usage values are not exposed");
assert(!detailHtml.includes('data-quote-action="accept"'), "support cannot accept quotes");
assert(detailHtml.includes('data-retry-sync="1"'), "safe retry uses server capability");
assert(!/drive/i.test(detailHtml), "provider detail has no Drive shortcut");

/* Grants matrix and onboarding readiness render actionable data. */
const grantsHtml = render.renderGrants({
  roles: [{ role: "admin", scopes: ["workspace_read", "grants_manage"] }, { role: "support", scopes: ["workspace_read", "support_retry"] }],
  grants: [{ id: "g1", user_email: "staff@example.com", role: "sales", active: true }]
}, true, t, esc);
assert(grantsHtml.includes("Role matrix") && grantsHtml.includes("staff@example.com"), "grants matrix and list rendered");
assert(grantsHtml.includes('data-grant-revoke="g1"'), "grant revocation wired");
assert(render.renderGrants({ roles: [], grants: [] }, false, t, esc).includes("Managing grants requires"), "restricted grants copy");
const onboardingHtml = render.renderOnboarding({
  readiness: {
    ready: false,
    items: [{ key: "settlement", ready: false, link: "/cloud/provider?provider=p&step=settlement" }],
    preview_url: "https://cloud.example/store?provider=p",
    shareable_offer_url: "https://cloud.example/store?provider=p&offer=starter",
    last_successful_sync_at: null
  }
}, t, esc);
assert(onboardingHtml.includes("Settlement setup") && onboardingHtml.includes("Incomplete"), "onboarding items rendered");
assert(!onboardingHtml.includes("shareable") && onboardingHtml.includes("Copy link"), "share action rendered");
assert(onboardingHtml.includes("Never"), "missing sync state shown");
const shellHtml = render.shellHtml();
for (const token of [
  'id="provider-workspace-switcher"', 'id="buyer-search"', 'data-i18n="cloud-find-customer"',
  'id="provider-next-page"', 'id="provider-grants-body"', 'id="provider-onboarding-body"'
]) assert(shellHtml.includes(token), "shell contains " + token);
const productsHtml = render.renderProducts(
  [{ id: "p1", name: "Bot", price: "10", currency: "USD" }],
  [{ id: "o1", name: "Pro", amount: "10", currency: "USD", billing_period: "monthly", revision: 2 }],
  true, t, esc
);
assert(productsHtml.includes('data-handoff="products"') && productsHtml.includes('id="provider-offer-form"'), "offer publish and product handoff wired");
const billingHtml = render.renderBilling(
  [{ id: "i1", number: "INV-1", customer_name: "Acme", status: "open", total: "10", currency: "USD" }],
  [{ id: "q1", number: "Q-1", customer_name: "Acme", status: "sent", total: "5", currency: "USD" }],
  true, t, esc
);
assert(billingHtml.includes('data-handoff="billing"') && billingHtml.includes('data-quote-action="accept"'), "billing handoff and quote actions wired");
const aiProductsHtml = render.renderProducts(
  [{ id: "p1", name: "Bot", price: "10", currency: "USD" }],
  [], true, t, esc,
  { offers: [{ offer_id: "ai1", sku: "AI-100", name: "Starter AI", model_class: "standard", allowance_mode: "limited", included_units: 100, retail_price_micros_per_unit: 5, currency: "USD", reset_period: "monthly", reset_timezone: "UTC", revision: 1 }], packs: [{ id: "k1", sku: "PACK-50", name: "50 pack", units: 50, price_micros: 250, currency: "USD" }] }
);
assert(aiProductsHtml.includes('id="provider-ai-offer-form"') && aiProductsHtml.includes('id="provider-ai-pack-form"'), "AI offer and credit pack publishing wired");
assert(aiProductsHtml.includes("Starter AI") && aiProductsHtml.includes("50 pack"), "AI products rendered");
const aiBillingHtml = render.renderBilling([], [], false, t, esc, { totals_by_currency: [{ currency: "USD", accepted_units: 120, charge_micros: 600, platform_fee_micros: 0 }, { currency: "EUR", accepted_units: 10, charge_micros: 50, platform_fee_micros: 5 }] });
assert(aiBillingHtml.includes('data-provider-ai-usage="1"') && aiBillingHtml.includes("USD") && aiBillingHtml.includes("EUR"), "AI usage reconciles per currency without conversion");

/* Static wiring: RBAC, Cloud UI pages, sidebar, API field, ten catalogs, CSS. */
const rbac = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs");
for (const route of [
  '"/api/cloud/provider/workspaces", "GET"',
  '"/api/cloud/provider/workspaces/**", "GET"',
  '"/api/cloud/provider/workspaces/**", "POST"'
]) assert(rbac.includes(route), "RBAC admits " + route);
const rbacTests = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_billing_tests.rs");
assert(rbacTests.includes("provider_workspace_routes_are_registered_for_authenticated_staff"), "RBAC regression test present");
const customersRs = read("botserver/crates/botcloud/src/provider_workspace/customers.rs");
assert(customersRs.includes('"xrm_account_id"'), "customer payload exposes XRM account id");
const providerRoutes = read("botserver/crates/botcloud/src/provider_workspace/routes.rs");
assert(providerRoutes.includes('/ai/offers') && providerRoutes.includes('/ai/packs') && providerRoutes.includes('/ai/usage'), "provider AI product and usage routes mounted");
const providerSettings = read("botserver/crates/botcloud/src/provider_workspace/settings.rs");
assert(providerSettings.includes('"account_id"') && providerSettings.includes('"deal_id"') && providerSettings.includes("document_kind="), "handoff URLs carry target app deep links");
const providerAuthz = read("botserver/crates/botcloud/src/provider_workspace/authz.rs");
assert(providerAuthz.includes("saas_providers") && providerAuthz.includes("commercial_branch_id"), "workspace list falls back to configured seller operating branch");
const billingShell = read("botui/ui/suite/billing/billing-shell.js");
assert(billingShell.includes("openInvoiceDeepLink") && billingShell.includes("openQuoteDeepLink"), "Billing opens exact invoice or quote handoff");
const productsApp = read("botui/ui/suite/products/products-app.js");
assert(productsApp.includes("openProductsDeepLink") && productsApp.includes("/detail"), "Products opens exact product or price list handoff");
const xrmBoot = read("botui/ui/suite/xrm/xrm.js");
assert(xrmBoot.includes("account_id") && xrmBoot.includes("deal_id") && xrmBoot.includes("record"), "XRM opens canonical record links");
const providerHtml = read("botui/ui/cloud/provider.html");
for (const token of [
  "/cloud/js/cloud-provider-workspace.js", "/cloud/js/cloud-provider-workspace-core.js",
  "/cloud/css/cloud-provider-workspace.css", 'data-provider-workspace', "cloud-shell-context.js",
  "cloud-shell-nav.js"
]) assert(providerHtml.includes(token), "provider page loads " + token);
const orgsHtml = read("botui/ui/cloud/organizations.html");
assert(orgsHtml.includes('data-provider-workspace') && orgsHtml.includes("/cloud/js/cloud-provider-workspace.js"), "organizations page mounts provider console");
const sidebar = read("botui/ui/cloud/partials/sidebar.html");
assert(sidebar.includes('id="nav-provider-workspace"') && sidebar.includes('href="/provider"'), "sidebar provider link present");
const cloudJs = read("botui/ui/cloud/js/cloud.js");
assert(cloudJs.includes("/provider/workspaces") && cloudJs.includes("nav-provider-workspace"), "sidebar link gated by provider membership probe");
const css = read("botui/ui/cloud/css/cloud-provider-workspace.css");
assert(css.includes("min-block-size: 44px") && css.includes("@media (max-width: 40rem)"), "touch target and phone layout rules");
assert(!/#[0-9a-fA-F]{6}/.test(css), "provider CSS uses identity tokens only");

const locales = ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"];
const enFile = read("botlib/locales/en/cloud-provider-workspace.ftl");
const enKeys = enFile.split("\n").map((line) => line.match(/^([a-z0-9-]+)\s*=/)).filter(Boolean).map((m) => m[1]);
assert(enKeys.length >= 120, "English provider catalog populated");
for (const locale of locales) {
  const text = read(`botlib/locales/${locale}/cloud-provider-workspace.ftl`);
  const keys = new Set(text.split("\n").map((line) => line.match(/^([a-z0-9-]+)\s*=/)).filter(Boolean).map((m) => m[1]));
  for (const key of enKeys) assert(keys.has(key), `${locale} missing ${key}`);
}
const allUi = [
  providerHtml, orgsHtml, sidebar, cloudJs, read("botui/ui/cloud/js/cloud-provider-workspace.js"),
  read("botui/ui/cloud/js/cloud-provider-workspace-render.js"),
  read("botui/ui/cloud/js/cloud-provider-workspace-actions.js"),
  read("botui/ui/cloud/js/cloud-provider-workspace-data.js"),
  read("botui/ui/cloud/js/cloud-provider-workspace-core.js")
].join("\n");
assert(!/\b(?:alert|confirm|prompt)\s*\(/.test(allUi), "no native browser dialogs in provider UI");

/* Workspace payload normalization handles null branch/currency/timezone and null scopes. */
const normalized = core.normalizeWorkspace({
  provider_org_id: "p-1", provider_name: null, role: "sales", scopes: null,
  operating_branch_id: null, default_currency: null, timezone: "  "
});
assert.strictEqual(normalized.provider_name, "p-1");
assert.deepStrictEqual(normalized.scopes, []);
assert.strictEqual(normalized.operating_branch_id, null, "null branch stays unset");
assert.strictEqual(normalized.default_currency, "USD", "null currency falls back");
assert.strictEqual(normalized.timezone, "UTC", "null timezone falls back");
const normalizedFields = core.normalizeWorkspace({
  provider_org_id: "p-2", role: "admin", scopes: ["workspace_read"],
  operating_branch_id: "branch-2", default_currency: "eur", timezone: "Europe/Berlin"
});
assert.strictEqual(normalizedFields.default_currency, "EUR");
assert.strictEqual(normalizedFields.timezone, "Europe/Berlin");
const nullFieldsHtml = render.renderWorkspaceFields(normalized, t, esc);
assert(nullFieldsHtml.includes('data-workspace-field="operating_branch_id"'));
assert(nullFieldsHtml.includes("Not configured"), "unset operating branch is explicit");
assert(nullFieldsHtml.includes(">USD<") && nullFieldsHtml.includes(">UTC<"), "currency/timezone defaults rendered");
assert(render.renderWorkspaceFields(normalizedFields, t, esc).includes("branch-2"));

/* Single/multi-workspace selection, stale stored provider and revocation expiry. */
const wsA = { provider_org_id: "provider-a", provider_name: "Alpha", role: "sales", scopes: ["workspace_read"] };
const wsB = { provider_org_id: "provider-b", provider_name: "Beta", role: "support", scopes: ["workspace_read"], operating_branch_id: null };
assert.strictEqual(core.chooseWorkspace([wsA], { stored: "", expired: false }).workspace.provider_org_id, "provider-a", "single workspace auto-selected");
assert.strictEqual(core.chooseWorkspace([wsA], { stored: "provider-old", expired: false }).workspace.provider_org_id, "provider-a", "stale stored id falls back to single workspace");
assert.strictEqual(core.chooseWorkspace([wsA], { stored: "provider-old", expired: false }).clearStored, true, "stale stored id cleared");
assert.strictEqual(core.chooseWorkspace([wsA, wsB], { stored: "", expired: false }).workspace, null, "multi-workspace waits for explicit selection");
assert.strictEqual(core.chooseWorkspace([wsA, wsB], { stored: "provider-b", expired: false }).workspace.provider_org_id, "provider-b");
assert.strictEqual(core.chooseWorkspace([wsA, wsB], { requested: "provider-b", stored: "provider-a", expired: true }).workspace.provider_org_id, "provider-b", "A to B switch selects B");
const revoked = core.chooseWorkspace([wsA], { stored: "provider-b", expired: true });
assert.strictEqual(revoked.workspace, null, "expired access does not fall back to another seller");
assert.strictEqual(revoked.expired, true);
assert.strictEqual(revoked.clearStored, true);
const requestedMissing = core.chooseWorkspace([wsA, wsB], { requested: "provider-c", expired: false });
assert.strictEqual(requestedMissing.workspace, null);
assert.strictEqual(requestedMissing.expired, true);

/* Onboarding completion UX: actionable items, settlement/test checkout panels and share fallback. */
const incompleteOnboarding = render.renderOnboarding({
  readiness: {
    ready: false,
    items: [
      { key: "settlement", ready: false, link: "/cloud/provider?provider=p&step=settlement" },
      { key: "test_checkout", ready: false, link: "/cloud/provider?provider=p&step=test-checkout" }
    ],
    preview_url: "https://cloud.example/signup?provider=p",
    shareable_offer_url: null,
    last_successful_sync_at: null
  }
}, t, esc);
assert(incompleteOnboarding.includes('data-onboarding-step-link="settlement"'));
assert(incompleteOnboarding.includes('id="provider-settlement"'));
assert(incompleteOnboarding.includes('href="/saas-providers"'), "settlement action links to settings");
assert(incompleteOnboarding.includes('id="provider-test-checkout"'));
assert(incompleteOnboarding.includes('data-test-checkout="1"'), "test checkout action rendered");
assert(incompleteOnboarding.includes('data-onboarding-share-missing="1"'), "missing share link explains how to complete");
assert(incompleteOnboarding.includes('data-onboarding-refresh="1"'));
const completeOnboarding = render.renderOnboarding({
  readiness: {
    ready: true,
    items: [{ key: "settlement", ready: true, link: "/cloud/provider?provider=p&step=settlement" }],
    shareable_offer_url: "https://cloud.example/signup?provider=p&offer=starter"
  }
}, t, esc);
assert(completeOnboarding.includes('data-copy-link="https://cloud.example/signup?provider=p&amp;offer=starter"'));
assert(completeOnboarding.includes("Review"));
assert.strictEqual(render.renderOnboarding({ readiness: { ready: false, items: [] } }, t, esc).includes("Shareable"), false, "support/restricted readiness hides share link");

/* Split console modules are loaded in both entry pages. */
const providerCss = read("botui/ui/cloud/css/cloud-provider-workspace-onboarding.css");
assert(providerCss.includes(".provider-workspace-fields") && providerCss.includes(".provider-onboarding-step"));
for (const token of ["/cloud/css/cloud-provider-workspace.css", "/cloud/css/cloud-provider-workspace-onboarding.css"]) {
  assert(providerHtml.includes(token), "provider page loads " + token);
  assert(orgsHtml.includes(token), "organizations page loads " + token);
}
const actionsSource = read("botui/ui/cloud/js/cloud-provider-workspace-actions.js");
assert(actionsSource.includes("data-test-checkout") && actionsSource.includes("data-copy-link") && actionsSource.includes("data-onboarding-refresh"));
const renderSource = read("botui/ui/cloud/js/cloud-provider-workspace-render.js");
assert(renderSource.includes("data-onboarding-step-link") && renderSource.includes("data-workspace-field=\"operating_branch_id\""));
const controllerSource = read("botui/ui/cloud/js/cloud-provider-workspace.js");
assert(controllerSource.includes("core.chooseWorkspace") && controllerSource.includes("core.normalizeWorkspaces"));
assert(controllerSource.includes("state.searchSeq += 1"), "switch invalidates stale search sequence");

console.log("issue_4239_provider_workspace_offline: all checks passed");
