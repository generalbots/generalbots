"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync(require.resolve("../js/cloud-plans.js"), "utf8");
const context = vm.createContext({
  document: { addEventListener() {} },
  window: { GBCloudQuote: require("../js/cloud-quote.js") },
});
vm.runInContext(source, context);

function select(offers, plan = "shared", period = "monthly") {
  const result = vm.runInContext(
    `publishedOffers = ${JSON.stringify(offers)}; selectPlanOffer(${JSON.stringify(plan)}, ${JSON.stringify(period)})`,
    context,
  );
  return result && JSON.parse(JSON.stringify(result));
}

const offer = (overrides = {}) => ({
  offer_code: "standard-usd",
  sku: "standard",
  seller_branch_id: "seller-a",
  interval: "monthly",
  unit_amount_minor: 1299,
  ...overrides,
});

test("selects the sole published offer matching a canonical plan and period", () => {
  const matching = offer();
  assert.deepEqual(select([offer({ sku: "private-cloud" }), matching]), matching);
  assert.deepEqual(select([matching], "standard", "monthly"), matching);
});

test("an ambiguous plan and period is unavailable instead of choosing catalog order", () => {
  const first = offer();
  const secondSeller = offer({ offer_code: "standard-eu", seller_branch_id: "seller-b", currency: "EUR" });
  assert.equal(select([first, secondSeller]), null);
  assert.equal(select([secondSeller, first]), null);
});

test("annual aliases resolve to the yearly period while unrelated periods do not", () => {
  const annual = offer({ interval: "annual" });
  assert.deepEqual(select([annual], "shared", "yearly"), annual);
  assert.equal(select([offer({ interval: "yearly" })], "shared", "monthly"), null);
});

for (const [surface, api] of [
  ["checkout", require("../js/cloud-quote.js")],
  ["comparison", require("../../suite/js/cloud-plan-compare.js")],
]) {
  test(surface + " never picks a seller or revision by catalog order", () => {
    const first = offer({ revision: 1 });
    const other = offer({ seller_branch_id: "seller-b" });
    assert.equal(api.selectPublishedOffer([first, other], "shared", "monthly"), null);
    assert.equal(api.selectPublishedOffer([other, first], "shared", "monthly"), null);
    assert.equal(api.selectPublishedOffer([first, offer({ revision: 2 })], "shared", "monthly"), null);
    assert.equal(api.selectPublishedOffer([offer({ interval: "weekly" })], "shared", "monthly"), null);
    assert.equal(api.selectPublishedOffer([first], "shared", "monthly"), first);
  });
}

test("comparison excludes ambiguous billing terms", () => {
  const compare = require("../../suite/js/cloud-plan-compare.js");
  const annual = offer({ interval: "yearly" });
  const other = offer({ interval: "annual", seller_branch_id: "other" });
  assert.deepEqual(compare.availablePeriods([offer(), annual, other], "shared"), ["monthly"]);
});
