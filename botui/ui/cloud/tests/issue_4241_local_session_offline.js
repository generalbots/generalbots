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

test("concurrent cookie-session failures hand off once and never replay a write", async () => {
  const sent = [], navigations = [];
  const location = new URL("http://localhost:4000/dashboard?new=bot&email=private");
  location.assign = url => navigations.push(new URL(url));
  const context = {
    Headers, URL, URLSearchParams, getToken: () => null, hasCloudUiSession: () => true,
    window: { location, GB_LOGIN_URL: "http://localhost:5000" },
    document: { readyState: "loading", addEventListener() {} },
    fetch: async (url, init) => { sent.push(init.method); return { status: 401 }; },
  };
  vm.runInNewContext(require("node:fs").readFileSync(require.resolve("../js/cloud-hx.js"), "utf8"), context);
  vm.runInNewContext(methods, context);
  const responses = await Promise.all(["POST", "GET"].map(method =>
    context.cloudFetch("/api/cloud/bots", { method })));
  assert.deepEqual(responses.map(r => r.status), [401, 401]);
  assert.deepEqual(sent, ["POST", "GET"]);
  assert.equal(navigations.length, 1);
  assert.equal(navigations[0].searchParams.get("redirect"), "/dashboard?new=bot");
  assert.doesNotMatch(navigations[0].href, /private/);
});

test("anonymous requests and late 401s after a new sign-in leave navigation alone", async () => {
  for (const cookie of [false, true]) {
    let token = null;
    const context = {
      Headers, window: { location: {} }, hasCloudUiSession: () => cookie, getToken: () => token,
      fetch: async () => { if (cookie) token = "new-session"; return { status: 401 }; },
    };
    vm.runInNewContext(methods, context);
    assert.equal((await context.cloudFetch("/api/cloud/bots")).status, 401);
    assert.equal(context.window.location.href, undefined);
  }
});
