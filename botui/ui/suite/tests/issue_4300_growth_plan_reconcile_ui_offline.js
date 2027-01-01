#!/usr/bin/env node
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { loadGrowthPlanUi, ROOT } = require("./growth_plan_ui_test_support");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
assert.match(read("botui/ui/suite/goals/goals.html"), /20f_growth_plan_reconcile\.js/);
assert.match(read("botui/ui/suite/goals/goals.html"), /20g_growth_plan_reconcile_actions\.js/);

const { G, doc, win } = loadGrowthPlanUi();
const report = {
  draft_id: "dddddddd-dddd-dddd-dddd-dddddddddddd", period: "annual-2026", currency: "BRL",
  actual_revenue: "11400000.00", comparable_prior_period: "10000000.00", growth_rate_percent: "14",
  annual_target: "13000000.00", incremental_ambition: "3000000.00", incremental_reached: "1400000.00",
  incremental_reached_percent: "46.67", remaining_gap: "1600000.00",
  progress_vs_phased_plan: "ahead_of_plan", phase_expected: "11000000.00",
  source_fresh: false, stale_warning: "source_stale:last_verified_at=2026-12-01T00:00:00+00:00",
  last_verified_at: "2026-12-01T00:00:00+00:00", forecast: "12100000.00",
  forecast_assumptions: ["annualized from partial period", "forecast is a projection, not received revenue"],
  partial_period: true, elapsed_window_comparison: true,
  component_reconciliation: {
    components: [{ component_key: "c:sales", unit_name: "Sales", amount: "11400000.00", kind: "incremental_revenue", evidence_ids: ["cn-1", "ledger-1"], mutually_exclusive: true }],
    component_total: "11400000.00", finance_total: "11400000.00", unattributed_difference: "0.00",
    unattributed_explanation: "all attributed", refunds: "100000.00", reversals: "0.00",
    duplicate_events_ignored: ["cn-1"], duplicate_events_count: 1,
    event_explanations: ["Ignored duplicate credit note cn-1", "Applied credit note cn-1"],
    supporting_indicators: [{ key: "pipeline", label: "Qualified pipeline", value: "5000000.00", counts_toward_revenue: false }],
    mutually_exclusive: true,
  },
  blockers: [{ id: "blocker:1", label: "hypothesis", unit_name: "Sales", description: "Pipeline coverage may slip", evidence: ["tasks:task:1"], is_hypothesis: true, key_result_key: "kr-sales", project_id: null, task_id: "33333333-3333-3333-3333-333333333333", owner_id: null }],
  corrective_proposals: [{ id: "proposal:1", title: "Reprioritize Campaign", action: "Start earlier with existing capacity", start_date: "2026-12-23", deadline: "2026-12-30", projected_benefit: "hypothesis: protects gap", cost: "internal reallocation", deadline_risk: "medium", new_workload_hours: 24, assumptions: ["existing owner"], requires_approval: true, reuses_existing_action_key: "init:1", automatically_sends_reminders: false, automatically_rewrites_targets: false, status: "proposed" }],
  accepted_changes: [], scenario_comparison: null,
  actuals_distinct_from_forecast: true, tasks_completed_do_not_credit_revenue: true,
  restricted_finance_hidden: false,
  drill_downs: [{ app: "tasks", item_key: "task:1", action: "inspect", title: "Launch campaign", detail: "task task:1 owner unassigned", linked_id: "33333333-3333-3333-3333-333333333333", drill_down: "tasks:task:1", included: true }],
  generated_at: "2026-12-23T10:00:00Z",
};
const draft = {
  draft_id: "dddddddd-dddd-dddd-dddd-dddddddddddd", revision: 2, currency: "BRL", period: "annual-2026",
  revenue: { currency: "BRL", baseline: { amount: "10000000.00", currency: "BRL" }, absolute_target: { amount: "13000000.00", currency: "BRL" } },
  work_items: [{ item_key: "task:1", stable_task_id: "33333333-3333-3333-3333-333333333333", linked_task_id: null, title: "Launch campaign" }],
  initiatives: [{ item_key: "init:1", title: "Campaign", project_deep_link: "app://project?project_id=22222222-2222-2222-2222-222222222222" }],
  contributions: [], org_units: [], objectives: [],
  review: { can_edit: true }, reconcile: report,
};
const markup = G.reconcileHtml(draft);
assert.match(markup, /data-reconcile-panel/);
assert.match(markup, /id="reconcile-actual"/);
assert.match(markup, /id="reconcile-prior"/);
assert.match(markup, /id="reconcile-source-as-of"/);
assert.match(markup, /id="reconcile-stale-hours"/);
assert.match(markup, /value="without_new_hires"/);
assert.match(markup, /Refaça o plano sem novas contratações/);
assert.match(markup, /data-reconcile-add-event/);
assert.match(markup, /data-reconcile-scenario-no-hires/);
assert.match(markup, /data-reconcile-report/);
assert.match(markup, /Actual revenue<\/dt><dd>11400000\.00 BRL/);
assert.match(markup, /Comparable prior period<\/dt><dd>10000000\.00 BRL/);
assert.match(markup, /Growth rate<\/dt><dd>14%/);
assert.match(markup, /Annual target<\/dt><dd>13000000\.00 BRL/);
assert.match(markup, /Remaining gap<\/dt><dd>1600000\.00 BRL/);
assert.match(markup, /Progress vs phased plan<\/dt><dd>ahead_of_plan/);
assert.match(markup, /Stale source warning/);
assert.match(markup, /data-stale-warning>source_stale:last_verified_at/);
assert.match(markup, /Forecast<\/dt><dd>12100000\.00/);
assert.match(markup, /annualized from partial period/);
assert.match(markup, /Partial-period comparison<\/dt><dd>Same elapsed window/);
assert.match(markup, /data-component-reconciliation/);
assert.match(markup, /Sales/);
assert.match(markup, /data-supporting-table/);
assert.match(markup, /Qualified pipeline/);
assert.match(markup, /Duplicate events ignored<\/dt><dd>1 \(cn-1\)/);
assert.match(markup, /Ignored duplicate credit note cn-1/);
assert.match(markup, /data-blockers/);
assert.match(markup, /hypothesis/);
assert.match(markup, /data-corrective-proposals/);
assert.match(markup, /Reprioritize Campaign/);
assert.match(markup, /Projected benefit/);
assert.match(markup, /Deadline risk/);
assert.match(markup, /data-reconcile-accept-proposal="proposal:1"/);
assert.match(markup, /data-reconcile-reject-proposal="proposal:1"/);
assert.match(markup, /data-accepted-changes|data-no-accepted-changes/);
assert.match(markup, /data-reconcile-drilldowns/);
assert.match(markup, /data-reconcile-drill="tasks:task:1"/);
assert.match(markup, /app:\/\/tasks\?task_id=33333333-3333-3333-3333-333333333333/);
assert.match(markup, /tasks completed do not credit revenue|Tasks completed do not credit revenue/i);

