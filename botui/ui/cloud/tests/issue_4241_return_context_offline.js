"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const source = require("node:fs").readFileSync(require.resolve("../js/cloud-hx.js"), "utf8");
const auth = require("../../login/js/cloud-auth.js");

function shell(search) {
  const location = new URL("http://localhost:4000/dashboard" + search);
  const window = { location, GB_LOGIN_URL: "http://localhost:5000" };
  const document = { readyState: "loading", addEventListener() {} };
  require("node:vm").runInNewContext(source, { window, document, URL, URLSearchParams });
  return window;
}

test("session expiry keeps the new-bot action and seller but excludes private return data", () => {
  const w = shell("?new=bot&provider=host&offer=std&plan=shared&email=private&token=private&unknown=private#private");
  const url = new URL(w.GBCloudHx.sessionSignInUrl());
  assert.equal(url.origin, "http://localhost:5000");
  assert.equal(url.pathname, "/login");
  assert.equal(url.searchParams.get("redirect"), "/dashboard?provider=host&offer=std&plan=shared&new=bot");
  assert.equal(url.searchParams.get("offer"), "std");
  assert.doesNotMatch(url.href, /private/);
});

test("both origins sanitize nested return paths before copying them into links", t => {
  const params = new URLSearchParams({
    redirect: "/dashboard?offer=std&access_token=private&redirect=/private#private",
    return_to: "/invoices?email=private&locale=de", provider: "host"
  });
  global.window = shell("?" + params);
  t.after(() => { delete global.window; });
  for (const query of [window.GBCloudHx.publicAuthSearch(params), auth.publicAuthQuery(params)]) {
    const out = new URLSearchParams(query);
    assert.equal(out.get("redirect"), "/dashboard?offer=std");
    assert.equal(out.get("return_to"), "/invoices?locale=de");
    assert.equal(out.get("provider"), "host");
    assert.doesNotMatch(query, /private/);
  }
});

test("return context rejects external and normalized protocol-relative destinations", () => {
  const hx = shell("").GBCloudHx;
  for (const path of ["//example.test", "/x/..//example.test", "https://example.test", "/\\example.test"]) {
    assert.equal(hx.publicReturnPath(path), "");
  }
});

test("desktop return retains the selected app and run", () => {
  const hx = shell("").GBCloudHx;
  assert.equal(hx.publicReturnPath("/suite/desktop.html?app=vibe&run_id=run-1&token=private"),
    "/suite/desktop.html?app=vibe&run_id=run-1");
});
