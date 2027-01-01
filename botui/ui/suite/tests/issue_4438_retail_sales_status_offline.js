"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const window = {};
vm.runInNewContext(fs.readFileSync(path.join(root,
  "botui/ui/suite/retail/retail-replenishment-model.js"), "utf8"), { window, Date, Number, String, Math });
const model = window.GBRetailReplenishmentModel;
const common = { windowDays: 7, assumptions: { minHistoryDays: 3 } };

const mixed = model.demandBasis({
  ...common,
  sales: [
    { sku: "A", units: 2, status: "completed" },
    { sku: "A", units: 90, status: "failed" },
    { sku: "A", units: 70, payment_status: "refunded" },
    { sku: "A", units: 60, refunded: true },
    { sku: "B", units: 100, status: "completed" },
  ],
}, {}, 3, "A");
assert.equal(mixed.measuredDays, 1, "failed, refunded, and other SKU sales do not count toward demand");
assert.equal(mixed.sampleAverage, 2, "voided sales cannot inflate the demand sample");
assert.equal(mixed.state, "insufficient", "a sparse valid sample remains explicitly insufficient");

const partial = model.demandBasis({ ...common, sales: [
  { sku: "A", units: 3, status: "partially_refunded" },
  { sku: "A", units: 8, paymentStatus: " DECLINED " },
] }, {}, 3, "A");
assert.equal(partial.measuredDays, 1);
assert.equal(partial.sampleAverage, 3, "a partial monetary refund alone does not void every unit");

const empty = model.demandBasis({ ...common, sales: [] }, {}, 3, "A");
assert.equal(empty.measuredDays, 0, "empty sales are not treated as measured zero demand");
assert.equal(empty.demandPerDay, null, "empty sales do not invent a demand rate");
assert.equal(empty.state, "unmeasured", "empty sales remain unmeasured");

console.log("#4438 Retail sales status offline checks passed");
