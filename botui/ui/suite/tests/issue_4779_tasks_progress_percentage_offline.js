const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/tasks/tasks-progress.js', 'utf8');
const start = source.indexOf('function taskProgressPercent(currentStep, totalSteps) {');
const end = source.indexOf('\n\nfunction updateProgressUI', start);
assert.ok(start >= 0 && end > start, 'task progress percentage helper remains isolated');

const context = { Number, Math };
vm.runInNewContext(source.slice(start, end) + '\nthis.taskProgressPercent = taskProgressPercent;', context);
assert.equal(context.taskProgressPercent(2, 4), 50);
assert.equal(context.taskProgressPercent(6, 4), 100);
assert.equal(context.taskProgressPercent(-1, 4), null);
assert.equal(context.taskProgressPercent(1, 0), null);
assert.equal(context.taskProgressPercent('bad', 4), null);
assert.equal(context.taskProgressPercent(Infinity, 4), null);

console.log('issue 4779 Tasks progress percentage offline: PASS');
