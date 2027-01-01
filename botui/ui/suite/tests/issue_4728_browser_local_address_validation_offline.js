const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/browser/browser-core.js', 'utf8');
const start = source.indexOf('        function isUrl(str) {');
const end = source.indexOf('\n\n        function sanitizeHtml', start);
assert.ok(start >= 0 && end > start, 'browser URL classifier remains isolated');
const context = {};
vm.runInNewContext(source.slice(start, end) + '\nthis.isUrl = isUrl;', context);

for (const value of ['https://example.test', '/suite/default', 'localhost', 'localhost:3000/path', '127.0.0.1:3080', 'example.test']) {
  assert.equal(context.isUrl(value), true, value + ' is recognized as an address');
}
for (const value of ['localhost.attacker.test', '999.1.1.1', '256.0.0.1:8080', 'not a url']) {
  assert.equal(context.isUrl(value), false, value + ' stays a search query');
}
console.log('issue 4728 browser local address validation offline: PASS');
