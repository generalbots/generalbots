const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/monitoring/live-drilldown.js', 'utf8');
const start = source.indexOf('    function formatAverage(value) {');
const end = source.indexOf('\n    function tileIdOf(', start);
assert.ok(start >= 0 && end > start, 'drill-down average formatter remains isolated');
const context = { Number };
vm.runInNewContext(source.slice(start, end) + '\nthis.formatAverage = formatAverage;', context);

assert.equal(context.formatAverage(12.34), '12.3');
assert.equal(context.formatAverage('8'), '8.0');
for (const value of [null, undefined, '', 'bad', NaN, Infinity]) {
  assert.equal(context.formatAverage(value), '—');
}

console.log('issue 4756 Monitoring invalid drilldown average offline: PASS');
