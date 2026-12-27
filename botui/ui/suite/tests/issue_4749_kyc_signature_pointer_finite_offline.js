const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/kyc/kyc-signature-pad.js', 'utf8');
const clampStart = source.indexOf('    function clamp(value) {');
const cloneStart = source.indexOf('\n\n    function clone(', clampStart);
const pointStart = source.indexOf('    function pointFromEvent(event) {');
const finishStart = source.indexOf('\n\n    function finishStroke()', pointStart);
assert.ok(clampStart >= 0 && cloneStart > clampStart && pointStart > cloneStart && finishStart > pointStart,
  'signature coordinate helpers remain isolated');
const canvas = { getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 100 }) };
const context = { canvas, Number };
vm.runInNewContext(
  source.slice(clampStart, cloneStart) + '\n' + source.slice(pointStart, finishStart) +
    '\nthis.pointFromEvent = pointFromEvent;',
  context
);

assert.deepEqual(JSON.parse(JSON.stringify(context.pointFromEvent({ clientX: NaN, clientY: 10 }))), { x: 0.5, y: 0.1 });
assert.deepEqual(JSON.parse(JSON.stringify(context.pointFromEvent({ clientX: Infinity, clientY: -Infinity }))), { x: 0.5, y: 0.5 });
assert.deepEqual(JSON.parse(JSON.stringify(context.pointFromEvent({ clientX: 100, clientY: 0 }))), { x: 0.995, y: 0.005 });
console.log('issue 4749 KYC signature finite pointer coordinates offline: PASS');
