"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

test("a late dashboard response cannot replace seller pricing or enable an unavailable trial", async () => {
  const grid = {};
  let requests = 0;
  const context = vm.createContext({
    window: { GBCloudQuote: require("../js/cloud-quote.js") },
    document: {
      addEventListener() {},
      getElementById: id => id === "plans-grid" ? grid : null,
    },
    escapeHtml: String,
    gbT: (_, fallback) => fallback,
    fetch: async () => { requests++; return { ok: false }; },
    API_BASE: "/api/cloud",
    plans: { shared: { name: "Standard", price: { type: "paid", amount_cents: 399 }, limits: {}, trial_days: 14 } },
  });
  vm.runInContext(fs.readFileSync(require.resolve("../js/cloud-plans.js"), "utf8"), context);
  const dashboard = fs.readFileSync(require.resolve("../js/cloud.js"), "utf8");
  vm.runInContext(dashboard.slice(dashboard.indexOf("async function loadDashboardPlans"),
    dashboard.indexOf("async function createOrgFromDashboard")), context);
  vm.runInContext("allPlans = plans; renderPlans('monthly')", context);
  assert.match(grid.innerHTML, /aria-disabled="true"/);
  assert.doesNotMatch(grid.innerHTML, /plan-trial|\$3\.99/);
  const before = grid.innerHTML;
  await context.loadDashboardPlans("synthetic");
  context.renderDashboardPlans(context.plans);
  assert.equal(requests, 0);
  assert.equal(grid.innerHTML, before);
});
