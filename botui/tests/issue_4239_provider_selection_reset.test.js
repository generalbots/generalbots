"use strict";

const { test } = require("node:test");
const assert = require("node:assert/strict");
const workspace = require("../ui/cloud/js/cloud-provider-workspace.js");
const core = require("../ui/cloud/js/cloud-provider-workspace-core.js");

test("revoked URL seller selection invalidates pending work and clears seller UI state", () => {
  const switcher = core.createSwitcher();
  const active = switcher.switchTo("seller-a");
  const state = {
    active: { provider_org_id: "seller-a" }, activeToken: active.token,
    activeSignal: active.signal,
    query: { providerId: "seller-a", customerId: "customer-a", cursor: "next", step: "billing", q: "A-only", status: "failed_payment" }
  };
  let cleared = 0, removed = 0, urlUpdated = false;

  workspace.resetUnavailableSelection(state, switcher,
    () => { cleared += 1; },
    () => { removed += 1; },
    replace => { urlUpdated = replace; });

  assert.equal(switcher.isCurrent(active.token, "seller-a"), false);
  assert.equal(state.active, null);
  assert.equal(state.activeToken, 0);
  assert.equal(state.activeSignal, null);
  assert.deepEqual(state.query, {
    providerId: null, customerId: null, cursor: "", step: "", q: "", status: ""
  });
  assert.equal(cleared, 1);
  assert.equal(removed, 1);
  assert.equal(urlUpdated, true);
});
