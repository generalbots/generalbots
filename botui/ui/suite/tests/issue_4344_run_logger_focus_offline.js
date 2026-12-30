const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/chat/modules/41_consent_cards_vibe.js', 'utf8');
const timers = [];
let dockMounted = false;
let focusedRun = '';
let opened = 0;
const document = {
  readyState: 'loading',
  addEventListener() {},
  getElementById(id) { return id === 'vibeRunDock' && dockMounted ? {} : null; },
  dispatchEvent() { throw new Error('fallback event should not be needed after dock mounts'); }
};
const window = {
  GBConsentUi: {},
  VibeWindows: { openRunDock() { opened += 1; } },
  VibeRun: { focus(runId) {
    assert.equal(dockMounted, true, 'the dock is mounted before focusing a run');
    focusedRun = runId;
  } }
};
vm.runInNewContext(source, {
  window,
  document,
  CustomEvent: function CustomEvent() {},
  setTimeout(callback) { timers.push(callback); },
  console
});

window.GBConsentVibe.openRunLogger('run-new');
assert.equal(opened, 1);
assert.equal(focusedRun, '', 'opening the dock does not focus against the stale view');
assert.equal(timers.length, 1, 'focus waits for the asynchronously loaded dock');
timers.shift()();
assert.equal(focusedRun, '');
dockMounted = true;
timers.shift()();
assert.equal(focusedRun, 'run-new', 'the requested run is focused once the dock mounts');

dockMounted = false;
window.GBConsentVibe.openRunLogger('run-pending');
dockMounted = true;
window.GBConsentVibe.openRunLogger('run-latest');
timers.shift()();
assert.equal(focusedRun, 'run-latest', 'an older timer cannot replace the most recent request');

console.log('issue 4344 Chat Run Logger focus offline: PASS');
