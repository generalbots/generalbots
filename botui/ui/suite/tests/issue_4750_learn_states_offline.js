"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const read = file => fs.readFileSync(path.join(__dirname, "../learn", file), "utf8");
assert.doesNotMatch(read("learn-app.html"), /class="gb-state gb-state-(loading|error)"/);

const nodes = {};
const document = {
  addEventListener() {},
  getElementById(id) { return nodes[id] ??= { id, style: {} }; },
};
const course = { id: "course-a", title: "First", enrolled: true };
const summary = { hours_learned: 1, courses_completed: 0, courses_in_progress: 1, badges: null };
const replies = { courses: [course], certifications: [], progress: summary };
const window = {
  gbStates: {
    skeleton(host) { host.innerHTML = "loading"; },
    empty(host, spec) { host.innerHTML = spec.titleKey; },
    error(host, spec) {
      host.innerHTML = spec.errorDescKey || "error";
      host.retry = spec.retry;
    },
  },
};
async function fetch(url) {
  const data = replies[url.split("/").pop()];
  if (typeof data === "number") return { ok: false, status: data };
  return { ok: true, status: 200, text: async () => JSON.stringify(data) };
}
const context = vm.createContext({ window, document, fetch });
for (const file of ["learn-states.js", "learn-enroll.js", "learn-app.js"]) {
  vm.runInContext(read(file), context);
}

async function run() {
  await new Promise(resolve => setImmediate(resolve));
  const app = window._learnApp;
  const grid = nodes["la-courses-grid"];
  const certs = nodes["la-certs-grid"];
  const resume = nodes["la-continue"];
  const badges = nodes["la-badges-grid"];
  assert.match(grid.innerHTML, /First/);
  assert.equal(resume.hidden, false);
  assert.match(badges.innerHTML, /Unavailable/);
  assert.equal(nodes["la-stat-hours"].textContent, "1.0");

  replies.courses = [];
  await app.loadCourses();
  assert.equal(grid.innerHTML, "learn-app-no-courses");
  assert.equal(resume.hidden, true);
  replies.courses = [course];
  await app.loadCourses();
  assert.equal(resume.hidden, false);
  replies.courses = 403;
  replies.certifications = 500;
  await Promise.all([app.loadCourses(), app.loadCertifications()]);
  assert.equal(grid.innerHTML, "error-permission-denied");
  assert.equal(certs.innerHTML, "error");
  assert.equal(resume.hidden, true);
  replies.courses = [null];
  replies.certifications = {};
  await Promise.all([grid.retry(), certs.retry()]);
  assert.equal(grid.innerHTML, "error");
  assert.equal(certs.innerHTML, "error");
  replies.courses = [course];
  await grid.retry();
  assert.equal(resume.hidden, false);

  replies.progress = 401;
  await app.loadProgress();
  assert.equal(badges.innerHTML, "error-http-401");
  assert.equal(nodes["la-stat-hours"].textContent, "Unavailable");
  replies.progress = summary;
  await badges.retry();
  assert.equal(nodes["la-stat-hours"].textContent, "1.0");

  for (const invalid of [{}, [null], "unknown"]) {
    summary.badges = invalid;
    await app.loadProgress();
    assert.match(badges.innerHTML, /Unavailable/);
    assert.equal(nodes["la-stat-badges"].textContent, "Unavailable");
  }
  summary.badges = [];
  await app.loadProgress();
  assert.equal(badges.innerHTML, "learn-app-no-badges-yet");
  summary.badges = [{ name: "<First>", date: "<today>" }];
  await app.loadProgress();
  assert.match(badges.innerHTML, /&lt;First&gt;.*&lt;today&gt;/);
  console.log("issue 4750 Learn load and retry states: PASS");
}
run().catch(error => { console.error(error); process.exitCode = 1; });
