#!/usr/bin/env node
"use strict";
/* #4299 — offline guards for Goals -> Project initiative preview rendering:
 * populated/empty/multi-department/error responses, field mapping, revision
 * and state merge, duplicate prevention, accessibility labels and preview-only
 * navigation without live mutations. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { loadGrowthPlanUi, ROOT } = require("./growth_plan_ui_test_support");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/goals/goals.html");
assert.match(html, /20_growth_plan\.js\?v=3/);
assert.match(html, /20c_growth_plan_draft\.js\?v=6/);
assert.match(html, /20j_growth_plan_initiatives\.js\?v=3/);
assert.match(html, /goals-growth-plan\.css\?v=4/);

const ui = read("botui/ui/suite/goals/modules/20_growth_plan.js");
const rich = read("botui/ui/suite/goals/modules/20j_growth_plan_initiatives.js");
assert.match(ui, /\/initiatives\/preview/);
assert.match(ui, /data-growth-plan-propose-initiatives/);
assert.match(ui, /goals-plan-propose-initiatives/);
assert.match(ui, /goals-plan-key-results/);
assert.match(ui, /goals-plan-cost/);
assert.match(ui, /goals-plan-when/);
assert.match(ui, /goals-plan-infeasible/);
assert.match(ui, /project_deep_link/);
assert.match(ui, /initiativePreviewBusy/);
assert.match(ui, /initiative_preview/);
assert.match(rich, /data-initiative-wbs/);
assert.match(rich, /data-gantt-start/);
assert.match(rich, /data-initiative-project-preview/);
assert.match(rich, /data-initiative-goals-return/);
assert.match(rich, /aria-label/);
assert.match(rich, /initiativeProjectLink/);
assert.match(rich, /goals_return_link/);

const previewRs = read("botserver/crates/botanalytics/src/goals/growth_plan/handlers_preview.rs");
assert.match(previewRs, /preview_growth_plan_initiatives/);
assert.match(previewRs, /super::compose::deep_link_for\(/);
assert.match(previewRs, /zero_live_records: true/);
assert.match(previewRs, /preview=wbs/);
const typesRs = read("botserver/crates/botanalytics/src/goals/growth_plan/types.rs");
assert.match(typesRs, /pub struct InitiativePreviewResponse/);
assert.match(typesRs, /pub initiatives: Vec<InitiativeProposal>/);
assert.match(typesRs, /pub project_preview_link: String/);
assert.match(typesRs, /pub goals_return_link: String/);
assert.match(typesRs, /pub existing_project_id: Option<Uuid>/);

const { G, doc, win } = loadGrowthPlanUi();
const company = "00000000-0000-0000-0000-000000000001";
const marketing = "11111111-1111-1111-1111-111111111111";
const sales = "22222222-2222-2222-2222-222222222222";
const cs = "33333333-3333-3333-3333-333333333333";
const pricing = "44444444-4444-4444-4444-444444444444";
const finance = "55555555-5555-5555-5555-555555555555";
const mktLead = "aaaaaaaa-1111-0000-0000-000000000001";
const salesLead = "aaaaaaaa-2222-0000-0000-000000000002";
const csLead = "aaaaaaaa-3333-0000-0000-000000000003";
const pricingLead = "aaaaaaaa-4444-0000-0000-000000000004";
const finLead = "aaaaaaaa-5555-0000-0000-000000000005";
const units = [
  { id: company, kind: "company", name: "Company", lead_user_id: "aaaaaaaa-0000-0000-0000-000000000000", lead_name: "CEO", included: true },
  { id: marketing, kind: "department", name: "Marketing", lead_user_id: mktLead, lead_name: "Mara Marketing", included: true },
  { id: sales, kind: "department", name: "Sales", lead_user_id: salesLead, lead_name: "Sam Sales", included: true },
  { id: cs, kind: "department", name: "Customer Success", lead_user_id: csLead, lead_name: "Casey Success", included: true },
  { id: pricing, kind: "department", name: "Pricing", lead_user_id: pricingLead, lead_name: "Priya Pricing", included: true },
  { id: finance, kind: "department", name: "Finance", lead_user_id: finLead, lead_name: "Fran Finance", included: true },
];
const objectives = [
  { item_key: "dept-mkt", unit_id: marketing, key_results: [{ item_key: "kr-pipeline", title: "Qualified pipeline" }] },
  { item_key: "dept-sales", unit_id: sales, key_results: [{ item_key: "kr-sales", title: "New customer revenue" }] },
  { item_key: "dept-cs", unit_id: cs, key_results: [{ item_key: "kr-renewal", title: "Renewal revenue" }] },
  { item_key: "dept-pricing", unit_id: pricing, key_results: [{ item_key: "kr-price", title: "Price effect" }] },
  { item_key: "dept-fin", unit_id: finance, key_results: [{ item_key: "kr-recon", title: "Revenue reconciliation" }] },
];
const returnLink = "app://goals?tab=growth-plan&plan_id=draft-1&revision=2";
const previewLink = "app://project?growth_plan_id=draft-1&revision=2&preview=wbs";
const shared = {
  item_key: "initiative:qualified-pipeline", initiative_id: "10000000-0000-0000-0000-000000000001",
  title: "Qualified pipeline programme", why_needed: "Marketing and Sales share one pipeline initiative",
  kind: "new_project", existing_project_id: null, match_explanation: "matched <active> project by scope and dates",
  key_result_keys: ["kr-pipeline", "kr-sales"], accountable_sponsor_id: mktLead, sponsor_missing: false,
  expected_impact_low: "pipeline for 500000 BRL", expected_impact_high: "up to 500000 BRL if converted",
  assumptions: ["Pipeline is a leading indicator, not revenue"],
  scope: "Joint qualified-pipeline campaign, handoff and conversion review", deliverables: [
    { item_key: "d1", name: "Qualified pipeline campaign", expected_output: "Campaign brief", due_date: "2026-01-09", milestone: false },
    { item_key: "d2", name: "Lead handoff review", expected_output: "Weekly review", due_date: "2026-01-16", milestone: true },
  ], dependencies: [], milestones: [
    { item_key: "m1", name: "Campaign delivered", due_date: "2026-01-09", kind: "leading_indicator", realized_revenue: false },
    { item_key: "m2", name: "Handoff delivered", due_date: "2026-01-16", kind: "delivery_milestone", realized_revenue: false },
  ], budget: "0.00", team_ids: [marketing, sales], start_date: "2026-01-05", finish_date: "2026-01-16",
  financial_attribution_key: "contrib:shared", attribution_once: true, included: true, pinned: true,
  excluded_reason: null, infeasible_reason: null, wbs: [
    { item_key: "w1", name: "Campaign", start_date: "2026-01-05", finish_date: "2026-01-09", effort_hours: 40, owner_id: mktLead, dependency_keys: [], milestone: false },
    { item_key: "w2", name: "Handoff", start_date: "2026-01-12", finish_date: "2026-01-16", effort_hours: 24, owner_id: salesLead, dependency_keys: ["w1"], milestone: false },
  ], return_deep_link: returnLink, project_deep_link: previewLink,
};
const renewal = {
  item_key: "initiative:cs", initiative_id: "10000000-0000-0000-0000-000000000002",
  title: "Customer Success expansion and renewals", why_needed: "Existing renewal project covers part of the scope",
  kind: "extend_existing", existing_project_id: "99990000-0000-0000-0000-000000000001",
  match_explanation: "matched active project 99990000 by id/scope/dates 2026-01-01..2026-06-30",
  key_result_keys: ["kr-renewal"], accountable_sponsor_id: csLead, sponsor_missing: false,
  expected_impact_low: "900000 BRL", expected_impact_high: "up to 900000 BRL if leading indicators convert",
  assumptions: ["Extension preserves the active project"], scope: "Renewal expansion scope", deliverables: [],
  dependencies: [], milestones: [{ item_key: "m3", name: "Renewal playbook delivered", due_date: "2026-02-01", kind: "delivery_milestone", realized_revenue: false }],
  budget: "0.00", team_ids: [cs], start_date: "2026-01-05", finish_date: "2026-02-01",
  financial_attribution_key: "contrib:cs", attribution_once: true, included: true, pinned: false,
  excluded_reason: null, infeasible_reason: null,
  wbs: [{ item_key: "w3", name: "Renewal playbook", start_date: "2026-01-05", finish_date: "2026-02-01", effort_hours: 32, owner_id: csLead, dependency_keys: [], milestone: false }],
  return_deep_link: returnLink, project_deep_link: "app://project?project_id=99990000-0000-0000-0000-000000000001",
};
const pricingReview = {
  item_key: "initiative:pricing", initiative_id: "10000000-0000-0000-0000-000000000003",
  title: "Pricing review", why_needed: "Pricing needs a separate review",
  kind: "new_project", existing_project_id: null, match_explanation: "no active project matches; propose new project",
  key_result_keys: ["kr-price"], accountable_sponsor_id: pricingLead, sponsor_missing: false,
  expected_impact_low: "300000 BRL", expected_impact_high: "up to 300000 BRL", assumptions: [],
  scope: "Retained-volume price analysis", deliverables: [], dependencies: ["initiative:qualified-pipeline"],
  milestones: [], budget: "0.00", team_ids: [pricing], start_date: "2026-01-05", finish_date: "2026-01-23",
  financial_attribution_key: "contrib:pricing", attribution_once: true, included: true, pinned: false,
  excluded_reason: null, infeasible_reason: null,
  wbs: [{ item_key: "w4", name: "Price analysis", start_date: "2026-01-05", finish_date: "2026-01-23", effort_hours: 32, owner_id: pricingLead, dependency_keys: [], milestone: false }],
  return_deep_link: returnLink, project_deep_link: previewLink,
};
const financeTask = {
  item_key: "initiative:finance", initiative_id: "10000000-0000-0000-0000-000000000004",
  title: "Revenue reconciliation and returns control", why_needed: "Lightweight Finance reconciliation needs no project",
  kind: "simple_task", existing_project_id: null, match_explanation: "lightweight Finance reconciliation needs no project; propose standalone task",
  key_result_keys: ["kr-recon"], accountable_sponsor_id: null, sponsor_missing: true,
  expected_impact_low: "measurement owner: no revenue attributed", expected_impact_high: "no revenue recognized",
  assumptions: ["No income recognized by closing a work item"], scope: "Monthly reconciliation",
  deliverables: [{ item_key: "d4", name: "Monthly revenue reconciliation", expected_output: "Signed reconciliation", due_date: "2026-01-23", milestone: true }],
  dependencies: [], milestones: [{ item_key: "m4", name: "Reconciliation delivered", due_date: "2026-01-23", kind: "delivery_milestone", realized_revenue: false }],
  budget: "0.00", team_ids: [finance], start_date: "2026-01-05", finish_date: "2026-01-23",
  financial_attribution_key: "contrib:fin", attribution_once: true, included: true, pinned: false,
  excluded_reason: null, infeasible_reason: null,
  wbs: [{ item_key: "w5", name: "Monthly reconciliation", start_date: "2026-01-05", finish_date: "2026-01-23", effort_hours: 8, owner_id: finLead, dependency_keys: [], milestone: false }],
  return_deep_link: returnLink, project_deep_link: null,
};
const initiatives = [shared, renewal, pricingReview, financeTask];
const populated = {
  draft_id: "draft-1", revision: 2, initiatives, work_items: [
    { item_key: "w1", title: "Campaign", assignment: { user_id: mktLead } },
    { item_key: "w2", title: "Handoff", assignment: null },
  ], project_preview_link: previewLink, goals_return_link: returnLink, zero_live_records: true,
};
function baseDraft() {
  return {
    draft_id: "draft-1", revision: 1, status: "draft", period: "annual-2026", currency: "BRL",
    intent: { original_intent: "Grow revenue 30%", metric: "revenue" },
    revenue: { baseline: { amount: "10000000.00", currency: "BRL" }, absolute_target: { amount: "13000000.00", currency: "BRL" } },
    org_units: units, objectives, contributions: [], initiatives: [], work_items: [],
    review: { can_edit: true, owners: [] }, unresolved_inputs: [],
  };
}

const section = G.initiativesSectionHtml(Object.assign(baseDraft(), { revision: 2, initiatives }), objectives);
assert.match(section, /data-growth-plan-initiatives/);
assert.match(section, /data-initiative-preview-nav/);
assert.match(section, /data-initiative-preview-notice/);
assert.match(section, /aria-label="Initiative preview navigation"/);
assert.match(section, /data-initiative-project-preview href="app:\/\/project\?growth_plan_id=draft-1&amp;revision=2&amp;preview=wbs"/);
assert.match(section, /data-initiative-goals-return href="app:\/\/goals\?tab=growth-plan&amp;plan_id=draft-1&amp;revision=2"/);
assert.match(section, /aria-label="Include initiative: Qualified pipeline programme"/);
assert.match(section, /data-initiative-kind="new_project"/);
assert.match(section, /New project/);
assert.match(section, /Extend existing project/);
assert.match(section, /Simple task \(no project\)/);
assert.match(section, /data-initiative-pinned="true"/);
assert.match(section, /Mara Marketing/);
assert.match(section, /Casey Success/);
assert.match(section, /Missing accountable owner/);
assert.match(section, /matched &lt;active&gt; project by scope and dates/);
assert.match(section, /data-initiative-existing-project><strong>Existing project:<\/strong> 99990000-0000-0000-0000-000000000001/);
assert.match(section, /Marketing, Sales/);
assert.match(section, /pipeline for 500000 BRL → up to 500000 BRL if converted/);
assert.match(section, /Joint qualified-pipeline campaign/);
assert.match(section, /Pipeline is a leading indicator, not revenue/);
assert.match(section, /Qualified pipeline campaign/);
assert.match(section, /Campaign brief/);
assert.match(section, /leading_indicator/);
assert.match(section, /delivery_milestone/);
assert.match(section, /data-realized-revenue="false"/);
assert.match(section, /data-initiative-wbs="initiative:qualified-pipeline"/);
assert.match(section, /aria-label="Work breakdown and Gantt schedule"/);
assert.match(section, /data-wbs-row="w1" data-gantt-start="2026-01-05" data-gantt-finish="2026-01-09"/);
assert.match(section, /data-wbs-row="w2"[^>]*data-gantt-start="2026-01-12" data-gantt-finish="2026-01-16"/);
assert.match(section, /40/);
assert.match(section, /24/);
assert.match(section, /initiative:qualified-pipeline/);
assert.match(section, /Counted once even when teams collaborate \(contrib:shared\)/);
assert.match(section, /Delivery milestones and leading indicators are not realized revenue/);
assert.match(section, /data-initiative-standalone-task/);
assert.match(section, /Standalone task; no project is created/);
assert.match(section, /role="list"/);
assert.match(section, /role="listitem"/);
assert.match(section, /href="app:\/\/project\?project_id=99990000-0000-0000-0000-000000000001"/);
assert.ok(!/javascript:/i.test(section), "deep links must never accept javascript: URLs");
assert.strictEqual((section.match(/data-initiative-charter=/g) || []).length, 4);
const dupSection = G.initiativesSectionHtml(Object.assign(baseDraft(), { initiatives: [shared, shared] }), objectives);
assert.strictEqual((dupSection.match(/data-initiative-charter="initiative:qualified-pipeline"/g) || []).length, 1,
  "duplicate initiative keys render once");
const unsafe = Object.assign({}, shared, { project_deep_link: "javascript:alert(1)", return_deep_link: "javascript:alert(2)" });
const safeSection = G.initiativesSectionHtml(Object.assign(baseDraft(), { initiatives: [unsafe] }), objectives);
assert.ok(!/javascript:/i.test(safeSection), "unsafe deep links are dropped");

const scoped = { ...baseDraft(), revision: 2, initiative_preview: {
  project_preview_link: "//outside.invalid", goals_return_link: returnLink + "&plan_id=other",
} };
assert.strictEqual(G.initiativeLinks(scoped).goals_return_link, returnLink);
const shellLocation = win.location;
win.location = { pathname: "/suite/goals/goals.html" };
assert.equal(G.initiativeLinks(scoped).project_preview_link,
  "/suite/project/project.html?growth_plan_id=draft-1&revision=2&preview=wbs");
assert.equal(G.initiativeLinks(scoped).goals_return_link,
  "/suite/goals/goals.html?tab=growth-plan&plan_id=draft-1&revision=2");
win.location = shellLocation;
assert.strictEqual(G.initiativeLinks(scoped).project_preview_link, previewLink);
for (const link of ["//outside.invalid", "app://other", "app://project?project_id=other", previewLink]) {
  assert.strictEqual(G.initiativeProjectLink({ ...renewal, project_deep_link: link }, scoped), "");
}
assert.strictEqual(G.initiativeProjectLink({ ...financeTask, project_deep_link: previewLink }, scoped), "");
assert.strictEqual(G.initiativeProjectLink(shared, baseDraft()), "");
assert.strictEqual(G.initiativeProjectLink(shared, { ...scoped, revision: 3 }), previewLink.replace("revision=2", "revision=3"));
assert.strictEqual(G.initiativeProjectLink(shared, { ...scoped, draft_id: "other" }), "");
assert.strictEqual(G.readInitiativePreview({ draft_id: "other", draft: populated }), null);
assert.strictEqual(G.readInitiativePreview({ revision: 9, draft: populated }), null);
const fullReturn = returnLink + "&period=annual-2026&branch_id=" + company + "&detail_unit=Marketing";
assert.strictEqual(G.initiativeLinks({ ...scoped, deep_link: fullReturn }).goals_return_link, fullReturn);

const nested = G.readInitiativePreview({
  draft_id: "draft-1", revision: 5, project_preview_link: "app://project?preview=wbs",
  draft: { initiatives: [shared], work_items: [], deep_link: returnLink },
});
assert.ok(nested);
assert.strictEqual(nested.revision, 5);
assert.strictEqual(nested.initiatives.length, 1);
assert.strictEqual(nested.goals_return_link, "");
assert.strictEqual(nested.project_preview_link, "app://project?preview=wbs");

(async () => {
  let renderCount = 0;
  const root = {
    _html: "",
    get innerHTML() { return this._html; },
    set innerHTML(value) { this._html = String(value); renderCount += 1; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
  };
  doc._ids["growth-plan-body"] = root;
  doc._ids["growth-plan-status"] = { textContent: "" };
  const calls = [];
  const ok = (body) => ({ ok: true, status: 200, json: async () => body });
  const fail = (status, body) => ({ ok: false, status, json: async () => body });

  calls.length = 0;
  win.fetch = async function (url, init) {
    calls.push({ url, method: init && init.method, body: init && JSON.parse(init.body) });
    return ok(populated);
  };
  G.currentDraft = baseDraft();
  const result = await G.proposeInitiatives();
  assert.ok(result);
  assert.strictEqual(calls.length, 1);
  assert.strictEqual(calls[0].method, "POST");
  assert.ok(/\/api\/goals\/growth-plan\/draft-1\/initiatives\/preview$/.test(calls[0].url));
  assert.ok(!calls.some((call) => /publish|approve|reject|reconcile|assignments|\/draft-1$/.test(call.url)),
    "preview must not call live mutation routes");
  assert.deepStrictEqual(calls[0].body, { pinned_item_keys: [], excluded_item_keys: [], existing_projects: [] });
  assert.strictEqual(G.currentDraft.revision, 2);
  assert.strictEqual(G.currentDraft.initiatives.length, 4);
  assert.strictEqual(G.currentDraft.work_items.length, 2);
  assert.strictEqual(G.currentDraft.initiative_preview.project_preview_link, previewLink);
  assert.strictEqual(G.activeTab, "plan");
  assert.match(doc._ids["growth-plan-status"].textContent, /Proposed initiatives are ready\. Nothing has been created yet\./);
  assert.match(root.innerHTML, /Qualified pipeline programme/);
  assert.match(root.innerHTML, /aria-label="Include initiative: Qualified pipeline programme"/);
  assert.strictEqual((root.innerHTML.match(/data-initiative-charter=/g) || []).length, 4);
  assert.ok(G.initiativePreview && !G.initiativePreviewBusy);

  calls.length = 0;
  root.querySelectorAll = selector => selector === "[data-initiative-key]"
    ? [{ checked: false, getAttribute: () => pricingReview.item_key }] : [];
  win.fetch = async (_, init) => {
    calls.push(JSON.parse(init.body));
    return ok({ ...populated, revision: 3 });
  };
  assert.ok(await G.proposeInitiatives());
  root.querySelectorAll = () => [];
  assert.deepStrictEqual(calls[0].pinned_item_keys, [shared.item_key]);
  assert.deepStrictEqual(calls[0].excluded_item_keys, [pricingReview.item_key]);
  assert.strictEqual(calls.length, 1);
  assert.strictEqual((root.innerHTML.match(/data-initiative-charter=/g) || []).length, 4,
    "re-rendering replaces cards instead of appending duplicates");
  assert.strictEqual((root.innerHTML.match(/data-growth-plan-initiatives/g) || []).length, 1);

  calls.length = 0;
  let release;
  win.fetch = function (url, init) {
    calls.push({ url, method: init && init.method });
    return new Promise(function (resolve) {
      release = function () { resolve(ok({ ...populated, revision: 4 })); };
    });
  };
  const first = G.proposeInitiatives();
  const second = G.proposeInitiatives();
  await Promise.resolve();
  assert.strictEqual(calls.length, 1, "double click sends only one preview request");
  release();
  await Promise.all([first, second]);
  assert.ok(!G.initiativePreviewBusy);
  assert.strictEqual((root.innerHTML.match(/data-initiative-charter=/g) || []).length, 4);

  const pending = G.proposeInitiatives();
  const replacement = { ...baseDraft(), draft_id: "draft-2" };
  G.currentDraft = replacement;
  release();
  assert.strictEqual(await pending, null);
  assert.strictEqual(replacement.revision, 1);
  assert.deepStrictEqual(replacement.initiatives, []);

  const empty = {
    draft_id: "draft-1", revision: 3, initiatives: [], work_items: [],
    project_preview_link: "app://project?growth_plan_id=draft-1&revision=3&preview=wbs",
    goals_return_link: "app://goals?tab=growth-plan&plan_id=draft-1&revision=3",
    zero_live_records: true,
  };
  const stale = Object.assign(baseDraft(), { revision: 2, initiatives: [shared], work_items: [{ item_key: "w1" }] });
  G.currentDraft = stale;
  G.initiativePreview = null;
  win.fetch = async function () { return ok(empty); };
  await G.proposeInitiatives();
  assert.strictEqual(stale.initiatives.length, 0, "empty response clears stale initiatives");
  assert.strictEqual(stale.work_items.length, 0, "empty response clears stale work items");
  assert.strictEqual(stale.revision, 3);
  assert.match(doc._ids["growth-plan-status"].textContent, /No initiatives were proposed/);
  assert.match(root.innerHTML, /data-empty-initiatives/);
  assert.match(root.innerHTML, /data-initiative-project-preview/);
  assert.match(root.innerHTML, /data-initiative-goals-return/);
  assert.ok(!/data-initiative-charter=/.test(root.innerHTML));

  const fresh = baseDraft();
  fresh.revision = 7;
  G.renderDraft(fresh);
  assert.strictEqual(G.initiativePreview, null, "fresh draft clears stale preview links");
  assert.match(root.innerHTML,
    /data-initiative-project-preview href="app:\/\/project\?growth_plan_id=draft-1&amp;revision=7&amp;preview=wbs"/);

  G.currentDraft = Object.assign(baseDraft(), { initiatives: [shared], work_items: [{ item_key: "w1" }] });
  const before = JSON.stringify(G.currentDraft);
  const beforeRenders = renderCount;
  const errors = [
    [fail(403, { code: "growth_plan_forbidden" }), /permission to edit this plan/],
    [fail(500, { code: "boom" }), /could not be created or updated|unavailable/],
    [Promise.reject(new Error("offline")), /service is unavailable/],
    [ok({ ...populated, draft_id: "other" }), /could not be interpreted/],
    [ok({ ...populated, revision: 1 }), /could not be interpreted/],
    [ok({ unexpected: true }), /could not be interpreted/],
  ];
  for (const [response, pattern] of errors) {
    win.fetch = async function () {
      if (response && typeof response.then === "function") return response;
      return response;
    };
    const ignored = await G.proposeInitiatives();
    assert.strictEqual(ignored, null);
    assert.match(doc._ids["growth-plan-status"].textContent, pattern);
    assert.strictEqual(JSON.stringify(G.currentDraft), before, "errors never mutate the draft");
    assert.strictEqual(renderCount, beforeRenders, "errors never re-render stale UI");
    assert.ok(!G.initiativePreviewBusy, "busy flag resets after errors");
  }

  const strategy = { org_id: "org", branch_id: "branch", language: "en", is_current: true,
    version: 2, title: "Renewals", body: "<b>Price review</b>" };
  const view = loadGrowthPlanUi({ fetch: async () => ({ ok: true, json: async () => ({ current: strategy }) }) });
  const plan = { org_id: "org", branch_id: "branch", review: { can_edit: true } };
  const fields = { summary: {}, p: {} };
  const panel = { hidden: true, isConnected: true, querySelector: key => fields[key] };
  const strategyRoot = { querySelector: () => panel };
  view.G.currentDraft = plan;
  await view.G.loadInitiativeStrategy(strategyRoot, plan);
  assert.equal(panel.hidden, false);
  assert.match(fields.summary.textContent, /Renewals · v2/);
  assert.equal(fields.p.textContent, strategy.body);
  panel.hidden = true;
  strategy.branch_id = "other";
  await view.G.loadInitiativeStrategy(strategyRoot, plan);
  assert.equal(panel.hidden, true);
  strategy.branch_id = "branch";
  view.G.currentDraft = { ...plan };
  await view.G.loadInitiativeStrategy(strategyRoot, plan);
  assert.equal(panel.hidden, true);
  view.G.currentDraft = plan;
  plan.review.restricted_finance = true;
  await view.G.loadInitiativeStrategy(strategyRoot, plan);
  assert.equal(panel.hidden, true);

  console.log("issue 4299 Goals initiatives preview UI offline: PASS");
})().catch(function (error) {
  console.error(error);
  process.exit(1);
});
