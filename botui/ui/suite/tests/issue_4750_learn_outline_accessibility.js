#!/usr/bin/env node
"use strict";
/* #4750 — course outline items retain native button semantics inside list items. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const modal = { style: { display: "none" } };
let previewOptions = null;
const window = {
  GBLearnPreview: {
    render(_course, options) { previewOptions = options; }
  }
};
const document = {
  addEventListener() {},
  getElementById(id) { return id === "la-preview-modal" ? modal : null; }
};

vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../learn/learn-enroll.js"), "utf8"), {
  window,
  document
});

const course = {
  id: "course-1",
  title: "Accessible course",
  lessons: [{ id: "lesson-1", lesson_order: 1, title: "First lesson", duration_minutes: 5 }]
};
const app = window.GBLearnEnroll.init({
  getCourses: () => [course],
  showModal() { modal.style.display = "flex"; },
  t: (_key, fallback) => fallback
});
app.previewCourse(course.id);

const outline = previewOptions.outlineHtml(course);
assert.match(outline, /<div class="learn-app-outline" role="list">/);
assert.match(outline, /<div role="listitem"><button type="button" class="learn-app-outline-item"/);
assert.doesNotMatch(outline, /<button[^>]*role="listitem"/);
assert.match(outline, /aria-current="false"/);
console.log("issue 4750 Learn outline button semantics: PASS");
