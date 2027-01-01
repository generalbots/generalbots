#!/usr/bin/env node
"use strict";

/* #4223 — app-contract and epic-assurance guards for the Cloud surfaces.
 * Run: node botui/ui/cloud/tests/issue_4223_app_contracts_offline.js */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function section(text, header) {
  const start = text.indexOf(header);
  assert.ok(start >= 0, `missing ${header}`);
  const rest = text.slice(start + header.length);
  const end = rest.search(/\n\[/);
  return end < 0 ? rest : rest.slice(0, end);
}

// #3753 mobile contract: handoff is queue triage, not transfer-analytics reporting.
const smoke = read("issues/app-contracts/app-smoke.toml");
const handoff = section(smoke, "[mobile.handoff]");
assert.match(handoff, /primary = "Take a queued conversation, reply and transfer it"/);
assert.ok(!/reporting range|transfer trends/i.test(handoff), "handoff wording must not describe reporting trends");
assert.ok(/queue/i.test(handoff) && /transfer/i.test(handoff), "handoff primary names queue and transfer");
assert.match(handoff, /desktop_only = \["hover-only", "multi-pane"\]/);
assert.match(handoff, /hover-only=Tap a queue row/);
assert.match(handoff, /multi-pane=Show one conversation/);

// #4223 Cloud seller/storefront/Private Cloud/migration route contracts.
const apps = read("issues/app-contracts/apps.toml");
const expectedRoutes = {
  products: [
    "/api/products/cloud-offers",
    "/api/products/cloud-offers/:offer_id",
    "/api/products/cloud-offers/preview",
    "/api/products/cloud-offers/publish",
    "/api/products/cloud-offers/retire",
    "/api/products/cloud-offers/:offer_id/revisions/:revision",
  ],
  store: [
    "/api/cloud/storefront/providers",
    "/api/cloud/storefront/offers",
    "/api/cloud/storefront/resolve",
    "/api/cloud/storefront/context",
    "/api/cloud/storefront/context/clear",
    "/api/cloud/storefront/handoff",
    "/api/cloud/organizations/:org_id/private-cloud/quote-requests",
    "/api/cloud/organizations/:org_id/private-cloud/quote-requests/:request_id",
    "/api/cloud/organizations/:org_id/private-cloud/quote-requests/:request_id/transition",
    "/api/cloud/organizations/:org_id/private-cloud/deployments",
    "/api/cloud/organizations/:org_id/private-cloud/deployments/:deployment_id",
    "/api/cloud/organizations/:org_id/private-cloud/deployments/:deployment_id/transition",
  ],
  migration: [
    "/api/cloud/organizations/:org_id/workspaces/:ws_id/migrations",
    "/api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id",
    "/api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id/action",
    "/api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id/audit",
  ],
  xrm: [
    "/api/xrm/accounts/:id/saas-activity",
    "/api/xrm/provider-timeline",
    "/api/xrm/provider-timeline/retry",
    "/api/cloud/provider/workspaces",
    "/api/cloud/provider/workspaces/:provider_org_id/overview",
    "/api/cloud/provider/workspaces/:provider_org_id/customers",
    "/api/cloud/provider/workspaces/:provider_org_id/offers",
  ],
};
const allRoutes = [];
for (const [app, routes] of Object.entries(expectedRoutes)) {
  const block = section(apps, `[app.${app}]`);
  for (const route of routes) {
    assert.ok(block.includes(JSON.stringify(route)), `[app.${app}] documents ${route}`);
    allRoutes.push(route);
  }
}
const serverSources = [
  "botserver/crates/botproducts/src/list_price_lists.rs",
  "botserver/crates/botcloud/src/api/mod.rs",
  "botserver/crates/botcloud/src/provider_workspace/routes.rs",
  "botserver/crates/botxrm/src/routes.rs",
].map(read).join("\n");
for (const route of allRoutes) {
  assert.ok(serverSources.includes(JSON.stringify(route)), `route literal is served: ${route}`);
}

// Epic checklist names the current source surfaces and no longer carries stale gaps.
const doc = read("security/assurance/cloud-suite-epic-4223.md");
for (const token of [
  "saas-providers.html",
  "products-cloud.js",
  "cloud_offers_db.rs",
  "private-cloud.html",
  "cloud-migrations.js",
  "cloud-provider-workspace.js",
  "xrm-provider-timeline.js",
  "cloud-ai-usage.js",
  "cloud-shell.js",
]) {
  assert.ok(doc.includes(token), `audit checklist references ${token}`);
}
for (const stale of [
  "No Cloud `SaaS providers` management page",
  "Products Suite has no “Sell in Cloud” editor",
  "Offer store is an in-memory",
  "`private-cloud-delivery.js` and the quote-request/deployment routes are not referenced",
  "No Cloud UI drives plan/review/approve/cutover/rollback",
  "Signup, checkout, quote and webhook paths do not call",
  "`xrm-provider-workspace.js` is not loaded",
  "Hosted inference middleware does not call subscription reserve/settle/release",
  "Active uncommitted work",
]) {
  assert.ok(!doc.includes(stale), `stale audit wording removed: ${stale}`);
}

// The Rust audit keeps pace with the durable store, outbox producers and UI wiring.
const wiring = read("scripts/botcheck/src/bin/security_tools/cloud_epic_audit/wiring_checks.rs");
for (const token of [
  "products_cloud_catalogs",
  "record_verified_signup",
  "record_provisioning_event",
  "cloud-ai-usage.js",
  "xrm-provider-timeline.js",
  "private-cloud.html",
  "cloud-migrations.js",
  "offers.canonical_storefront_source",
  "ui.reconciliation_controls",
]) {
  assert.ok(wiring.includes(token), `cloud_epic_audit wiring check carries ${token}`);
}
const contractChecks = read("scripts/botcheck/src/bin/security_tools/cloud_epic_audit/contract_checks.rs");
assert.ok(contractChecks.includes("contracts.cloud_surface_routes"));
assert.ok(contractChecks.includes("routes.products_cloud_offers"));
const selfTest = read("scripts/botcheck/src/bin/security_tools/cloud_epic_audit/self_test.rs");
assert.ok(selfTest.includes("missing Cloud app-contract route was not rejected"));
assert.ok(selfTest.includes("stale audit checklist token was not rejected"));

console.log("[PASS] issue #4223 app contracts, epic checklist and Cloud audit wiring");
