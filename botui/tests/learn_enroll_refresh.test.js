"use strict";

/*
 * Learn enroll -> read-model refresh (UAT build 405d4cee).
 *
 * The UAT enrolled through POST /api/learn/courses/:id/enroll and got 200, but
 * the Progress tab still read `courses_in_progress = 0` and the card still said
 * "0 enrolled". This harness loads the real Learn modules against a stubbed DOM
 * and a small in-memory API to pin the client half of the contract: after a
 * successful enroll the console must re-read BOTH /api/learn/courses (card
 * state) and /api/learn/progress (counters), and render the new state instead
 * of keeping a cached progress object.
 *
 * The server half (`progress_counts`) is covered by the botlearn unit tests:
 * a 0% enrollment, and a course with no lessons, both count as in progress.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULES = path.join(__dirname, "..", "ui", "suite", "learn");
const TICK = 10;

let passed = 0;
let failed = 0;

function assertTrue(cond, label) {
  if (cond) {
    passed += 1;
  } else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

function makeElement(id) {
  const classes = new Set();
  return {
    id: id,
    textContent: "",
    innerHTML: "",
    value: "",
    hidden: false,
    disabled: false,
    style: {},
    onclick: null,
    classList: {
      add: function (name) { classes.add(name); },
      remove: function (name) { classes.delete(name); },
      toggle: function (name, force) {
        if (force === undefined ? !classes.has(name) : force) classes.add(name);
        else classes.delete(name);
      },
      contains: function (name) { return classes.has(name); },
    },
    setAttribute: function () {},
    removeAttribute: function () {},
    getAttribute: function () { return null; },
    focus: function () {},
    appendChild: function () {},
  };
}

function boot(options) {
  const config = options || {};
  const ids = {};
  const calls = [];
  let enrolled = config.enrolled === true;
  let deleteFails = false;
  let confirmAnswer = config.confirmAnswer !== false;
  let confirmCalls = 0;

  const document = {
    body: { appendChild: function () {} },
    getElementById: function (id) {
      if (!ids[id]) ids[id] = makeElement(id);
      return ids[id];
    },
    querySelectorAll: function () { return []; },
    querySelector: function () { return null; },
    createElement: function () { return makeElement("created"); },
  };

  // The UAT courses genuinely had no lessons; enrollment alone must surface.
  function course() {
    return {
      id: "course-uat",
      title: "Course Without Lessons",
      description: "Seeded by the UAT",
      difficulty: "beginner",
      duration_minutes: 30,
      duration: "30 min",
      enrolled_count: enrolled ? 1 : 0,
      enrolled: enrolled,
      enrollment_id: enrolled ? "enrollment-uat" : null,
      completed: false,
      progress: 0,
      lesson_count: 0,
      lessons_completed: 0,
      current_lesson_id: null,
      current_lesson_order: null,
      lessons: [],
    };
  }

  function progress() {
    return {
      user_id: "user-uat",
      hours_learned: 0,
      courses_completed: 0,
      courses_in_progress: enrolled ? 1 : 0,
      courses_total: 1,
      streak: 0,
      longest_streak: 0,
      avg_session: 0,
      badges: [],
    };
  }

  function response(data, status, ok) {
    return {
      ok: ok !== false,
      status: status || 200,
      text: async function () {
        return data === null ? "" : JSON.stringify(data);
      },
    };
  }

  async function fetchStub(input, init) {
    const url = String(input);
    const method = (init && init.method) || "GET";
    calls.push({ url: url, method: method });
    if (url.endsWith("/api/learn/courses")) return response([course()]);
    if (url.endsWith("/api/learn/certifications")) return response([]);
    if (url.endsWith("/api/learn/progress")) return response(progress());
    if (url.endsWith("/enroll") && method === "POST") {
      enrolled = true;
      return response({ id: "enrollment-uat", progress_percent: 0 });
    }
    if (url.endsWith("/enroll") && method === "DELETE") {
      if (deleteFails) return response(null, 500, false);
      enrolled = false;
      // The real endpoint answers 204 with no body: success must not be read
      // as the null that a failed request returns.
      return response(null, 204);
    }
    return response(null);
  }

  const sandbox = {
    document: document,
    GBSession: { fetch: fetchStub },
    GBIcons: { names: [], html: function () { return ""; } },
    GBModal: {
      confirm: function () {
        confirmCalls += 1;
        return Promise.resolve(confirmAnswer);
      },
    },
    gbT: function (key, fallback, params) {
      const text = String(fallback == null ? key : fallback);
      return text.replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
        return params && Object.prototype.hasOwnProperty.call(params, name)
          ? String(params[name])
          : token;
      });
    },
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    console: console,
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);

  ["learn-creator.js", "learn-enroll.js", "learn-app.js"].forEach(function (file) {
    vm.runInContext(fs.readFileSync(path.join(MODULES, file), "utf8"), sandbox, {
      filename: file,
    });
  });

  return {
    ids: ids,
    calls: calls,
    window: sandbox,
    confirmCount: function () { return confirmCalls; },
    setDeleteFails: function (value) { deleteFails = value === true; },
    setConfirmAnswer: function (value) { confirmAnswer = value !== false; },
  };
}

function settle() {
  return new Promise(function (resolve) { setTimeout(resolve, TICK); });
}

(async function run() {
  const app = boot();
  await settle();

  const ids = app.ids;
  const api = app.window._learnApp;
  assertTrue(Boolean(api), "Learn console API not exposed");
  if (!api) return finish();

  // Before enrolling the card offers the start action, not an enrolled badge.
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf("Start Course") >= 0, "unenrolled card must offer Start Course");
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf(">Enrolled<") < 0, "card must not claim enrollment before the POST");

  // Leaving a course the learner never joined must not touch the API.
  const beforeNoop = app.calls.length;
  const noop = await api.unenrollCourse("course-uat");
  await settle();
  assertTrue(noop === null, "unenroll must be a no-op when not enrolled");
  assertTrue(!app.calls.slice(beforeNoop).some(function (call) {
    return call.method === "DELETE";
  }), "a card that is not enrolled must not send DELETE");
  assertTrue(app.confirmCount() === 0, "no confirmation when there is nothing to leave");

  api.previewCourse("course-uat");
  assertTrue(ids["la-enroll-btn"].textContent === "Enroll", "preview must offer Enroll");

  const before = app.calls.length;
  await api.enrollCourse();
  await settle();

  const during = app.calls.slice(before);
  assertTrue(during.some(function (call) {
    return call.method === "POST" && call.url.indexOf("/api/learn/courses/course-uat/enroll") >= 0;
  }), "enroll must POST to the RESTful route");

  const afterEnroll = during.slice(during.findIndex(function (call) {
    return call.url.indexOf("/enroll") >= 0;
  }) + 1);
  assertTrue(afterEnroll.some(function (call) {
    return call.method === "GET" && call.url === "/api/learn/courses";
  }), "successful enroll must re-read the catalog (card state)");
  assertTrue(afterEnroll.some(function (call) {
    return call.method === "GET" && call.url === "/api/learn/progress";
  }), "successful enroll must re-read progress (counters)");

  // The refreshed read model is what the learner sees.
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf(">Enrolled<") >= 0, "card must show Enrolled after the refresh");
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf("1 enrolled") >= 0, "card must show the new enrolled_count");
  assertTrue(ids["la-stats-list"].innerHTML.indexOf("Courses In Progress") >= 0, "progress tab must list Courses In Progress");
  assertTrue(/learn-app-stat-row-value">1</.test(ids["la-stats-list"].innerHTML), "progress tab must show 1 course in progress");
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf("Continue") >= 0, "card action must switch to Continue");
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf(">Unenroll<") >= 0, "enrolled card must offer Unenroll");

  // Leaving: DELETE the RESTful enrollment route, then re-read both read models.
  const beforeLeave = app.calls.length;
  const left = await api.unenrollCourse("course-uat");
  await settle();
  assertTrue(Boolean(left), "unenroll must resolve to the course on 204");
  const duringLeave = app.calls.slice(beforeLeave);
  const deleteAt = duringLeave.findIndex(function (call) {
    return call.method === "DELETE" && call.url === "/api/learn/courses/course-uat/enroll";
  });
  assertTrue(deleteAt >= 0, "unenroll must DELETE /api/learn/courses/course-uat/enroll");
  const afterLeave = duringLeave.slice(deleteAt + 1);
  assertTrue(afterLeave.some(function (call) {
    return call.method === "GET" && call.url === "/api/learn/courses";
  }), "successful unenroll must re-read the catalog (card state)");
  assertTrue(afterLeave.some(function (call) {
    return call.method === "GET" && call.url === "/api/learn/progress";
  }), "successful unenroll must re-read progress (counters)");
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf(">Enrolled<") < 0, "card must stop showing Enrolled after leaving");
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf("Start Course") >= 0, "card action must return to Start Course");
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf(">Unenroll<") < 0, "unenrolled card must not offer Unenroll");
  assertTrue(/learn-app-stat-row-value">0</.test(ids["la-stats-list"].innerHTML), "progress tab must drop back to 0 in progress");

  // A rejected DELETE keeps the enrollment and must not announce success.
  api.previewCourse("course-uat");
  await api.enrollCourse();
  await settle();
  app.setDeleteFails(true);
  const beforeFail = app.calls.length;
  const failedLeave = await api.unenrollCourse("course-uat");
  await settle();
  assertTrue(failedLeave === null, "failed unenroll must not report a removed enrollment");
  const duringFail = app.calls.slice(beforeFail);
  const failedDelete = duringFail.findIndex(function (call) {
    return call.method === "DELETE" && call.url === "/api/learn/courses/course-uat/enroll";
  });
  assertTrue(failedDelete >= 0, "failed unenroll must still send the DELETE");
  const afterFail = duringFail.slice(failedDelete + 1);
  assertTrue(!afterFail.some(function (call) {
    return call.method === "GET" && (call.url === "/api/learn/courses" || call.url === "/api/learn/progress");
  }), "a failed unenroll must not refresh as if it succeeded");
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf(">Enrolled<") >= 0, "failed unenroll must keep the card Enrolled");
  assertTrue(ids["la-courses-grid"].innerHTML.indexOf("1 enrolled") >= 0, "failed unenroll must keep the enrolled count");
  assertTrue(/learn-app-stat-row-value">1</.test(ids["la-stats-list"].innerHTML), "failed unenroll must keep 1 course in progress");
  assertTrue(ids["la-preview-status"].textContent.indexOf("could not be left") >= 0, "failed unenroll must show the failure");

  finish();
})().catch(function (error) {
  console.error("FAIL learn enroll refresh:", error && error.message ? error.message : error);
  process.exit(1);
});

function finish() {
  if (failed > 0) {
    console.error("FAIL learn enroll refresh: " + failed + " of " + (passed + failed) + " checks failed");
    process.exit(1);
  }
  console.log("PASS learn enroll refresh: " + passed + " checks (enroll/unenroll DELETE + catalog + progress re-read)");
}
