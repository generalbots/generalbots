"use strict";
const assert = require("node:assert/strict");
const h = require("./shared_ui_harness");
const flush = () => new Promise(resolve => setImmediate(resolve));
const html = h.src("learn/learn-app.html");
const course = { id: "c/1", title: "Safe data", enrolled: true, enrollment_id: "e/1", progress: 100, completed: false };
const path = { id: "path", name: "<Training>", completed: false, next_course_id: course.id, courses: [
  { course_id: course.id, course_order: 2, is_required: true, completed: false, title: course.title },
  { course_id: "opt", course_order: 1, is_required: false, completed: false, title: "Optional" }
] };
const questions = ["true_false", "multiple_choice"].map((question_type, i) => ({
  question_type, id: i ? "__proto__" : "q1", text: "<Q" + i + ">", points: 1,
  options: [{ text: "<a>" }, { text: "b" }]
}));
const quiz = { id: "q/1", title: "<Quiz>", course_id: course.id, passing_score: 70, attempts: 0,
  passed: false, max_attempts: 2, time_limit_minutes: null, expires_at: null, last_attempt: null, questions };
const grade = { quiz_id: quiz.id, attempt_number: 1, score: 2, max_score: 2, percentage: 100, passed: true };
const list = "/api/learn/courses/c%2F1/quizzes";
const start = "/api/learn/quizzes/q%2F1/start";
const submit = "/api/learn/quizzes/q%2F1/attempts";
const paths = "/api/learn/paths";
const progress = "/api/learn/progress";
function all(el, tag) {
  return [...(el.tagName === tag ? [el] : []), ...el.children.flatMap(child => all(child, tag))];
}
const button = (host, name) => all(host, "BUTTON").find(item => item.textContent === name);
function answer(form) {
  const inputs = all(form, "INPUT");
  assert.deepEqual(inputs.map(input => input.type), ["radio", "radio", "checkbox", "checkbox"]);
  for (const i of [0, 2, 3]) inputs[i].checked = true;
  return form._listeners.submit[0]({ preventDefault() {} });
}

async function boot() {
  const doc = h.makeDocument();
  const sandbox = h.makeSandbox(doc);
  const replies = {
    "/api/learn/courses": [course], "/api/learn/certifications": [],
    [progress]: { hours_learned: 1, courses_completed: 0, courses_in_progress: 1, badges: [] },
    [list]: [quiz], [start]: quiz, [submit]: grade, [paths]: [path],
    "/api/learn/complete/e%2F1": { certificate: { id: "cert", course_id: course.id } }
  };
  const calls = [];
  sandbox.raw.GBSession = { async fetch(url, options = {}) {
    calls.push({ url, ...options });
    const data = await replies[url];
    return { ok: typeof data !== "number", status: typeof data === "number" ? data : 200,
      text: async () => JSON.stringify(data) };
  } };
  sandbox.raw.gbStates = {
    skeleton(host) { host.textContent = "loading"; },
    empty(host, spec) { host.textContent = spec.titleKey; },
    error(host, spec) { host.textContent = spec.errorDescKey || "error"; host.retry = spec.retry; }
  };
  for (const [, tag, id] of html.matchAll(/<(\w+)\b[^>]*\bid="(la-[^"]+)"/g)) {
    const el = doc.createElement(tag);
    el.id = id;
    doc.body.appendChild(el);
  }
  for (const [, file] of html.matchAll(/src="\/suite\/learn\/([^"?]+)\?v=/g)) h.load("learn/" + file, sandbox);
  await flush();
  const app = sandbox.raw._learnApp;
  const body = doc.getElementById("la-preview-body");
  const open = async () => {
    body.textContent = "";
    app.previewCourse(course.id);
    await flush();
    return body.children[0];
  };
  return { doc, app, calls, replies, open };
}

