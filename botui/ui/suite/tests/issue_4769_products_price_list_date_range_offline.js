const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/products/products-compare.js', 'utf8');
const start = source.indexOf('    function validDateOnly(value) {');
const end = source.indexOf('\n\n    function sameCurrency', start);
assert.ok(start >= 0 && end > start, 'price-list date helpers remain isolated');
const context = {};
vm.runInNewContext(source.slice(start, end) + '\nthis.dateInRange = dateInRange;', context);

const inRange = context.dateInRange;
assert.equal(inRange({ valid_from: '2024-02-29', valid_until: '2024-03-31' }, '2024-02-29'), true);
assert.equal(inRange({ valid_from: '2023-02-29' }, '2023-03-01'), false);
assert.equal(inRange({ valid_until: '2024-04-31' }, '2024-04-30'), false);
assert.equal(inRange({ valid_from: '2024-01-01', valid_until: '2024-12-31' }, '2024-06-01'), true);
assert.equal(inRange({}, '2024-02-31'), false);
assert.equal(inRange({}, '2024-02-29T00:00:00Z'), false);
console.log('issue 4769 products price-list date validation offline: PASS');
