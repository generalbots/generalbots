#!/usr/bin/env node
"use strict";

/*
 * #4438 — end-to-end Store/POS sale lifecycle and HR hiring authorization trace.
 * Offline fixture + source contract only; no server, database or browser.
 * Run: node botui/ui/suite/tests/store_hr_authorization_trace_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const fixture = JSON.parse(read("botui/ui/suite/tests/support/store_hr_authorization_trace_fixture.json"));

// --- Sale lifecycle trace fixture -----------------------------------------
assert.equal(fixture.epic, 4438);
assert.equal(fixture.branch_id, "70000000-0000-0000-0000-000000000003");
assert.equal(fixture.sale_trace.client_reference, "trace-sale-card-001");
const saleSteps = fixture.sale_trace.steps.map((step) => step.step);
assert.deepEqual(saleSteps, [
    "sale", "customer", "handoff", "settlement", "receipt",
    "invoice", "banking", "fiscal", "returns", "reversals", "shift_close",
]);
const byStep = Object.fromEntries(fixture.sale_trace.steps.map((step) => [step.step, step]));
assert.equal(byStep.settlement.status, "method_recorded");
assert.equal(byStep.settlement.confirmed, false);
assert.equal(byStep.receipt.status, "recorded");
assert.equal(byStep.invoice.amount_paid, "0.00", "UAT amount_paid=0 is represented honestly");
assert.equal(byStep.invoice.amount_due, "89.90");
assert.equal(byStep.banking.status, "not_posted");
assert.equal(byStep.fiscal.status, "not_integrated");
assert.equal(byStep.returns.boundary, "local_only_not_posted_to_billing");
assert.equal(byStep.reversals.boundary, "provider_not_connected_bank_not_posted");
assert.equal(byStep.shift_close.boundary, "summary_only_no_bank_or_fiscal_posting");

// Source contracts: POS trace is branch scoped and never fakes posting.
const posLifecycle = read("botserver/crates/botpos/src/lifecycle.rs");
const posRoutes = read("botserver/crates/botpos/src/routes.rs");
const posBranch = read("botserver/crates/botpos/src/branch_scope.rs");
assert.match(posLifecycle, /load_stored\(&mut conn, branch, order_id, false\)/);
assert.match(posLifecycle, /WHERE branch_id = \$1 AND order_id = \$2/);
assert.match(posLifecycle, /amount_paid/);
assert.match(posLifecycle, /not_integrated_no_fiscal_document/);
assert.match(posBranch, /branch_from_claims/);
assert.ok(!posLifecycle.includes("INSERT INTO banking_transactions"));
assert.ok(!posLifecycle.includes("UPDATE billing_invoices SET amount_paid"));
assert.ok(posRoutes.includes("/api/pos/orders/:id/lifecycle"));
assert.ok(posRoutes.includes("/api/pos/shifts/close"));

// --- Hiring + HR authorization trace fixture ------------------------------
const hiring = fixture.hiring_trace;
assert.equal(hiring.vacancy.position, "Sample Product Analyst");
assert.equal(hiring.vacancy.department, "engineering");
assert.equal(hiring.vacancy.visibility, "internal");
assert.deepEqual(hiring.application.stages, ["screening", "interview", "hired"]);
assert.equal(hiring.onboarding.status_initial, "pending");
assert.equal(hiring.onboarding.status_after, "done");

const decisions = hiring.authorization_decisions;
const decision = (action, principal) => decisions.find((row) =>
    row.action === action && row.principal === principal);
assert.equal(decision("pos.orders.create", "anonymous").decision, "deny");
assert.equal(decision("pos.orders.create", "branch_member").decision, "allow");
assert.equal(decision("pos.lifecycle.trace", "branch_member").decision, "allow");
assert.equal(decision("hr.vacancy.create", "admin").decision, "allow");
assert.equal(decision("hr.vacancy.create", "member").decision, "deny");
assert.equal(decision("hr.public.apply", "anonymous").decision, "allow");
assert.equal(decision("hr.stage.advance", "admin").decision, "allow");
assert.equal(decision("hr.stage.advance", "member").decision, "deny");
assert.equal(decision("hr.onboarding.update", "directory_viewer").decision, "deny");
assert.equal(decision("hr.onboarding.update", "admin").decision, "allow");

// HR source contracts: internal API behind admin middleware, public careers
// outside it, hiring stage progression and onboarding lifecycle wired.
const hrRoutes = read("botserver/crates/bothr/src/routes.rs");
const hrAccess = read("botserver/crates/bothr/src/access.rs");
const hrFixture = read("botserver/crates/bothr/src/fixture.rs");
const hrFixtureRows = read("botserver/crates/bothr/src/fixture_rows.rs");
const stage = read("botserver/crates/bothr/src/recruitment_stage.rs");
assert.ok(hrRoutes.includes(".route_layer(axum::middleware::from_fn(crate::access::require_hr_access))"));
const middlewareAt = hrRoutes.indexOf(".route_layer(axum::middleware::from_fn(crate::access::require_hr_access))");
const careersAt = hrRoutes.indexOf(".route(\"/careers/sitemap.xml\"");
assert.ok(middlewareAt > 0 && careersAt > middlewareAt,
    "public careers routes stay outside the internal HR authorization middleware");
for (const needle of [
    "fn directory_permissions",
    "(Method::GET, \"/api/hr/candidates\")",
    "Err(StatusCode::FORBIDDEN)",
    "directory_permissions",
]) {
    assert.ok(hrAccess.includes(needle), `HR access carries ${needle}`);
}
assert.ok(hrAccess.includes("/api/hr/onboarding"), "HR access tests cover onboarding");
assert.ok(hrAccess.includes("/api/hr/recruitment/00000000-0000-0000-0000-000000000001/applications/00000000-0000-0000-0000-000000000002/stage"),
    "HR access tests cover application stage transitions");
assert.ok(hrFixture.includes("SAMPLE_VACANCY") && hrFixture.includes("SAMPLE_APPLICATIONS"));
assert.ok(hrFixture.includes("ensure_application") && hrFixture.includes("ensure_onboarding"));
assert.ok(hrFixtureRows.includes("Sample Product Analyst") || hrFixture.includes("Sample Product Analyst"));
assert.ok(hrFixtureRows.includes("Complete onboarding checklist"));
assert.ok(hrFixture.includes("Sample hiring goal"));
assert.ok(stage.includes("pub(crate) fn can_move"));
assert.ok(hrRoutes.includes("\"/api/hr/recruitment/:id/applications/:application_id/stage\""));

// BotBook documents the current behavior and honest boundaries.
const retailDoc = read("botbook/src/07-user-interface/apps/retail.md");
const posDoc = read("botbook/src/07-user-interface/apps/pos.md");
const hrDoc = read("botbook/src/07-user-interface/apps/hr.md");
assert.match(retailDoc, /POS|point-of-sale/i);
assert.match(posDoc, /method_recorded|Method recorded/);
assert.match(posDoc, /amount_paid/);
assert.match(posDoc, /Lifecycle trace/);
assert.match(posDoc, /\/api\/pos\/orders\/:id\/lifecycle/);
assert.match(posDoc, /not_posted|not_integrated|not posted|not integrated/i);
assert.match(hrDoc, /require_hr_access|HR administrator/);
assert.match(hrDoc, /internal vacancy/i);
assert.match(hrDoc, /onboarding/i);
assert.match(hrDoc, /careers/i);
const uat = read("UAT.md");
assert.match(uat, /Store \/ HR lifecycle and authorization live UAT/);
assert.match(uat, /\/api\/pos\/orders\/:id\/lifecycle/);
assert.match(uat, /amount_paid/);

// Shared controls meet the 44px touch target floor (GB frame, HR tabs, POS).
const frameCss = read("botui/ui/suite/css/gb-frame.css");
const hrFrameCss = read("botui/ui/suite/hr/hr-frame.css");
const hrCss = read("botui/ui/suite/hr/hr.css");
const posCss = read("botui/ui/suite/pos/pos.css");
assert.match(frameCss, /\.gb-frame-toggle\s*\{[^}]*width:\s*44px;[^}]*height:\s*44px/s);
assert.match(frameCss, /\.gb-frame \.gb-frame-nav-select\s*\{[^}]*min-height:\s*44px/s);
assert.match(frameCss, /\.gb-frame \.gb-frame-nav-item\s*\{[^}]*min-height:\s*44px/s);
assert.match(hrFrameCss, /\.hr-app\.gb-frame \.tab\s*\{[^}]*min-height:\s*44px/s);
assert.match(hrCss, /:where\(\.hr-app\) \.tab\s*\{[^}]*min-height:\s*44px/s);
assert.match(hrCss, /:where\(\.hr-app, \[data-hr-dialog\]\) \.btn-sm\s*\{[^}]*min-height:\s*44px/s);
assert.match(posCss, /\.pos-history-actions \.pos-clear-btn\{[^}]*min-height:44px/);
assert.match(posCss, /\.pos-lifecycle-trace \.pos-clear-btn\{[^}]*min-height:44px/);

console.log("#4438 Store/HR sale-through-hiring authorization trace offline checks passed");
