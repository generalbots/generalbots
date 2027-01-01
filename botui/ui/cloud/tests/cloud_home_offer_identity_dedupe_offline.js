"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const offer = require("../js/cloud-home-offer.js");

test("overlapping dashboard refreshes share /api/auth/me without caching identities", async () => {
  let calls = 0;
  let finish;
  const request = path => {
    assert.equal(path, "/api/auth/me");
    calls += 1;
    return new Promise(resolve => { finish = resolve; });
  };

  const first = offer.currentUser(request);
  const concurrent = offer.currentUser(request);
  assert.equal(calls, 0, "request begins on the next promise turn");
  await Promise.resolve();
  assert.equal(calls, 1, "concurrent callers share the in-flight request");
  finish({ user_id: "fixture-user", is_anonymous: false });
  assert.deepEqual(await first, { user_id: "fixture-user", is_anonymous: false });
  assert.deepEqual(await concurrent, { user_id: "fixture-user", is_anonymous: false });

  let secondFinish;
  const refreshed = offer.currentUser(path => {
    assert.equal(path, "/api/auth/me");
    calls += 1;
    return new Promise(resolve => { secondFinish = resolve; });
  });
  await Promise.resolve();
  assert.equal(calls, 2, "a later refresh rechecks the current identity");
  secondFinish({ is_anonymous: true });
  assert.deepEqual(await refreshed, { is_anonymous: true });
});

test("an in-flight identity cannot cross a workspace switch or session expiry", async () => {
  const listeners = {};
  const window = { addEventListener(type, fn) { listeners[type] = fn; } };
  const source = require("node:fs").readFileSync(require.resolve("../js/cloud-home-offer.js"), "utf8");
  require("node:vm").runInNewContext(source, { window });
  for (const event of ["gb:cloud-context-change", "gb:session-expired"]) {
    const stale = window.GBHomeOffer.currentUser(() => ({ user_id: "old" }));
    listeners[event]();
    const fresh = window.GBHomeOffer.currentUser(() => ({ user_id: "new" }));
    assert.equal((await stale).user_id, undefined);
    assert.equal((await fresh).user_id, "new");
  }
});
