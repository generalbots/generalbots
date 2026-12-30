"use strict";
const { test } = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const code = fs.readFileSync(require.resolve("../chat/chat-ask-drafts.js"), "utf8");

function fixture() {
  const events = {}, store = new Map(), timers = new Map();
  let seq = 0;
  const input = { value: "", dataset: {}, addEventListener(k, fn) { events[k] = fn; },
    dispatchEvent() { events.input(); } };
  const host = { __gbWindowParams: { message: "@fixture" } };
  const document = { readyState: "complete", addEventListener() {},
    getElementById(id) { return { messageInput: input, "window-body-chat": host }[id]; } };
  const window = { ChatState: {}, Event: class {}, addEventListener(k, fn) { events[k] = fn; },
    setInterval() {}, clearInterval() {}, setTimeout(fn) { timers.set(++seq, fn); return seq; },
    clearTimeout(id) { timers.delete(id); },
    localStorage: { getItem: k => store.get(k), setItem: (k,v) => store.set(k,v), removeItem: k => store.delete(k) } };
  vm.runInNewContext(code, { window, document });
  input.value = "@fixture";
  return { input, store, events, change(id) {
    window.ChatState.currentSessionId = id;
    events["gb-chat-session-changed"]();
  }, flush() { for (const [id, fn] of [...timers]) { timers.delete(id); fn(); } } };
}
test("opening Vibe Chat carries the mention only into the initial conversation", () => {
  const f = fixture();
  f.events.blur();
  f.change("one"); f.flush();
  assert.equal(f.input.value, "@fixture");
  assert.equal(f.store.has("gb-chat-draft:bot:default"), false);
  f.change("two"); f.flush();
  assert.equal(f.input.value, "");
});
test("existing destination draft wins over a launch mention", () => {
  const f = fixture();
  f.store.set("gb-chat-draft:one", "existing");
  f.change("one"); f.flush();
  assert.equal(f.input.value, "existing");
});
test("clearing the composer during restore cancels the mention", () => {
  const f = fixture();
  f.change("one"); f.input.value = ""; f.events.input(); f.flush();
  assert.equal(f.input.value, "");
});
test("switching again before restore never moves the mention to a sibling", () => {
  const f = fixture();
  f.change("one"); f.change("two"); f.flush();
  assert.equal(f.input.value, "");
});