h.test("registered Learn markup loads the modules, path steps open the selected course", async () => {
  assert.match(h.src("js/window-manager/01_registry.js"), /id: "learn".*hxGet: "\/suite\/learn\/learn-app.html"/);
  assert.match(html, /data-tab="paths".*switchTab\('paths',this\)/);
  assert.match(html, /href="\/suite\/learn\/learn-activities.css/);
  assert.ok(html.indexOf('id="la-paths"') < html.indexOf("/learn/learn-app.js"));
  const { doc, app, calls, replies } = await boot();
  const host = doc.getElementById("la-paths");
  app.switchTab("paths");
  await flush();
  assert.equal(calls.at(-1).url, paths);
  assert.equal(all(host, "H3")[0].textContent, "<Training>");
  const [optional, required] = all(host, "LI");
  assert.equal(optional.children[0].disabled, true);
  assert.equal(required.getAttribute("aria-current"), "step");
  assert.equal(all(host, "PROGRESS")[0].max, 1);
  required.children[0].click();
  await flush();
  assert.equal(calls.at(-1).url, list);
  assert.ok(calls.every(call => !call.method));
  replies[paths] = 403;
  app.switchTab("paths");
  await flush();
  assert.equal(host.textContent, "error-permission-denied");
  replies[paths] = [{ ...path, courses: [null] }];
  await host.retry();
  assert.equal(host.textContent, "error");
  replies[paths] = [];
  await host.retry();
  assert.equal(host.textContent, "gb-state-empty-title");
});

h.test("quiz start, submission, earned badge refresh and certificate follow the server contract", async () => {
  const { doc, calls, replies, open } = await boot();
  assert.match(doc.getElementById("la-courses-grid").innerHTML, />Quiz<\/button>/);
  assert.doesNotMatch(doc.getElementById("la-courses-grid").innerHTML, />Completed</);
  assert.equal(doc.getElementById("la-continue-meta").textContent, "Quiz");
  const host = await open();
  const run = button(host, "Start");
  run.click();
  run.click();
  await flush();
  assert.deepEqual(calls.filter(call => call.method), [{ url: start, method: "POST" }]);
  const form = all(host, "FORM")[0];
  assert.equal(all(form, "LEGEND")[0].textContent, "1. <Q0>");
  replies[submit] = 403;
  await answer(form);
  assert.match(all(form, "P")[0].textContent, /permission/);
  assert.ok(all(form, "INPUT")[0].checked);
  replies[submit] = grade;
  doc.getElementById("la-preview-status").textContent = "Pass the course quizzes before requesting a certificate.";
  replies[progress].badges.push({ name: "Perfect", date: "2026-06-01" });
  await answer(form);
  await flush();
  const request = calls.filter(call => call.url === submit).at(-1);
  assert.equal(request.method, "POST");
  assert.equal(request.headers["Content-Type"], "application/json");
  assert.deepEqual(JSON.parse(request.body), { answers: { q1: [0], ["__proto__"]: [0, 1] } });
  assert.equal(doc.getElementById("la-stat-badges").textContent, "1");
  assert.ok(all(host, "P").some(el => /Passed.*2\/2/.test(el.textContent)));
  assert.equal(all(host, "FORM").length, 0);
  assert.equal(doc.getElementById("la-preview-status").textContent, "");
  await button(host, "Request certificate").onclick();
  assert.ok(calls.some(call => call.url === "/api/learn/complete/e%2F1" && call.method === "POST"));
  replies[list] = [{ ...quiz, attempts: 1, passed: true, last_attempt: grade }];
  assert.equal(button(await open(), "Start"), undefined);
});

h.test("timed attempts resume at the cap, grade failures lock and bad payloads stay unavailable", async () => {
  const { calls, replies, open } = await boot();
  const timed = { ...quiz, time_limit_minutes: 2, max_attempts: 1, questions: [] };
  replies[list] = [timed];
  const host = await open();
  assert.equal(all(host, "FORM").length, 0);
  const active = { ...timed, attempts: 1, questions, expires_at: new Date(Date.now() + 120000).toISOString() };
  replies[start] = active;
  button(host, "Start").click();
  await flush();
  assert.equal(all(host, "FORM").length, 1);
  replies[list] = [active];
  const resumed = await open();
  assert.ok(all(resumed, "P").some(el => /Submit by/.test(el.textContent)));
  assert.equal(calls.filter(call => call.url === start).length, 1);
  replies[submit] = { ...grade, score: 0, percentage: 0, passed: false };
  await answer(all(resumed, "FORM")[0]);
  assert.ok(all(resumed, "P").some(el => /Failed.*0\/2/.test(el.textContent)));
  assert.ok(all(resumed, "P").some(el => /limit reached/.test(el.textContent)));
  assert.equal(all(resumed, "BUTTON").length, 0);
  replies[list] = [{ ...quiz, questions: [null] }];
  assert.equal((await open()).textContent, "error");
  replies[list] = 401;
  assert.equal((await open()).textContent, "error-http-401");
  replies[list] = [];
  assert.match(all(await open(), "P")[0].textContent, /Nothing here/);
});
h.test("a final lesson with a pending quiz opens the outline before certification", async () => {
  const { app, calls, replies, doc } = await boot();
  const lesson = { id: "final", title: "Final", lesson_order: 1, completed: false };
  replies["/api/learn/courses"] = [{ ...course, progress: 0, lessons: [lesson] }];
  const url = "/api/learn/progress/e%2F1";
  replies[url] = { progress: { percent: 0, lessons: [lesson], lesson_count: 1, lessons_completed: 0 } };
  await app.loadCourses();
  app.previewCourse(course.id);
  await app.openLesson(lesson.id);
  replies[url] = {
    enrollment: { completed_at: null },
    progress: { percent: 100, lessons: [{ ...lesson, completed: true }], lesson_count: 1, lessons_completed: 1 }
  };
  await app.markLessonComplete();
  await flush();
  assert.equal(calls.filter(call => call.url === list).length, 2);
  assert.ok(!calls.some(call => call.url.includes("/complete/")));
  assert.match(doc.getElementById("la-preview-status").textContent, /quizzes/);
});

h.test("attempt conflicts refresh the server state and never guess a score", async () => {
  const { open, replies, calls } = await boot();
  const host = await open();
  replies[start] = 409;
  button(host, "Start").click();
  await flush();
  assert.equal(all(host, "INPUT").length, 0);
  replies[start] = quiz;
  button(host, "Refresh").click();
  await flush();
  button(host, "Start").click();
  await flush();
  const form = all(host, "FORM")[0];
  replies[submit] = { ...grade, quiz_id: "wrong" };
  await answer(form);
  assert.equal(button(host, "Request certificate"), undefined);
  assert.equal(all(form, "INPUT")[0].disabled, false);
  replies[submit] = 409;
  await answer(form);
  assert.equal(all(host, "FORM").length, 0);
  assert.ok(button(host, "Refresh"));
  assert.equal(calls.filter(call => call.url === progress).length, 1);
});

h.test("a late path error cannot replace a more recent finished path", async () => {
  const { app, replies, doc } = await boot();
  let resolve;
  replies[paths] = new Promise(done => { resolve = done; });
  app.switchTab("paths");
  replies[paths] = [{ ...path, completed: true, next_course_id: null,
    courses: path.courses.map(item => ({ ...item, completed: item.is_required })) }];
  app.switchTab("paths");
  await flush();
  resolve(500);
  await flush();
  const host = doc.getElementById("la-paths");
  assert.equal(all(host, "PROGRESS")[0].value, 1);
  assert.equal(all(host, "PROGRESS")[0].max, 1);
  assert.ok(all(host, "LI").every(step => !step.getAttribute("aria-current")));
});
h.test("a graded failure permits a retry and the server result survives reopening", async () => {
  const { open, replies } = await boot();
  const host = await open();
  button(host, "Start").click();
  await flush();
  const failed = { ...grade, passed: false, percentage: 50, score: 1 };
  replies[submit] = failed;
  await answer(all(host, "FORM")[0]);
  assert.ok(button(host, "Retry"));
  const second = { ...quiz, attempts: 1, last_attempt: failed };
  replies[list] = [second];
  const reopened = await open();
  assert.ok(all(reopened, "P").some(item => /Failed.*50%/.test(item.textContent)));
  replies[start] = second;
  button(reopened, "Retry").click();
  await flush();
  replies[submit] = { ...grade, attempt_number: 2 };
  await answer(all(reopened, "FORM")[0]);
  assert.ok(button(reopened, "Request certificate"));
  assert.equal(button(reopened, "Retry"), undefined);
});
h.finish();
