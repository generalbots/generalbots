const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/learn/learn-enroll.js', 'utf8');
const progressStart = source.indexOf('  function progressOf(course) {');
const enrolledStart = source.indexOf('\n  function isEnrolled(', progressStart);
const applyStart = source.indexOf('  function applyProgress(course, detail) {');
const continueStart = source.indexOf('\n  function renderContinue()', applyStart);
assert.ok(progressStart >= 0 && enrolledStart > progressStart && applyStart > enrolledStart && continueStart > applyStart,
  'progress normalization helpers remain isolated');

const context = { api: { upsertCourse() {} }, isFinite, Number, Math, Array };
vm.runInNewContext(source.slice(progressStart, enrolledStart) + '\n' +
  source.slice(applyStart, continueStart) + '\nthis.applyProgress = applyProgress;', context);

const course = { progress: 35, completed: false };
context.applyProgress(course, { percent: 140 });
assert.equal(course.progress, 100);
assert.equal(course.completed, true);

context.applyProgress(course, { percent: -12 });
assert.equal(course.progress, 0);
assert.equal(course.completed, false);

course.progress = 62;
course.completed = false;
context.applyProgress(course, { percent: Infinity });
assert.equal(course.progress, 62, 'invalid progress keeps the last confirmed percentage');
assert.equal(course.completed, false);

console.log('issue 4750 Learn progress detail percentage offline: PASS');
