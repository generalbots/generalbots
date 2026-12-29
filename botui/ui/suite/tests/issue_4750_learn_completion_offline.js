"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const read = file => fs.readFileSync(path.join(__dirname, "../learn", file), "utf8");

async function run() {
  const nodes = {};
  const document = {
    addEventListener() {},
    getElementById(id) { return nodes[id] ??= { style: {}, classList: { toggle() {} } }; },
  };
  const window = {};
  const context = vm.createContext({ window, document });
  for (const [, file] of read("learn-app.html").matchAll(/src="\/suite\/learn\/([^"?]+)\?v=/g)) {
    if (file === "learn-app.js") break;
    vm.runInContext(read(file), context);
  }
  const course = {
    id: "sample", enrolled: true, enrollment_id: "enroll/1",
    lessons: [{ id: "one" }, { id: "two" }],
  };
  let refreshes = 0;
  const calls = [];
  let response = null;
  let invalidProgress = false;
  const app = window.GBLearnEnroll.init({
    getCourses: () => [course],
    showModal(id) { document.getElementById(id).style.display = "flex"; },
    loadCertifications() { refreshes++; },
    async post(url, options) {
      calls.push([options.method, url]);
      if (options.method === "POST") return response;
      if (invalidProgress) return { progress: { percent: 100, lessons: [] } };
      const { lesson_id, completed } = JSON.parse(options.body);
      const lessons = course.lessons.map(item => ({
        ...item, completed: item.completed || (item.id === lesson_id && completed),
      }));
      const done = lessons.filter(item => item.completed).length;
      return { progress: { lessons, lesson_count: lessons.length, lessons_completed: done, percent: done * 100 / lessons.length } };
    },
  });
  app.previewCourse(course.id);
  await app.openLesson("one");
  await app.markLessonComplete();
  await app.openLesson("two");
  assert.equal(calls.filter(([method]) => method === "POST").length, 0);
  await Promise.all([app.markLessonComplete(), app.markLessonComplete()]);
  assert.deepEqual(calls.slice(3), [
    ["PUT", "/api/learn/progress/enroll%2F1"],
    ["POST", "/api/learn/complete/enroll%2F1"],
  ]);
  assert.equal(course.progress, 100);
  assert.equal(refreshes, 0);
  const retry = nodes["la-enroll-btn"];
  assert.equal(retry.hidden, false);
  assert.match(retry.textContent, /Try again/);
  response = { certificate: {} };
  await retry.onclick();
  assert.equal(refreshes, 0);
  response = { certificate: { id: "issued", course_id: course.id } };
  await Promise.all([retry.onclick(), retry.onclick()]);
  assert.equal(refreshes, 1);
  assert.equal(retry.hidden, true);
  assert.equal(calls.filter(([method]) => method === "PUT").length, 4);
  await app.openLesson("two");
  await app.markLessonComplete();
  assert.equal(calls.filter(([method]) => method === "POST").length, 3);
  course.enrollment_id = "next";
  course.lessons = [{ id: "final" }];
  course.progress = 0;
  course.completed = false;
  app.previewCourse(course.id);
  await app.openLesson("final");
  invalidProgress = true;
  await app.markLessonComplete();
  assert.equal(course.progress, 0);
  assert.equal(calls.at(-1)[0], "PUT");
  invalidProgress = false;
  await app.markLessonComplete();
  assert.deepEqual(calls.at(-1), ["POST", "/api/learn/complete/next"]);
  assert.equal(refreshes, 2);
  assert.equal(retry.hidden, true);
  console.log("issue 4750 Learn course completion and retry: PASS");
}
run().catch(error => { console.error(error); process.exitCode = 1; });
