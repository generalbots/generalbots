"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const auth = require("../../login/js/cloud-auth.js");
test("relative Cloud dashboard returns to Cloud after login", () => {
  const origin = "http://localhost:5000";
  const baseUrl = "http://localhost:4000";
  global.window = { location: { origin }, CLOUD_CONFIG: { baseUrl } };
  try {
    const resolve = raw => {
      window.location.search = "?redirect=" + encodeURIComponent(raw);
      return auth.resolveRedirect("/dashboard", origin).href;
    };
    assert.equal(resolve("/dashboard?plan=free"), baseUrl + "/dashboard?plan=free");
    assert.equal(resolve("//foreign.example/dashboard"), baseUrl + "/dashboard");
    assert.equal(resolve("/suite/desktop.html"), origin + "/suite/desktop.html");
  } finally {
    delete global.window;
  }
});

test("auth context cannot navigate away from the new bot dialog", () => {
  const window = { location: { origin: "http://localhost:4000", pathname: "/dashboard",
    search: "?redirect=%2Fdashboard&plan=free" } };
  const document = { readyState: "loading", addEventListener() {} };
  const source = require("node:fs").readFileSync(require.resolve("../js/cloud-hx.js"), "utf8");
  require("node:vm").runInNewContext(source, { window, document, URL, URLSearchParams });
  const href = "/dashboard?new=bot";
  assert.equal(window.GBCloudHx.authLinkHref(href), href);
  assert.match(window.GBCloudHx.authLinkHref("/signup"), /plan=free/);
});
