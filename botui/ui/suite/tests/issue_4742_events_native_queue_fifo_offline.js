const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/events/01_contract.js', 'utf8');
const window = {};
vm.runInNewContext(source, { window, Date, String, Object, Map, Array });
const queue = new window.GBEvents.contract.NativeQueue();
queue.queue = [
  { id: 'a1', bot_id: 'alice' },
  { id: 'b1', bot_id: 'bob' },
  { id: 'a2', bot_id: 'alice' },
];

assert.deepEqual(Array.from(queue.drain('alice'), (item) => item.id), ['a1', 'a2']);
assert.deepEqual(Array.from(queue.queue, (item) => item.id), ['b1']);
assert.equal(queue.pending(), 1);

console.log('issue 4742 Events native queue FIFO offline: PASS');
