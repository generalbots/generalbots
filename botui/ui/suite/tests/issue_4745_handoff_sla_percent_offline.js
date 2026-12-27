const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/handoff/modules/03_sla_transcripts.js', 'utf8');
const app = {
  t: (_key, fallback) => fallback,
  esc: (value) => String(value == null ? '' : value).replace(/[&<>"']/g, (char) => ({
    '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
  })[char]),
};
vm.runInNewContext(source, {
  window: { HandoffApp: app },
  document: { addEventListener() {} },
});

assert.match(app._slaCard('First response', 97, 95, 'Target 95%'), /97%/);
assert.match(app._slaCard('First response', '97.5', 95, 'Target 95%'), /97\.5%/);
for (const invalid of [null, '', NaN, Infinity, -1, 101, '<img src=x onerror=alert(1)>']) {
  const card = app._slaCard('First response', invalid, 95, 'Target 95%');
  assert.match(card, /No resolved conversations yet/);
  assert.ok(!card.includes('<img'));
  assert.ok(!card.includes('NaN%'));
}
console.log('issue 4745 handoff SLA percentage validation offline: PASS');
