const assert = require('node:assert/strict');
const fs = require('node:fs');

const source = fs.readFileSync('botui/ui/suite/store/store.js', 'utf8');
const uninstall = source.slice(source.indexOf('function uninstall('), source.indexOf('\n  function setPinned('));
const pin = source.slice(source.indexOf('function setPinned('), source.indexOf('\n  function openApp('));

assert.match(uninstall, /if \(!r\.ok\) throw new Error\("HTTP " \+ r\.status\)/);
assert.match(pin, /if \(!r\.ok\) throw new Error\("HTTP " \+ r\.status\)/);
assert.doesNotMatch(uninstall + pin, /status === 404 \|\| r\.status === 405/,
  'rejected removal and pin requests cannot be acknowledged as local success');

console.log('issue 4557 Store rejected actions offline: PASS');
