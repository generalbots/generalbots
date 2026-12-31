"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const compare = require("../js/cloud-plan-compare.js");

const free = { id: "free-1", plan_id: "free", status: "active" };
const unrelated = { id: "other", plan_id: "extra-storage", status: "active" };
const model = services => compare.buildModel({ organizations: [{ id: "ours", plan: "free" }], services });

test("only one active subscription matching the current plan can be upgraded", async () => {
  assert.equal(model([unrelated, free]).subscription.id, free.id);
  assert.equal(model([free, unrelated]).subscription.id, free.id);
  assert.equal(compare.buildModel({ organizations: [{ plan: "free" }, { plan: "free" }],
    services: [free] }).subscription, null);
  assert.equal(compare.buildModel({ organizations: [{ plan: "unknown" }],
    services: [{ ...free, plan_id: "unknown" }] }).subscription, null);
  for (const services of [[unrelated], [{ ...free, org_id: "another" }], [free, { ...free, id: "second" }],
      [{ ...free, status: "cancelled" }], [{ ...free, status: "suspended" }]]) {
    const current = model(services);
    assert.equal(current.subscription, null);
    const result = await compare.performUpgrade({ model: current, request: () => assert.fail("no quote") });
    assert.equal(result.error.code, "subscription_missing");
  }
});

function panel() {
  return { hidden: true, innerHTML: "", addEventListener() {}, querySelector() { return null; } };
}

test("a late result cannot reopen a closed review or replace a newer one", async () => {
  const mount = panel();
  const options = { mount, plans: {}, offers: [], services: [free], signedIn: true };
  const opening = compare.openPanel(options);
  compare.closePanel(mount);
  assert.equal(await opening, null);
  assert.equal(mount.hidden, true);
  assert.equal(mount.innerHTML, "");
  const stale = compare.openPanel(options);
  const current = compare.openPanel({ ...options, signedIn: false });
  assert.equal(await stale, null);
  assert.equal((await current).status, "guest");
});

test("opening again while upgrading keeps the original state and sends no requests", async () => {
  const mount = panel();
  const state = { busy: true, model: model([free]) };
  mount.__gbPlanCompareState = state;
  mount.innerHTML = "in progress";
  await compare.openPanel({ mount, request: () => assert.fail("no reload") });
  assert.equal(mount.__gbPlanCompareState, state);
  assert.equal(mount.innerHTML, "in progress");
});