const acceptedReport = Object.assign({}, report, {
  accepted_changes: [Object.assign({}, report.corrective_proposals[0], { status: "accepted" })],
  scenario_comparison: {
    scenario: "without_new_hires", published_target: "13000000.00", revised_target: "12500000.00",
    published_delta: "3000000.00", revised_delta: "2500000.00", gap: "500000.00",
    preserved_commitment_ids: ["77777777-7777-7777-7777-777777777777"], preserved_actuals: "11400000.00",
    preserved_ongoing_work_keys: ["task:1"], infeasible: true,
    unresolved_gaps: [{ reason: "scenario_preserves_approved_commitments", amount: "500000.00", question: "Unresolved gap 500000.00" }],
    linked_review_key: "review:2026-w52",
  },
});
const scenarioMarkup = G.reconcileHtml(Object.assign({}, draft, { reconcile: acceptedReport }));
assert.match(scenarioMarkup, /data-scenario-comparison/);
assert.match(scenarioMarkup, /Refaça o plano sem novas contratações|without_new_hires/);
assert.match(scenarioMarkup, /12500000\.00/);
assert.match(scenarioMarkup, /Preserved commitments/);
assert.match(scenarioMarkup, /preserved_actuals|11400000\.00/);
assert.match(scenarioMarkup, /Infeasible<\/dt><dd>Yes/);
assert.match(scenarioMarkup, /review:2026-w52/);
assert.match(scenarioMarkup, /Unresolved gap 500000\.00/);
assert.match(scenarioMarkup, /data-accepted-changes/);
assert.match(scenarioMarkup, /Accepted changes/);

const restrictedMarkup = G.reconcileHtml({ ...draft, reconcile: { ...report, restricted_finance_hidden: true } });
assert.doesNotMatch(restrictedMarkup, /data-reconcile-run|data-reconcile-accept-proposal/);
const blockedTask = { ...report.drill_downs[0], drill_down: "tasks:44444444-4444-4444-4444-444444444444",
  linked_id: "44444444-4444-4444-4444-444444444444" };
assert.match(G.reconcileHtml({ ...draft, reconcile: { ...report, drill_downs: [blockedTask] } }),
  /app:\/\/tasks\?task_id=44444444-4444-4444-4444-444444444444/);

const readonlyMarkup = G.reconcileHtml(Object.assign({}, draft, { review: { can_edit: false } }));
assert.ok(!/data-reconcile-run/.test(readonlyMarkup));
assert.ok(!/data-reconcile-accept-proposal/.test(readonlyMarkup));
assert.match(readonlyMarkup, /Read-only role/);

const noReport = G.reconcileHtml(Object.assign({}, draft, { reconcile: null }));
assert.match(noReport, /data-no-reconcile-report/);
assert.match(noReport, /data-reconcile-run/);

