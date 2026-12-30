"use strict";

const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const assert = require("node:assert/strict");

const scheduled = new Map();
let nextTimer = 1;
const window = {
  sendMessage() { window.sentMessages += 1; },
  sentMessages: 0,
  gbT(_key, fallback) { return fallback; },
};
const document = {
  readyState: "loading",
  addEventListener() {},
  createElement() {
    const fields = Object.create(null);
    const card = {
      dataset: {},
      attributes: Object.create(null),
      innerHTML: "",
      listeners: Object.create(null),
      setAttribute(name, value) { this.attributes[name] = String(value); },
      getAttribute(name) { return this.attributes[name] || ""; },
      addEventListener(name, callback) { this.listeners[name] = callback; },
      querySelector(selector) { return fields[selector] || (fields[selector] = {}); },
      querySelectorAll() { return [{ disabled: false }, { disabled: false }]; },
      insertBefore() {},
      appendChild() {},
      classList: {
        values: new Set(),
        add(...values) { values.forEach(value => this.values.add(value)); },
        contains(value) { return this.values.has(value); },
      },
    };
    return card;
  },
};

let resolveFetch;
const stalledFetch = new Promise(resolve => { resolveFetch = resolve; });
const context = {
  window,
  document,
  fetch() { return stalledFetch; },
  gbT: (_key, fallback) => fallback,
  gbFormatTime: () => "now",
  setTimeout(callback, delay) {
    const id = nextTimer++;
    scheduled.set(id, { callback, delay });
    return id;
  },
  clearTimeout(id) { scheduled.delete(id); },
};
const source = fs.readFileSync(
  path.resolve(__dirname, "../chat/modules/40_consent_cards.js"), "utf8"
);
vm.runInNewContext(source, context, { filename: "40_consent_cards.js" });

const card = window.GBBuildConsentCard({ request_id: "stalled", detail: { command: "read" } });
const button = { getAttribute: () => "allow_once" };
card.listeners.click({ target: { closest: () => button } });
assert.equal(card.dataset.resolving, "1", "decision starts pending");
const resolveTimer = Array.from(scheduled.entries()).find(([, timer]) => timer.delay === 15000);
assert.ok(resolveTimer, "resolution has a bounded timeout");
scheduled.delete(resolveTimer[0]);
resolveTimer[1].callback();
assert.equal(card.dataset.resolving, "0", "timed out card leaves resolving state");
assert.equal(card.classList.contains("resolved"), true, "timed out decision card is closed");
assert.match(card.innerHTML, /Could not record your decision/,
  "timeout reports an unknown decision outcome without claiming denial");

async function checkLateSuccessIsIgnored() {
  // A response that arrives after the timeout must not resume Chat or
  // overwrite the unknown outcome, even if the server did resolve it.
  resolveFetch({
    ok: true,
    json: () => Promise.resolve({ status: "resolved" }),
  });
  await new Promise(setImmediate);
  assert.equal(window.sentMessages, 0, "late success cannot dispatch a run continuation");
  assert.match(card.innerHTML, /Could not record your decision/,
    "late success cannot replace the timeout outcome");
  vm.runInNewContext(fs.readFileSync(
    path.resolve(__dirname, "../chat/modules/41_consent_cards_vibe.js"), "utf8"
  ), context);
  window.currentProjectId = "reviewed";
  const decisions = [];
  context.fetch = async (_url, options) => {
    decisions.push(JSON.parse(options.body).decision);
    return { ok: true, json: async () => ({ status: "resolved" }) };
  };
  const messages = [];
  window.sendMessage = (intent, extra) => messages.push([intent, extra.project_context.project_id]);
  function choose(fields, decision = "allow_once") {
    const req = {
      request_id: "review",
      detail: {
        command: "vibe.run", resume: { kind: "vibe_run" },
        project_id: "reviewed", intent: "inspect", ...fields,
      },
    };
    const review = window.GBBuildConsentCard(req);
    const event = { target: { closest: () => ({ getAttribute: () => decision }) } };
    review.listeners.click(event);
    review.listeners.click(event);
    return review;
  }
  for (const detail of [
    { project_id: "" }, { project_id: "other" }, { intent: " " },
    { params: { project_id: "other" } }, { params: { intent: "replace" } },
    { resume: null },
  ]) {
    assert.ok(choose(detail).classList.contains("failed"));
  }
  assert.deepEqual(decisions, [], "invalid reviews never post a decision");
  const switched = choose({});
  window.currentProjectId = "other";
  await new Promise(setImmediate);
  assert.ok(switched.classList.contains("failed"));
  choose({}, "deny");
  await new Promise(setImmediate);
  assert.deepEqual(messages, [], "switch and decline cannot resume a run");
  window.currentProjectId = "reviewed";
  choose({});
  await new Promise(setImmediate);
  assert.deepEqual(decisions, ["allow_once", "deny", "allow_once"]);
  assert.deepEqual(messages, [["inspect", "reviewed"]], "double click dispatches once");
  console.log("#4344 timeout, review identity, switch, decline and duplicate clicks: PASS");
}

checkLateSuccessIsIgnored().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
