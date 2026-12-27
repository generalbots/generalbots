const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/handoff/modules/02_queue_agents.js', 'utf8');
const start = source.indexOf('function waitSeconds(value) {');
const end = source.indexOf('\n\nObject.assign(app,', start);
assert.ok(start >= 0 && end > start, 'queue wait normalizer remains isolated');

const context = { Number };
vm.runInNewContext(source.slice(start, end) + '\nthis.waitSeconds = waitSeconds;', context);
assert.equal(context.waitSeconds(12), 12);
assert.equal(context.waitSeconds('12'), 12);
assert.equal(context.waitSeconds('bad'), 0);
assert.equal(context.waitSeconds(-1), 0);
assert.equal(context.waitSeconds(null), 0);

console.log('issue 4745 Handoff queue wait numeric values offline: PASS');
