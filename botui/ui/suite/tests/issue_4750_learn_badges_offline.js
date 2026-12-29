"use strict";
const assert = require("node:assert/strict");
const h = require("./shared_ui_harness");

h.test("Progress displays only earned summary badges and ignores stale results", async () => {
  const doc = h.makeDocument();
  for (const id of ["la-badges-grid", "la-stat-badges", "la-stat-hours"]) {
    const el = doc.createElement("div");
    el.id = id;
    doc.body.appendChild(el);
  }
  const sandbox = h.makeSandbox(doc);
  const award = { id: "first_course", name: "<First>", date: "2026-05-01", icon: "trophy" };
  const summary = { hours_learned: 2, courses_completed: 1, courses_in_progress: 1, badges: [award] };
  let progress = summary;
  const calls = [];
  sandbox.raw.GBSession = {
    async fetch(url) {
      calls.push(url);
      const body = url === "/api/learn/progress" ? await progress : [];
      return { ok: typeof body !== "number", status: typeof body === "number" ? body : 200,
        text: async () => JSON.stringify(body) };
    }
  };
  sandbox.raw.gbStates = {
    skeleton(el) { el.innerHTML = "loading"; },
    empty(el, spec) { el.innerHTML = spec.titleKey; },
    error(el, spec) { el.innerHTML = spec.errorDescKey || "error"; el.retry = spec.retry; }
  };
  h.load("learn/learn-states.js", sandbox);
  h.load("learn/learn-app.js", sandbox);
  await new Promise(resolve => setImmediate(resolve));
  const app = sandbox.raw._learnApp;
  const grid = doc.getElementById("la-badges-grid");
  const count = doc.getElementById("la-stat-badges");
  assert.equal(count.textContent, "1");
  assert.match(grid.innerHTML, /&lt;First&gt;.*Earned: 2026-05-01/);
  progress = 403;
  await app.loadProgress();
  assert.equal(count.textContent, "Unavailable");
  assert.equal(grid.innerHTML, "error-permission-denied");
  for (const badges of [null, [{}], [{ name: "Bad", date: {} }]]) {
    progress = { ...summary, badges };
    await grid.retry();
    assert.equal(count.textContent, "Unavailable");
    assert.match(grid.innerHTML, /Unavailable/);
    assert.equal(doc.getElementById("la-stat-hours").textContent, "2.0");
  }
  let release;
  progress = new Promise(resolve => { release = resolve; });
  const old = app.loadProgress();
  progress = { ...summary, badges: [] };
  await app.loadProgress();
  release(summary);
  await old;
  assert.equal(count.textContent, "0");
  assert.equal(grid.innerHTML, "learn-app-no-badges-yet");
  assert.ok(!calls.some(url => /badges|achievements/.test(url)));
});
h.finish();
