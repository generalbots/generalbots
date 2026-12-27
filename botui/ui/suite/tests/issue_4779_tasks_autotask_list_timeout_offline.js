const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/tasks/tasks-autotask-api.js', 'utf8');
let timeoutCallback;
const list = {
  isConnected: true,
  innerHTML: '<span>Loading…</span>',
  querySelectorAll: () => [],
};
const window = {
  setTimeout(callback, delay) {
    assert.equal(delay, 15000);
    timeoutCallback = callback;
    return 1;
  },
  clearTimeout() {},
};
const document = {
  readyState: 'complete',
  getElementById: (id) => id === 'autotask-items-list' ? list : null,
  addEventListener() {},
};

vm.runInNewContext(source, {
  window,
  document,
  fetch: () => new Promise(() => {}),
  Promise,
  Error,
  encodeURIComponent,
  setTimeout: window.setTimeout,
  clearTimeout: window.clearTimeout,
});

assert.equal(typeof timeoutCallback, 'function', 'the list request timeout is scheduled');
timeoutCallback();
Promise.resolve().then(() => Promise.resolve()).then(() => {
  assert.match(list.innerHTML, /Could not load AutoTask items/);
  console.log('issue 4779 Tasks AutoTask list timeout offline: PASS');
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
