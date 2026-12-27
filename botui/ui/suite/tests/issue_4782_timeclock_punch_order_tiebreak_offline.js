const assert = require('node:assert/strict');
const fs = require('node:fs');

const source = fs.readFileSync('botserver/crates/bottimeclock/src/reconcile.rs', 'utf8');
assert.match(source, /ORDER BY ts ASC, id ASC/,
  'workday event history must break equal timestamp ties deterministically');
assert.match(source, /ORDER BY ts DESC, id DESC LIMIT 1/,
  'last-punch lookup must use the same deterministic tie-break');

console.log('issue 4782 Timeclock punch ordering tie-break offline: PASS');
