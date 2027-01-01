"use strict";
const assert = require("node:assert/strict");
const { loadGrowthPlanUi } = require("./growth_plan_ui_test_support");

// Local-only UI fixture. No API, storage, publication or identity overrides.
function syntheticCascade() {
  const names = ["Sample company", "Sales", "Customer Success", "Pricing", "Marketing",
    "Operations", "Finance", "Alpha", "Alpha"];
  const units = names.map((name, i) => ({
    id: "u" + i, name, slug: "unit-" + i, included: true,
    kind: !i ? "company" : i > 6 ? "team" : "department",
    parent_id: !i ? null : i > 6 ? "u" + (i - 6) : "u0",
    lead_user_id: i === 5 ? null : "Lead " + i,
  }));
  const contributions = units.slice(1, 7).map((unit, i) => ({
    item_key: "c:" + unit.id, unit_id: unit.id, unit_name: unit.name,
    amount: ["1800000.00", "900000.00", "300000.00", "500000.00", null, null][i],
    scope: ["New customers", "Expansion", "Retained volume", "Qualified pipeline",
      "Delivery capacity", "Reconciliation"][i],
    attribution_rule: ["First invoices only", "Existing accounts excluding price effect",
      "Baseline volume only"][i] || "No incremental revenue",
    kind: i < 3 ? "incremental_revenue" : ["pipeline", "supporting_indicator", "measurement_owner"][i - 3],
    currency: "BRL", owner_id: unit.lead_user_id, editable: true,
  }));
  const objectives = units.map((unit, i) => ({
    item_key: "obj:" + unit.id, unit_id: unit.id, level: unit.kind,
    parent_key: unit.parent_id && "obj:" + unit.parent_id,
    title: unit.name + " objective", owner_id: unit.lead_user_id, cadence: "monthly",
    reused_objective_id: i === 1 ? "existing-sales" : null,
    key_results: [{ item_key: "kr:" + unit.id, title: unit.name + " result",
      baseline: i ? "0" : "10000000", target: i ? contributions[i - 1]?.amount : "13000000",
      unit: i < 4 ? "BRL" : "indicator", owner_id: unit.lead_user_id, cadence: "monthly" }],
  }));
  return { org_units: units, objectives, contributions, currency: "BRL",
    review: { can_edit: true }, contribution_reconciliation: {
      approved_delta: "3000000.00", allocated_incremental: "3000000.00",
      uncovered: "0.00", over_allocated: "0.00", supporting_total: "500000.00",
    } };
}

const { G, win } = loadGrowthPlanUi();
win.location.hash = "#growth-plan";
assert.equal(G.deepLinkParams().tab, "growth-plan");
const draft = syntheticCascade();
const rows = draft.contributions;
const markup = () => G.cascadeHtml(draft, draft.objectives, rows);
assert.equal(markup().match(/data-contribution-key=/g).length, 6);
assert.equal(markup().match(/data-duplicate-name=/g).length, 2);
assert.match(markup(), /data-manager-missing/);
assert.match(markup(), /data-reused-objective-id="existing-sales"/);
assert.equal(G.splitPreview(draft, rows).allocated, "3000000.00");
rows[0].amount = "1.500.000,00";
assert.equal(G.splitPreview(draft, rows).uncovered, "300000.00");
rows[3].amount = "1000000";
assert.equal(G.splitPreview(draft, rows).allocated, "2700000.00");
rows[0].amount = "1850000.01";
assert.equal(G.splitPreview(draft, rows).over, "50000.01");
rows[0].amount = "-1";
assert.equal(G.splitPreview(draft, rows), null);

// A filtered table displays the second department at position zero.
const visible = {
  getAttribute: name => name === "data-contribution-key" ? rows[1].item_key : "0",
  querySelector: selector => selector.includes("amount") ? { value: "925000" } : null,
};
G.currentDraft = draft;
G.rootBody = () => ({ querySelectorAll: () => [visible] });
const edits = G.collectContributions();
assert.equal(edits[0].amount, "-1");
assert.equal(edits[1].amount, "925000");
assert.equal(rows[1].amount, "900000.00");
Object.assign(draft.contribution_reconciliation, {
  has_gap: true, uncovered: "300000.00",
  gaps: [{ reason: "missing_accountable_owner", question: "Who owns it?" },
    { reason: "uncovered_delta", question: "Close 300000.00 BRL?" }],
});
assert.match(markup(), /data-uncovered-question>Close 300000.00 BRL/);
draft.review.restricted_finance = true;
assert.equal(G.splitPreview(draft, rows), null);
assert.doesNotMatch(markup(), /data-contribution-field=/);
assert.doesNotMatch(G.reviewHtml(draft), /data-review-approve|data-review-publish/);
console.log("PASS #4295 six departments, filtered edits, split preview, gap reason, role controls");

(async function testRefinement() {
  const { G, doc } = loadGrowthPlanUi();
  const draft = syntheticCascade();
  Object.assign(draft, { draft_id: "test", period: "annual-2026", revision: 3,
    revenue: { source_kind: "manual", baseline: { currency: "BRL", amount: "10000000.00" } } });
  G.currentDraft = draft;
  doc._ids["growth-plan-refine-input"] = { value: "Increase revenue by 30%" };
  let payload;
  G.createGrowthPlanDraft = async value => { payload = value; };
  await G.refineDraft();
  assert.equal(payload.expected_revision, 3);
  assert.equal(payload.baseline.amount, "10000000.00");
  draft.revenue.source_kind = "event_ledger";
  await G.refineDraft();
  assert.equal(payload.baseline, undefined);
  draft.revenue.source_kind = "manual";
  draft.review.restricted_finance = true;
  await G.refineDraft();
  assert.equal(payload.baseline, undefined);
  console.log("PASS #4295 manual baseline and connected/restricted source handling");
})().catch(error => { console.error(error); process.exitCode = 1; });
