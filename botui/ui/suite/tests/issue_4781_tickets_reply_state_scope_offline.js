const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/tickets/tickets-reply-state.js', 'utf8');
const values = new Map();
const sessionStorage = {
  getItem(key) { return values.has(key) ? values.get(key) : null; },
  setItem(key, value) { values.set(key, String(value)); },
  removeItem(key) { values.delete(key); },
};
const session = { user_id: 'alice', bot_id: 'bot-a' };
const window = {
  sessionStorage,
  __GB_SESSION__: session,
  GBSessionIsolation: { currentScope: () => 'org-a' },
};
vm.runInNewContext(source, { window, Date, Math, JSON, Object, String });
const state = window.GBTicketsReplyState;

state.saveDraft('ticket-42', 'private Alice reply', false);
const aliceAttempt = state.beginAttempt('ticket-42', { content: 'sent once', internal: false });
session.user_id = 'bob';
assert.equal(state.readDraft('ticket-42'), null);
const bobAttempt = state.beginAttempt('ticket-42', { content: 'sent once', internal: false });
assert.notEqual(bobAttempt.requestId, aliceAttempt.requestId);
state.saveDraft('ticket-42', 'private Bob reply', true);
assert.equal(state.readDraft('ticket-42').content, 'private Bob reply');

session.user_id = 'alice';
assert.equal(state.readDraft('ticket-42').content, 'private Alice reply');
assert.equal(state.beginAttempt('ticket-42', { content: 'sent once', internal: false }).requestId,
  aliceAttempt.requestId);
console.log('issue 4781 Tickets reply state account scoping offline: PASS');
