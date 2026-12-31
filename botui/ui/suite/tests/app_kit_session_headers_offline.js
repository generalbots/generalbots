"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");

test("app kit scopes session headers to same-origin requests", async () => {
  const window = {
    location: new URL("https://uat.example.test/suite/kyc/kyc.html"),
    GBSession: { token: () => "dummy" }
  };
  const context = {
    window, URL, document: { cookie: "a=1; csrf_token=local%2Dtest" },
    fetch: async (_, opts) => ({ ok: true, ...opts })
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../js/gb-app-kit.js"), "utf8"), context);
  const request = window.GBAppKit.apiRaw;
  const write = await request("/api/test", { method: "post" });
  assert.equal(write.headers["X-CSRF-Token"], "local-test");
  assert.equal(write.redirect, "error");
  assert.equal(write.headers.Authorization, "Bearer dummy");
  for (const method of ["GET", "HEAD", "OPTIONS"]) {
    assert.equal((await request("/api/test", { method })).headers["X-CSRF-Token"], undefined);
  }
  const remote = await request("//external.example.test/api", { method: "POST" });
  assert.deepEqual(Object.keys(remote.headers), []);
  const custom = { "x-csrf-token": "explicit", authorization: "explicit" };
  const result = await request("/api/test", { method: "DELETE", headers: custom });
  assert.deepEqual({ ...result.headers }, custom);
});
