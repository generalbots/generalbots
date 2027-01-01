#!/usr/bin/env node
"use strict";
/* #4224 — SaaS provider admin readiness projection, picker and locale wiring.
 * Run: node botui/ui/cloud/tests/issue_4224_saas_providers_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const Render = require("../js/cloud-saas-providers-render.js");

function helpers(locale) {
  const translations = {};
  const lines = read(`botlib/locales/${locale}/cloud-saas-providers.ftl`).split(/\r?\n/);
  lines.forEach((line) => {
    const match = line.match(/^([a-z0-9-]+)\s*=\s*(.*)$/);
    if (match) translations[match[1]] = match[2];
  });
  return {
    translations,
    t(key, fallback) { return translations[key] || fallback || key; },
    esc(value) {
      return String(value == null ? "" : value).replace(/[&<>"']/g, (ch) => (
        { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch]
      ));
    }
  };
}

const provider = {
  id: "p1",
  display_name: "Alpha <script>",
  slug: "alpha",
  operating_org_name: "Org & Co",
  operating_org_slug: "org",
  commercial_branch_name: "Main",
  status: "active",
  settlement_status: "unconfigured",
  revision: 4,
  is_default: true,
  verified_domains: ["shop.example.com"],
  domains: [
    { host: "shop.example.com", verified: true, revoked: false },
    { host: "pending.example.com", verified: false, revoked: false }
  ],
  offers: [
    {
      id: "o1",
      display_name: "Paid plan",
      status: "published",
      price_cents: 1500,
      currency: "USD",
      delivery_host: "shop.example.com",
      sale_ready: false,
      missing: ["settlement_unconfigured"]
    }
  ],
  offer_ready: false,
  readiness: { ready: false, missing: ["settlement_unconfigured"], published_offer_count: 1, ready_offer_count: 0 },
  preview_url: "/cloud/store?seller=alpha"
};

const h = helpers("en");
const rendered = Render.renderProviders([provider], h);

assert(rendered.includes("Alpha &lt;script&gt;"), "provider display name is escaped");
assert(rendered.includes("Org &amp; Co"), "organization name is escaped");
assert(rendered.includes("shop.example.com"), "verified domain is shown");
assert(rendered.includes("Pending verification"), "pending domain status is shown");
assert(rendered.includes("Paid plan"), "offer row is shown");
assert(rendered.includes("1500 USD"), "offer price and currency are shown");
assert(rendered.includes("Missing requirements"), "readiness gaps are exposed");
assert(rendered.includes("Valid settlement configuration"), "settlement gap is localized");
assert(rendered.includes("data-domain-host=\"shop.example.com\""), "domain button can fill the host input");
assert(rendered.includes("data-provider-action=\"manage\""), "provider actions remain available");

const ready = Object.assign({}, provider, {
  settlement_status: "configured",
  offer_ready: true,
  readiness: { ready: true, missing: [], published_offer_count: 1, ready_offer_count: 1 },
  offers: [Object.assign({}, provider.offers[0], { sale_ready: true, missing: [] })]
});
const readyHtml = Render.renderProviders([ready], h);
assert(readyHtml.includes("Offer ready"), "ready provider shows ready badge");
assert(!readyHtml.includes("Missing requirements"), "ready provider hides gap list");

const draftOnly = Object.assign({}, provider, {
  offers: [],
  offer_ready: false,
  readiness: { ready: false, missing: ["offer_not_published"], published_offer_count: 0, ready_offer_count: 0 }
});
const draftHtml = Render.renderProviders([draftOnly], h);
assert(draftHtml.includes("No offers yet."), "empty offer state is shown");
assert(draftHtml.includes("Published offer"), "missing offer requirement is labeled");

const orgs = [
  {
    id: "org-1",
    name: "Acme",
    slug: "acme",
    branches: [
      { id: "branch-1", name: "Retail", slug: "retail" },
      { id: "branch-2", name: "Wholesale", slug: "wholesale" }
    ]
  }
];
const eligible = Render.renderEligible(orgs, { orgId: "org-1", branchId: "branch-2" }, h);
assert(eligible.includes("Acme (acme)"), "organization legend disambiguates branch owner");
assert(eligible.includes("Retail (retail)") && eligible.includes("Wholesale (wholesale)"), "branches are listed");
assert(eligible.includes('data-branch-id="branch-2"') && eligible.includes('aria-pressed="true"'), "selected branch is marked");

const transfer = Render.renderEligible(orgs, { orgId: null, branchId: null }, h, "transfer");
assert(transfer.includes("transfer-branch-option"), "transfer picker uses its own branch class");
assert(transfer.includes('aria-pressed="false"'), "unselected transfer branch is not pressed");

const html = read("botui/ui/cloud/saas-providers.html");
const js = read("botui/ui/cloud/js/cloud-saas-providers.js");
assert(html.includes("cloud-saas-providers-render.js"), "page loads the render module");
assert(html.includes('id="transfer-org-find"') && html.includes('id="transfer-orgs"'), "transfer organization picker exists");
assert(html.includes('id="transfer-org-id"') && html.includes('id="transfer-branch-id"'), "transfer keeps stable hidden ids");
assert(!/for="transfer-org-id"/.test(html), "raw organization UUID input was removed");
assert(js.includes("X-CSRF-Token") && js.includes("credentials: 'include'"), "writes keep CSRF and cookie auth");
assert(js.includes("syncSelectedProvider"), "reload keeps the selected provider revision current");
assert(js.includes("transfer-branch-option"), "transfer picker selection is wired");

const enKeys = Object.keys(helpers("en").translations).sort();
for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const keys = Object.keys(helpers(locale).translations).sort();
  assert.deepStrictEqual(keys, enKeys, `${locale} catalog must match the English key set`);
  const t = helpers(locale).translations;
  for (const key of [
    "cloud-saas-domain-list", "cloud-saas-offers-title", "cloud-saas-readiness-missing",
    "cloud-saas-transfer-find", "cloud-saas-transfer-eligible", "cloud-saas-transfer-selected"
  ]) {
    assert(t[key] && t[key].length > 0, `${locale} has ${key}`);
  }
  if (locale !== "en") {
    assert.notEqual(t["cloud-saas-providers-title"], helpers("en").translations["cloud-saas-providers-title"],
      `${locale} translates the page title`);
  }
}

const localizedProvider = Render.renderProviders([provider], helpers("en"));
assert(localizedProvider.includes("Status: Active"), "provider status uses its localized label");
assert(localizedProvider.includes("Settlement: Unconfigured"), "settlement status uses its localized label");
assert.equal(Render.statusLabel("active", helpers("pt-BR")), "Ativo", "status label follows the active locale");
assert.equal(Render.settlementLabel("unconfigured", helpers("pt-BR")), "Não configurado",
  "settlement label follows the active locale");
assert.equal(Render.statusLabel("unknown", h), "unknown", "unknown status values stay readable");
assert.equal(Render.settlementLabel("configured", h), "Configured", "configured settlement is labeled");

const page = read("botui/ui/cloud/saas-providers.html");
assert(/\.seller-admin a\s*\{[^}]*min-block-size:\s*44px/.test(page), "provider links keep a 44px touch target");
assert(/\.seller-admin :is\(input, select, button, textarea\)\s*\{[^}]*min-block-size:\s*44px/.test(page),
  "provider form controls keep a 44px touch target");

console.log("issue_4224_saas_providers_offline: all checks passed");
