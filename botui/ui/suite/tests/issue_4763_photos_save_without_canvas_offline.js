const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/photos/photos-editor.js', 'utf8');
const start = source.indexOf('  function toBlobState(st, type, cb) {');
const end = source.indexOf('\n\n  function saveAsState', start);
assert.ok(start >= 0 && end > start, 'photo save blob helper remains isolated');

let canvas = null;
const context = {
  rootFor: () => ({}),
  q: (_root, id) => (id === 'peCanvas' ? canvas : null),
};
vm.runInNewContext(source.slice(start, end) + '\nthis.toBlobState = toBlobState;', context);

let called = 0;
let result = 'not-called';
context.toBlobState({ winId: 'closed-window' }, 'image/png', (blob) => { called++; result = blob; });
assert.equal(called, 1);
assert.equal(result, null);

canvas = {};
context.toBlobState({ winId: 'closed-window' }, 'image/png', (blob) => { called++; result = blob; });
assert.equal(called, 2);
assert.equal(result, null);
console.log('issue 4763 Photos save without canvas offline: PASS');
