const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const plan = {
  summaryRow: (label, value) => label + "=" + value + "|",
  humanValue: String,
  contributionKindLabel: String
};
const document = { documentElement: { lang: "pt-BR" } };
const window = { __gbGoalsGrowthPlan: plan, __gbGoals: { t: (_, fallback) => fallback, escapeHtml: String } };
vm.runInNewContext(fs.readFileSync(__dirname + "/../modules/20f_growth_plan_reconcile.js", "utf8"),
  { document, window });
const draft = { review: { can_edit: false }, reconcile: {
  currency: "BRL", actual_revenue: "11500000.00", remaining_gap: "1500000.00",
  component_reconciliation: { refunds: "1234.56", reversals: 0, finance_total: "restricted" }
} };
const render = () => plan.reconcileHtml(draft).replace(/\s/g, " ");
assert.match(render(), /Actual revenue=R\$ 11\.500\.000,00/);
assert.match(render(), /Refunds=R\$ 1\.234,56/);
assert.match(render(), /Reversals=R\$ 0,00/);
assert.match(render(), /Finance total=restricted\|/);
document.documentElement.lang = "en-US";
assert.match(render(), /Remaining gap=R\$1,500,000\.00/);
draft.reconcile.actual_revenue = "9007199254740993.01";
assert.match(render(), /9,007,199,254,740,993\.01/);
console.log("PASS BRL reconciliation, refunds, zero, restricted values and decimal precision");
