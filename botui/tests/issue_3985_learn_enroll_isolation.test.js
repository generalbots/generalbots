"use strict";

/*
 * #3985 — enrolling in course A must never mark course B enrolled when B's
 * preview opens before A's response arrives.
 *
 * Loads the shipped Learn modules against a stub DOM and a two-course API. A's
 * enroll request is deliberately held; the learner switches to B before it
 * resolves, then A answers with enrollment-A.
 *
 * Run: node botui/tests/issue_3985_learn_enroll_isolation.test.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULES = path.join(__dirname, "..", "ui", "suite", "learn");
const TICK = 20;
let passed = 0;
let failed = 0;

function assertTrue(condition, label) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

function makeElement(id) {
  const classes = new Set();
  return {
    id,
    textContent: "",
    innerHTML: "",
    value: "",
    hidden: false,
    disabled: false,
    style: {},
    onclick: null,
    classList: {
      add(name) { classes.add(name); },
      remove(name) { classes.delete(name); },
      toggle(name, force) { (force === undefined ? !classes.has(name) : force) ? classes.add(name) : classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    setAttribute() {},
    removeAttribute() {},
    getAttribute() { return null; },
    focus() {},
    appendChild() {},
  };
}

function course(id, title) {
  return {
    id, title, description: "fixture", difficulty: "beginner",
    duration_minutes: 20, duration: "20 min", enrolled_count: 0,
    enrolled: false, enrollment_id: null, completed: false, progress: 0,
    lesson_count: 0, lessons_completed: 0, current_lesson_id: null,
    current_lesson_order: null, lessons: [],
  };
}

function boot() {
  const ids = {};
  const calls = [];
  const catalog = [course("course-a", "Course A"), course("course-b", "Course B")];
  let releaseA = null;

  const document = {
    body: { appendChild() {} },
    getElementById(id) { if (!ids[id]) ids[id] = makeElement(id); return ids[id]; },
    querySelectorAll() { return []; },
    querySelector() { return null; },
    createElement() { return makeElement("created"); },
  };

  function response(data, status, ok) {
    return {
      ok: ok !== false,
      status: status || 200,
      text: async () => (data === null ? "" : JSON.stringify(data)),
    };
  }

  async function fetchStub(input, init) {
    const url = String(input);
    const method = (init && init.method) || "GET";
    calls.push({ url, method });
    if (url.endsWith("/api/learn/courses")) return response(catalog);
    if (url.endsWith("/api/learn/certifications")) return response([]);
    if (url.endsWith("/api/learn/progress")) {
      return response({ user_id: "u", hours_learned: 0, courses_completed: 0, courses_in_progress: 0, courses_total: 2, streak: 0, longest_streak: 0, avg_session: 0, badges: [] });
    }
    if (url.endsWith("/api/learn/courses/course-a/enroll") && method === "POST") {
      return new Promise((resolve) => {
        releaseA = () => {
          const a = catalog.find((c) => c.id === "course-a");
          a.enrolled = true;
          a.enrollment_id = "enrollment-A";
          resolve(response({ id: "enrollment-A", progress_percent: 0 }));
        };
      });
    }
    if (url.endsWith("/enroll") && method === "POST") {
      const id = url.split("/courses/")[1].split("/enroll")[0];
      const c = catalog.find((item) => item.id === id);
      if (c) { c.enrolled = true; c.enrollment_id = "enrollment-" + id; }
      return response({ id: "enrollment-" + id, progress_percent: 0 });
    }
    return response(null);
  }

  const sandbox = {
    document,
    GBSession: { fetch: fetchStub },
    GBIcons: { names: [], html: () => "" },
    GBModal: { confirm: async () => true },
    gbT(key, fallback, params) {
      const text = String(fallback == null ? key : fallback);
      return text.replace(/\{\s*\$?([^{}]+?)\s*\}/g, (token, name) =>
        params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
    },
    setTimeout, clearTimeout, console,
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  ["learn-creator.js", "learn-enroll.js", "learn-app.js"].forEach((file) => {
    vm.runInContext(fs.readFileSync(path.join(MODULES, file), "utf8"), sandbox, { filename: file });
  });
  return { ids, calls, api: sandbox._learnApp, release: () => releaseA && releaseA() };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, TICK));

(async () => {
  const app = boot();
  await settle();
  const api = app.api;
  assertTrue(Boolean(api), "Learn console API is exposed");

  api.previewCourse("course-a");
  const pending = api.enrollCourse();
  await settle();
  assertTrue(app.calls.some((c) => c.method === "POST" && c.url === "/api/learn/courses/course-a/enroll"),
    "enrollment for A was submitted");

  // Switch to B while A is still in flight.
  api.previewCourse("course-b");
  const bPreview = app.ids["la-enroll-btn"].textContent;
  assertTrue(!/Continue|Unenroll/.test(bPreview), "B still offers an enroll action before A answers");

  app.release();
  await pending;
  await settle();

  const a = app.ids["la-courses-grid"].innerHTML;
  const postA = app.calls.filter((c) => c.method === "POST" && /\/enroll$/.test(c.url));
  assertTrue(postA.length === 1 && postA[0].url === "/api/learn/courses/course-a/enroll",
    "only A requested enrollment (got " + postA.map((c) => c.url).join(", ") + ")");
  assertTrue(a.indexOf("Course B") >= 0, "both cards remain in the catalog");
  assertTrue(a.indexOf(">Enrolled<") >= 0, "A is shown enrolled after its response");

  // B must still be unenrolled: its card action is Start/Continue for an
  // unenrolled course, never Unenroll, and no enrollment id was applied to B.
  const grid = app.ids["la-courses-grid"].innerHTML;
  const bStart = grid.indexOf("Course B");
  const afterB = grid.slice(bStart, bStart + 900);
  assertTrue(!/>Unenroll</.test(afterB), "B does not offer Unenroll after A's response");

  console.log("issue_3985_learn_enroll_isolation: " + passed + " passed, " + failed + " failed");
  if (failed) process.exitCode = 1;
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
