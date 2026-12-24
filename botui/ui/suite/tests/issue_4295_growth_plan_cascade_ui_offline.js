#!/usr/bin/env node
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { loadGrowthPlanUi, ROOT } = require("./growth_plan_ui_test_support");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/goals/goals.html");
assert.match(html, /20e_growth_plan_cascade\.js/);
assert.match(html, /20f_growth_plan_reconcile\.js/);
assert.match(html, /goals-growth-plan\.css\?v=4/);
assert.match(html, /20c_growth_plan_draft\.js\?v=4/);

const { G } = loadGrowthPlanUi();
const salesId = "11111111-1111-1111-1111-111111111111";
const csId = "22222222-2222-2222-2222-222222222222";
const pricingId = "33333333-3333-3333-3333-333333333333";
const marketingId = "44444444-4444-4444-4444-444444444444";
const teamA = "55555555-5555-5555-5555-555555555555";
const teamB = "66666666-6666-6666-6666-666666666666";
const company = "77777777-7777-7777-7777-777777777777";
const units = [
  { id: company, parent_id: null, kind: "company", name: "Company", slug: "company", lead_user_id: "aaaaaaaa-0000-0000-0000-000000000000", lead_name: "VP", missing_manager: false, included: true, restricted: false },
  { id: salesId, parent_id: company, kind: "department", name: "Sales", slug: "sales", lead_user_id: "aaaaaaaa-1111-0000-0000-000000000000", lead_name: "Sales Lead", missing_manager: false, included: true, restricted: false },
  { id: csId, parent_id: company, kind: "department", name: "Customer Success", slug: "cs", lead_user_id: "aaaaaaaa-2222-0000-0000-000000000000", lead_name: "CS Lead", missing_manager: false, included: true, restricted: false },
  { id: pricingId, parent_id: company, kind: "department", name: "Pricing", slug: "pricing", lead_user_id: null, lead_name: null, missing_manager: true, included: true, restricted: false },
  { id: marketingId, parent_id: company, kind: "department", name: "Marketing", slug: "marketing", lead_user_id: null, lead_name: null, missing_manager: true, included: true, restricted: false },
  { id: teamA, parent_id: salesId, kind: "team", name: "Alpha", slug: "alpha-a", lead_user_id: "aaaaaaaa-3333-0000-0000-000000000000", lead_name: "A Lead", missing_manager: false, included: true, restricted: false },
  { id: teamB, parent_id: csId, kind: "team", name: "Alpha", slug: "alpha-b", lead_user_id: "aaaaaaaa-4444-0000-0000-000000000000", lead_name: "B Lead", missing_manager: false, included: true, restricted: false },
];
const contributions = [
  { item_key: "c:sales", unit_id: salesId, unit_name: "Sales", scope: "new customers", attribution_rule: "first invoice only; exclude expansion", owner_id: "aaaaaaaa-1111-0000-0000-000000000000", owner_missing: false, amount: "1500000.00", currency: "BRL", kind: "incremental_revenue", mutually_exclusive_group: "rev-core", evidence: "ledger:sales-2026", rationale: "Sales club", editable: true },
  { item_key: "c:cs", unit_id: csId, unit_name: "Customer Success", scope: "expansion existing accounts", attribution_rule: "net expansion only", owner_id: "aaaaaaaa-2222-0000-0000-000000000000", owner_missing: false, amount: "900000.00", currency: "BRL", kind: "incremental_revenue", mutually_exclusive_group: "rev-core", evidence: "ledger:cs-2026", rationale: "Expansion", editable: true },
  { item_key: "c:pricing", unit_id: pricingId, unit_name: "Pricing", scope: "price effect retained volume", attribution_rule: "exclude expansion", owner_id: null, owner_missing: true, amount: "300000.00", currency: "BRL", kind: "incremental_revenue", mutually_exclusive_group: "rev-core", evidence: null, rationale: "Price", editable: true },
  { item_key: "c:marketing", unit_id: marketingId, unit_name: "Marketing", scope: "qualified pipeline", attribution_rule: "supporting only", owner_id: null, owner_missing: true, amount: "500000.00", currency: "BRL", kind: "pipeline", mutually_exclusive_group: null, evidence: null, rationale: "Pipeline", editable: true },
];
const objectives = [
  { item_key: "company", id: "99999999-9999-9999-9999-999999999999", level: "company", unit_id: null, parent_key: null, title: "Grow revenue 30%", rationale: "13M target", owner_id: null, owner_missing_reason: "company_lead_missing", period: "annual-2026", cadence: "monthly", dependencies: [], key_results: [{ item_key: "kr-company", title: "Net invoiced revenue", baseline: "10000000", target: "13000000", unit: "BRL", owner_id: null, cadence: "monthly", attribution_rule: "company total", rationale: "30%" }], reused_objective_id: null, state: "new", visibility: "company" },
  { item_key: "dept-sales", id: "99999999-9999-9999-9999-999999999998", level: "department", unit_id: salesId, parent_key: "company", title: "Sales new customers", rationale: "1.8M", owner_id: "aaaaaaaa-1111-0000-0000-000000000000", owner_missing_reason: null, period: "annual-2026", cadence: "monthly", dependencies: [], key_results: [{ item_key: "kr-sales", title: "New customer revenue", baseline: "0", target: "1800000", unit: "BRL", owner_id: "aaaaaaaa-1111-0000-0000-000000000000", cadence: "monthly", attribution_rule: "new customers only", rationale: "new logos" }], reused_objective_id: "88888888-8888-8888-8888-888888888888", state: "reuse", visibility: "department" },
];
const draft = {
  draft_id: "dddddddd-dddd-dddd-dddd-dddddddddddd", revision: 2, status: "draft", period: "annual-2026", currency: "BRL",
  org_units: units, objectives, contributions,
  contribution_reconciliation: {
    target_delta: "3000000.00", approved_delta: "3000000.00", allocated_incremental: "2700000.00",
    uncovered: "300000.00", over_allocated: "0.00", has_duplicate_coverage: false, has_gap: true,
    has_over_allocation: false, duplicate_coverage: [], over_allocations: [],
    gaps: [{ reason: "uncovered_delta", amount: "300000.00", unit_ids: [], item_keys: [], question: "How should the uncovered 300000.00 BRL be closed between departments?" }],
    supporting_total: "500000.00", non_revenue_components: ["pipeline"], supports_not_revenue: true,
  },
  review: { can_edit: true, owners: [] },
  work_items: [], initiatives: [], revenue: { baseline: { amount: "10000000.00", currency: "BRL" }, absolute_target: { amount: "13000000.00", currency: "BRL" } },
  unresolved_inputs: [],
};
const markup = G.cascadeHtml(draft, objectives, contributions);
assert.match(markup, /data-cascade-grid/);
assert.match(markup, /data-department-tree/);
assert.match(markup, /data-contribution-table/);
assert.match(markup, /data-owner-missing="true"/);
assert.match(markup, /data-duplicate-name="true"/);
assert.match(markup, /data-duplicate-badge/);
assert.match(markup, /data-reused-objective-id="88888888-8888-8888-8888-888888888888"/);
assert.match(markup, /data-contribution-key="c:sales"/);
assert.match(markup, /value="1500000\.00"/);
assert.match(markup, /data-contribution-kind="pipeline" data-supports-not-revenue="true"|data-supports-not-revenue="true"[^>]*data-contribution-kind="pipeline"/);
assert.match(markup, /data-uncovered-question>How should the uncovered 300000\.00 BRL be closed between departments\?/);
assert.match(markup, /Pipeline, bookings, avoided losses, completed work and supporting indicators do not count toward actual revenue/);
assert.match(markup, /Missing accountable owner \(company_lead_missing\)/);
assert.match(markup, /Customer Success/);
assert.match(markup, /Pricing/);
assert.match(markup, /Marketing/);

const readonly = Object.assign({}, draft, { review: { can_edit: false, owners: [] } });
const readonlyMarkup = G.cascadeHtml(readonly, objectives, contributions);
assert.ok(!/<input[^>]*data-contribution-field="amount"/.test(readonlyMarkup), "read-only viewer must not get editable amount inputs");

const duplicateRec = Object.assign({}, draft, { contribution_reconciliation: Object.assign({}, draft.contribution_reconciliation, { has_duplicate_coverage: true, duplicate_coverage: [{ reason: "duplicate_revenue_component", amount: "100000.00", unit_ids: [], item_keys: [] }] }) });
assert.match(G.cascadeHtml(duplicateRec, objectives, contributions), /data-duplicate-coverage/);
const overRec = Object.assign({}, draft, { contribution_reconciliation: Object.assign({}, draft.contribution_reconciliation, { has_over_allocation: true, over_allocated: "200000.00" }) });
assert.match(G.cascadeHtml(overRec, objectives, contributions), /data-over-allocation/);

console.log("issue 4295 Goals cascade/contribution UI offline: PASS");
