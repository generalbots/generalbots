const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/lists/modules/09_membership_import.js', 'utf8');
const membership = {};
const context = {
  window: { GBListMembership: membership },
  document: {},
};
vm.runInNewContext(source, context);

const rows = membership.parseCsv(
  '\uFEFFname,email\r\n"Lovelace, Ada",ada@example.test\r\n"Grace ""Amazing"" Hopper",grace@example.test\r\n'
);
assert.deepEqual(JSON.parse(JSON.stringify(rows)), [
  { name: 'Lovelace, Ada', email: 'ada@example.test', line: 2 },
  { name: 'Grace "Amazing" Hopper', email: 'grace@example.test', line: 3 },
]);
const multiline = membership.parseCsv(
  '\nName,Email\r\n"One, ""Two""\r\nThree",A@example.test\r\n\r\nFour,b@example.test\nBad,"c@example.test'
);
assert.deepEqual(JSON.parse(JSON.stringify(multiline)), [
  { name: 'One, "Two"\nThree', email: 'a@example.test', line: 3 },
  { name: 'Four', email: 'b@example.test', line: 6 },
  { name: 'Bad', email: '', line: 7 },
]);
console.log('issue 4751 lists quoted CSV import offline: PASS');
