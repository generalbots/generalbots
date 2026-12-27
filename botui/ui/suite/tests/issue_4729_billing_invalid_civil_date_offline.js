const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/billing/billing-dates.js', 'utf8');
const context = { window: {}, Date, Intl };
vm.runInNewContext(source, context);
const dates = context.window.GBBillingDates;

assert.equal(dates.addDays('2024-02-29', 1), '2024-03-01');
assert.equal(dates.addDays('2023-02-29', 1), '');
assert.equal(dates.addDays('2024-02-31', 1), '');
assert.equal(dates.addDays('2024-04-31', 1), '');
assert.equal(dates.addDays('2024-12-31', 1), '2025-01-01');
console.log('issue 4729 billing civil-date validation offline: PASS');
