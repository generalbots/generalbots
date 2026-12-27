const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/hr/modules/08_timeline.js', 'utf8');
const start = source.indexOf('const DATE_PREFIX =');
const end = source.indexOf('\n\nfunction isoDate', start);
assert.ok(start >= 0 && end > start, 'timeline date parser remains isolated');
const context = { Date, Number };
vm.runInNewContext(source.slice(start, end) + '\nthis.parseDate = parseDate;', context);

const parseDate = context.parseDate;
assert.equal(parseDate('2024-02-29').getDate(), 29);
assert.equal(parseDate('2024-02-29T12:00:00Z').getMonth(), 1);
assert.equal(parseDate('2023-02-29'), null);
assert.equal(parseDate('2024-02-31'), null);
assert.equal(parseDate('2024-13-01'), null);
assert.equal(parseDate('2024-04-31T00:00:00Z'), null);
console.log('issue 4747 HR timeline date validation offline: PASS');
