"use strict";

const vm = require("node:vm");
const assert = require("node:assert/strict");
const h = require("./00_harness");
const { verifyShell } = require("../../../../tests/issue_3656_theme_state.test");

const scroll = h.readSuite("chat/messages/10_scroll.js");

function markerFixture(source = scroll) {
  const idle = [];
  const frames = [];
  const events = {};
  const reads = [];
  const overlay = {
    style: {}, attrs: {},
    setAttribute(name, value) { this.attrs[name] = value; },
    getAttribute(name) { return this.attrs[name]; },
  };
  let mounted = null;
  let mutate;
  const messages = {
    dataset: {},
    addEventListener(name, callback, options) { events[name] = { callback, options }; },
    querySelector(selector) {
      assert.equal(selector, ".scrollbar-markers");
      return mounted;
    },
    querySelectorAll(selector) {
      assert.equal(selector, ".message.user");
      return [];
    },
    appendChild(node) { mounted = node; },
  };
  for (const [name, value] of Object.entries({ scrollHeight: 800, clientHeight: 200, scrollTop: 35 })) {
    Object.defineProperty(messages, name, {
      get() { reads.push(name); return value; },
    });
  }
  const sandbox = {
    ChatState: { suppressPersist: false },
    document: {
      readyState: "complete",
      getElementById: (id) => id === "messages" ? messages : null,
      createElement(tag) { assert.equal(tag, "div"); return overlay; },
    },
    requestIdleCallback: (callback) => idle.push(callback),
    requestAnimationFrame: (callback) => frames.push(callback),
    addEventListener(name, callback) { events[name] = { callback }; },
    MutationObserver: class {
      constructor(callback) { mutate = callback; }
      observe(target) { assert.equal(target, messages); }
    },
  };
  sandbox.window = sandbox;
  vm.runInNewContext(source, sandbox, { filename: "10_scroll.js" });
  return { idle, frames, events, reads, overlay, messages, mutate, mounted: () => mounted };
}

function verifyBootArming(source) {
  const run = markerFixture(source);
  assert.equal(run.idle.length, 1);
  run.events.resize.callback();
  assert.equal(run.idle.length, 1, "resize coalesces with pending boot work");
  run.idle.shift()();
  assert.equal(run.messages.dataset.gbMarkersArmed, "1");
  assert.deepEqual(run.reads, []);
  assert.equal(run.mounted(), null);
  assert.equal(run.idle.length + run.frames.length, 0);
  return run;
}

h.test("#2933 boot marker idle callback arms once without measuring geometry", function () {
  verifyBootArming(scroll);
  verifyBootArming(scroll + "\n/* Comment-only change for #3678. */");
});

h.test("#2933 marker geometry runs once per scroll frame and mutation burst", function () {
  const run = verifyBootArming(scroll);
  assert.equal(run.events.scroll.options.passive, true);
  run.events.scroll.callback();
  run.events.scroll.callback();
  assert.equal(run.frames.length, 1);
  assert.deepEqual(run.reads, []);
  run.frames.shift()();
  assert.equal(run.mounted(), run.overlay);
  assert.deepEqual(run.reads, ["scrollHeight", "clientHeight", "scrollTop"]);
  assert.equal(run.overlay.style.top, "35px");
  assert.equal(run.overlay.style.height, "200px");

  run.reads.length = 0;
  run.events.scroll.callback();
  run.frames.shift()();
  assert.deepEqual(run.reads, ["scrollTop", "clientHeight"], "mounted overlay only syncs geometry");

  run.reads.length = 0;
  const changed = [{ type: "childList", removedNodes: [],
    addedNodes: [{ nodeType: 1, classList: { contains: (name) => name === "message" } }] }];
  run.mutate(changed);
  run.mutate(changed);
  assert.equal(run.idle.length, 1);
  assert.deepEqual(run.reads, []);
  run.idle.shift()();
  assert.deepEqual(run.reads, ["scrollHeight", "clientHeight", "scrollTop"]);
});

h.test("#2933 both shell heads apply shared Appearance synchronously", function () {
  for (const shell of ["desktop.html", "assistant/assistant.html"]) verifyShell(shell);
});

h.staticTest("#2933 scroll and appearance modules stay small and retain the public scroll API", function () {
  const resolver = h.readSuite("identity/theme.js");
  for (const source of [scroll, resolver]) {
    assert.ok(source.length > 500 && source.split("\n").length < 450);
  }
  assert.match(scroll, /function scrollToBottom\(animate\)/);
  assert.equal((scroll.match(/\bgbT\(/g) || []).length, 2);
  assert.doesNotMatch(resolver, /\bgbT\(/);
});
