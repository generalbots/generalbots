const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/memory/memory-state.js', 'utf8');
const start = source.indexOf('function memDateInFilter(item, filter) {');
const end = source.indexOf('\n\nfunction memStoredSelection()', start);
assert.ok(start >= 0 && end > start, 'memory date filter remains isolated');
const RealDate = Date;
class FixedDate extends RealDate {
  constructor(...args) {
    super(...(args.length ? args : ['2025-03-10T12:00:00Z']));
  }
}
const context = { Date: FixedDate, Number };
vm.runInNewContext(source.slice(start, end) + '\nthis.memDateInFilter = memDateInFilter;', context);

const filter = context.memDateInFilter;
assert.equal(filter({ updated_at: '2025-03-10T11:00:00Z' }, 'today'), true);
assert.equal(filter({ updated_at: '2025-03-11T09:00:00Z' }, 'today'), false);
assert.equal(filter({ updated_at: '2025-03-09T12:00:00Z' }, '7d'), true);
assert.equal(filter({ updated_at: '2025-03-03T12:00:00Z' }, '7d'), true);
assert.equal(filter({ updated_at: '2025-03-02T12:00:00Z' }, '7d'), false);
assert.equal(filter({ updated_at: '2025-03-11T12:00:00Z' }, '30d'), false);
assert.equal(filter({ updated_at: 'invalid date' }, '30d'), false);
console.log('issue 4753 memory past-date filter offline: PASS');
