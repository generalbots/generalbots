"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const source = require("node:fs").readFileSync(require.resolve("../js/cloud-hx.js"), "utf8");

function failure(status, reportButton, verb = "GET") {
  const report = { hidden: false };
  const target = {
    matches: selector => reportButton && selector.includes("/cloud/partials/admin/ownership-summary"),
    closest: () => report
  };
  const afterBar = {};
  let banner;
  const host = {
    querySelector: () => ({ nextSibling: afterBar }),
    insertBefore(region, position) {
      assert.equal(position, afterBar);
      banner = region;
    }
  };
  const document = {
    readyState: "loading", addEventListener() {}, getElementById: () => null,
    querySelector: () => host, querySelectorAll: () => [],
    createElement: () => ({ setAttribute() {}, querySelector: () => ({}), appendChild() {} })
  };
  const window = {};
  require("node:vm").runInNewContext(source, { window, document, URL, URLSearchParams });
  window.GBCloudHx.handleFailure({ target, detail: { verb, xhr: { status } } });
  return { hidden: report.hidden, alert: !!banner && !banner.hidden };
}

test("restricted Home members do not get a retry for the admin report", () => {
  assert.deepEqual(failure(403, true), { hidden: true, alert: false });
});

test("other failures remain visible below the toolbar", () => {
  for (const args of [[403, false], [503, true], [403, true, "POST"]]) {
    assert.deepEqual(failure(...args), { hidden: false, alert: true });
  }
});