(async () => {
  doc._ids["growth-plan-status"] = { textContent: "" };
  doc._ids["growth-plan-reconcile-status"] = { textContent: "" };
  const fields = {
    "reconcile-actual": "11500000.00", "reconcile-prior": "10000000.00", "reconcile-target": "13000000.00",
    "reconcile-baseline": "10000000.00", "reconcile-source-as-of": "2026-12-20T00:00:00Z",
    "reconcile-stale-hours": "24", "reconcile-elapsed": "0.5", "reconcile-scenario": "without_new_hires",
    "reconcile-published-target": "13000000.00", "reconcile-revised-target": "12500000.00",
    "reconcile-phase-label": "H1", "reconcile-phase-target": "11000000.00", "reconcile-phase-fraction": "0.5",
  };
  Object.keys(fields).forEach(id => { doc._ids[id] = { value: fields[id] }; });
  doc._ids["reconcile-partial"] = { checked: true };
  doc.querySelectorAll = function () { return []; };
  G.currentDraft = Object.assign({}, draft);
  G.reconcileEvents = [
    { id: "cn-1", kind: "credit_note", amount: "100000.00" },
    { id: "cn-1", kind: "credit_note", amount: "100000.00" },
  ];
  G.reconcileRequest = null;
  const calls = [];
  win.fetch = async function (url, init) {
    const body = init && init.body ? JSON.parse(init.body) : null;
    calls.push({ url, method: (init && init.method) || "GET", body });
    const decision = body && body.proposal_decision;
    const proposals = report.corrective_proposals.map(p => decision && decision.id === p.id
      ? { ...p, status: decision.status } : p);
    const next = { ...report, corrective_proposals: proposals,
      accepted_changes: proposals.filter(p => p.status === "accepted") };
    return { ok: true, status: 200, json: async () => next };
  };
  G.renderDraft = function () {};
  G.status = function () {};
  await G.runReconcile();
  let call = calls.find(c => c.url.endsWith("/reconcile"));
  assert.ok(call);
  assert.strictEqual(call.method, "POST");
  assert.strictEqual(call.body.actual, "11500000.00");
  assert.strictEqual(call.body.previous_actual, "10000000.00");
  assert.strictEqual(call.body.target, "13000000.00");
  assert.strictEqual(call.body.baseline, "10000000.00");
  assert.strictEqual(call.body.source_as_of, "2026-12-20T00:00:00Z");
  assert.strictEqual(call.body.stale_after_hours, 24);
  assert.strictEqual(call.body.partial_period, true);
  assert.strictEqual(call.body.elapsed_fraction, "0.5");
  assert.strictEqual(call.body.scenario, "without_new_hires");
  assert.strictEqual(call.body.published_target, "13000000.00");
  assert.strictEqual(call.body.revised_target, "12500000.00");
  assert.strictEqual(call.body.phased_plan[0].expected_target, "11000000.00");
  assert.strictEqual(call.body.events.length, 2, "same event id must be sent twice to exercise duplicate suppression");
  assert.strictEqual(call.body.events[0].id, call.body.events[1].id);
  assert.ok(G.currentDraft.reconcile && G.currentDraft.reconcile.actual_revenue === "11400000.00");

  const rerendered = G.reconcileHtml(G.currentDraft);
  assert.match(rerendered, /id="reconcile-phase-target"[^>]*value="11000000.00"/);
  assert.match(rerendered, /id="reconcile-phase-fraction"[^>]*value="0.5"/);
  const other = G.reconcileHtml({ ...draft, draft_id: "other", reconcile: null,
    revenue: { partial_period: true, baseline: { amount: "10000000" } } });
  assert.match(other, /id="reconcile-prior"[^>]*value=""/);
  assert.match(other, /id="reconcile-partial"[^>]* checked/);
  assert.doesNotMatch(other, /cn-1|11500000/);
  assert.strictEqual(G.reconcileEvents.length, 0);
  calls.length = 0;
  G.reconcileEvents = [];
  G.currentDraft = JSON.parse(JSON.stringify(draft));
  G.reconcileHtml(G.currentDraft);
  await G.decideReconcileProposal("proposal:1", "accepted");
  call = calls.find(c => c.url.endsWith("/reconcile"));
  assert.deepStrictEqual(call.body, { proposal_decision: {
    id: "proposal:1", status: "accepted", report_generated_at: report.generated_at,
  } });
  assert.strictEqual(G.currentDraft.reconcile.forecast, report.forecast);
  assert.strictEqual(G.currentDraft.reconcile.actual_revenue, report.actual_revenue);
  assert.ok(G.currentDraft.reconcile.accepted_changes.some(p => p.id === "proposal:1"));
  console.log("issue 4300 Goals reconciliation UI offline: PASS");
})().catch(function (error) {
  console.error(error);
  process.exit(1);
});
