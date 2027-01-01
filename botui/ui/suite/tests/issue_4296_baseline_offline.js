"use strict";
const assert = require("node:assert/strict");
const { loadGrowthPlanUi } = require("./growth_plan_ui_test_support");
const { G, doc } = loadGrowthPlanUi();
const fields = {
  metric: { value: "net_invoiced_revenue" }, report: { value: "Synthetic <report>" },
  revision: { value: "r1" }, asof: { value: "2025-01-02T14:00" },
  prior: { checked: true }, confirm: { checked: true }, amount: { value: "10000000" },
};
const root = { querySelector: selector => fields[selector.slice(6)] };
const request = { period: "annual-2026", currency: "BRL" };
assert.ok(G.addManualBaseline(root, request, fields.amount.value));
assert.equal(request.revenue.comparison_period, "annual-2025");
assert.equal(request.baseline.verified, true);
assert.equal(request.baseline.manual_provenance, fields.report.value);
assert.ok(request.baseline.as_of.endsWith("Z"));
const draft = {
  period: "q1-2026", currency: "BRL", review: { can_edit_revenue: true, can_edit: true },
  revenue: { source_kind: "manual", authoritative_source: "Synthetic <report>",
    metric: "net_invoiced_revenue", requested_relative_change: "30", includes_returns: false,
    annual_forecast: "14000000", seasonality_assumption: "seasonal", partial_period: true,
    incremental_delta: { amount: "3000000.00", currency: "BRL" } },
};
Object.assign(draft.revenue, {
  branch_filter: "synthetic-branch", entity_scope: "Sample Retailer",
  includes_cancellations: true, includes_taxes: false, gross_or_net: "net",
  comparison_period: "q1-2025", baseline_window_start: "2025-01-01", baseline_window_end: "2025-03-31",
});
const edit = {};
assert.ok(G.confirmRevenueEdit(root, draft, edit));
assert.equal(edit.revenue.comparison_period, "q1-2025");
assert.equal(edit.revenue.baseline.amount, "10000000");
for (const key of ["branch_filter", "entity_scope", "includes_cancellations", "includes_taxes",
    "includes_returns", "gross_or_net"]) {
  assert.equal(edit.revenue.baseline[key], draft.revenue[key], key);
}
assert.equal(edit.revenue.baseline.as_of_period_end, "2025-03-31");
doc.documentElement = { lang: "pt-BR" };
const html = G.revenueSummary(draft);
for (const label of ["30,0%", "Net invoiced revenue", "BRL 3000000.00", "14000000",
  "seasonal", "Synthetic &lt;report&gt;", "Includes returns"]) assert.ok(html.includes(label), label);
doc.documentElement.lang = "en";
assert.match(G.revenueSummary(draft), /30\.0%/);
draft.review.restricted_finance = true;
assert.doesNotMatch(G.revenueSummary(draft), /Synthetic|3000000|14000000/);
const denied = {};
G.confirmRevenueEdit(root, draft, denied);
assert.deepEqual(denied, {});
fields.confirm.checked = false;
const missing = {};
G.addManualBaseline(root, missing, "");
assert.equal(missing.baseline, undefined);
console.log("PASS #4296 manual baseline, comparable periods, localized display and restricted view");

fields.sync = { value: "synthetic-kr" };
fields.forecast = { value: "14000000" };
fields.season = { value: "Holiday peak" };
const connected = { period: "q1-2026", currency: "BRL" };
assert.ok(G.addManualBaseline(root, connected, ""));
assert.equal(connected.baseline, undefined);
assert.equal(connected.revenue.source_kind, "key_result");
assert.equal(connected.revenue.source_ref, fields.sync.value);
assert.equal(connected.revenue.comparison_period, "q1-2025");
assert.equal(connected.revenue.annual_forecast, fields.forecast.value);
assert.equal(connected.revenue.seasonality_assumption, fields.season.value);
assert.doesNotMatch(JSON.stringify(connected), /Synthetic <report>|10000000/);

(async () => {
  let request;
  const { G } = loadGrowthPlanUi({ fetch: async (url, options) => {
    request = { url, options };
    return { ok: true, json: async () => ({}) };
  } });
  G.renderReadOnly = () => {};
  await G.runRevenueQuery("Synthetic private amount", "annual-2026", "BRL");
  assert.equal(request.url, "/api/goals/growth-plan/revenue/query");
  assert.equal(request.options.method, "POST");
  assert.equal(JSON.parse(request.options.body).question, "Synthetic private amount");
  console.log("PASS #4296 synced aggregate, partial forecast and private question URL");
})().catch(error => { console.error(error); process.exitCode = 1; });
