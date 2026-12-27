const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/kyc/kyc-review-model.js', 'utf8');
const window = {};
vm.runInNewContext(source, { window, Date, Number, String, Array, Object });
const model = window.GBKycReviewModel;

for (const status of ['approved', 'APPROVED', 'Rejected', 'EXPIRED']) {
  assert.equal(model.isTerminal({ status }), true, `${status} is terminal`);
}
for (const status of ['pending', 'PENDING', '', null]) {
  assert.equal(model.isTerminal({ status }), false, `${status} is not terminal`);
}
assert.equal(model.checksFor({ id: 'case-1', status: 'REJECTED' }, false)
  .find((step) => step.key === 'decision').state, 'verified');

console.log('issue 4749 KYC terminal status casing offline: PASS');
