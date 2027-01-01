"use strict";
const assert = require("node:assert/strict");
const test = require("node:test");
const vm = require("node:vm");
const source = require("node:fs").readFileSync(require.resolve("../js/cloud.js"), "utf8");
const methods = source.slice(source.indexOf("function requireAuth()"), source.indexOf("function openCalculator()"));
test("concurrent local reads reuse the member cookie without attempts to log in", async () => {
  const calls = [];
  const context = {
    Headers, getToken: () => null, hasCloudUiSession: () => true,
    location: { hostname: "127.0.0.1" },
    fetch: async (url, init) => { calls.push({ url, init }); return { status: 200 }; },
  };
  vm.runInNewContext(methods, context);
  assert.equal(context.requireAuth(), "cookie");
  await Promise.all(Array.from({ length: 9 }, () => context.cloudFetch("/api/cloud/bots")));
  assert.equal(calls.length, 9);
  for (const { url, init } of calls) {
    assert.equal(url, "/api/cloud/bots");
    assert.equal(init.credentials, "same-origin");
    assert.equal(init.headers.has("Authorization"), false);
  }
});
test("a rejected write is never replayed or retried with a different identity", async () => {
  const calls = [];
  const context = {
    Headers, getToken: () => "stale", window: { location: {} },
    localStorage: { removeItem: key => assert.equal(key, "management_token") },
    fetch: async (url, init) => { calls.push([url, init.method]); return { status: 401 }; },
  };
  vm.runInNewContext(methods, context);
  assert.equal((await context.cloudFetch("/api/cloud/bots", { method: "POST" })).status, 401);
  assert.deepEqual(calls, [["/api/cloud/bots", "POST"]]);
  assert.equal(context.window.location.href, "/login");
});
