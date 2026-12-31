"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { initOwnershipReport } = require("../js/cloud-ownership-report.js");

function refresh({ manual, failed, moved, hidden }) {
  const listeners = {};
  let focusCalls = 0;
  const button = { hasAttribute: () => true, focus() { focusCalls++; } };
  const status = { id: "scope-counts", querySelector: () => null };
  const report = {
    querySelector: selector => selector.startsWith("button") ? button : status,
    setAttribute() {}
  };
  const doc = {
    activeElement: manual ? button : {},
    querySelector: selector => selector === "#scope-counts" ? status : report,
    addEventListener(name, callback) { listeners[name] = callback; }
  };
  initOwnershipReport(doc);
  listeners["htmx:beforeRequest"]({ target: button });
  if (moved) doc.activeElement = {};
  report.hidden = hidden;
  if (failed) listeners["htmx:responseError"]({ target: button });
  else listeners["htmx:afterSwap"]({ target: status });
  return focusCalls;
}

for (const failed of [false, true]) {
  test("automatic report refresh leaves focus alone, failed=" + failed, () => {
    assert.equal(refresh({ failed }), 0);
  });
  test("manual refresh respects the current focus and visibility, failed=" + failed, () => {
    assert.equal(refresh({ failed, manual: true }), 1);
    assert.equal(refresh({ failed, manual: true, moved: true }), 0);
    assert.equal(refresh({ failed, manual: true, hidden: true }), 0);
  });
}
