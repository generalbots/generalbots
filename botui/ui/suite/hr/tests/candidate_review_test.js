"use strict";
/*
 * #3357 — offline checks for the HR candidate queue and its Chat handoff.
 *
 * Run: node botui/ui/suite/hr/tests/candidate_review_test.js
 *
 * No network, no browser and no database: the candidate module is inspected at
 * source level and the Chat handoff runs against a tiny fake DOM.
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const root = path.resolve(__dirname, "..");
const candidates = fs.readFileSync(path.join(root, "modules/04_candidates.js"), "utf8");
const chat = fs.readFileSync(path.join(root, "modules/07_chat.js"), "utf8");

// -- Reconciliation contract ------------------------------------------------

assert.ok(candidates.includes("APPLICATION_KINDS") && candidates.includes("APPLICATION_STAGES"),
  "application evidence is classified from explicit kind/stage values");
assert.ok(candidates.includes("LEGACY_SOURCES") && candidates.includes("application_id"),
  "legacy imports are separated from records with application evidence");
assert.ok(/review: legacy && !applicant/.test(candidates),
  "a legacy row without evidence stays in the review queue");
assert.ok(candidates.includes("employeeKeys") && candidates.includes("keys.has(key)"),
  "an imported row that is already an employee is dropped");
assert.ok(candidates.includes("const seen = new Set()") && candidates.includes("seen.has(key)"),
  "the same person cannot appear twice in one queue");
assert.ok(candidates.includes("identity(person)") && candidates.includes("email:") && candidates.includes("id:"),
  "rows are de-duplicated by normalized email, falling back to the record id");
assert.ok(candidates.includes("/candidates/") && candidates.includes("vacancy_id"),
  "a review is saved as a disposition with an optional vacancy link");
assert.ok(candidates.includes("(reviewsDenied ? '' : reviewForm(person))"),
  "a denied review read hides the decision form instead of offering a doomed save");
assert.ok(!/INSERT INTO|UPDATE people|DELETE FROM/.test(candidates),
  "the review UI never rewrites the contact record");

// -- Chat handoff contract --------------------------------------------------

assert.ok(chat.includes("GBEntityChat.open") && !/fetch\(|XMLHttpRequest|WebSocket|\.send\(/.test(chat),
  "the handoff only seeds a draft and never sends or posts");
assert.ok(chat.includes("type: 'person'") && chat.includes("data-hr-chat"),
  "the draft carries the person entity, not a free-form label");
assert.ok(chat.includes("button.closest('.hr-candidate-card')"),
  "the draft is bound to the card the user clicked, never a stale record id");
assert.ok(chat.includes("entity-chat-chat-unavailable"),
  "a missing Chat explains itself instead of throwing");

// -- Behaviour: click seeds exactly one draft -------------------------------

function runHandoff(withChat) {
  const listeners = {};
  const calls = [];
  const feedback = [];
  const card = {
    querySelector: () => ({ textContent: " Ana Souza " })
  };
  const button = {
    closest: () => card,
    getAttribute: () => "50000000-0000-4000-8000-000000000001"
  };
  const document = {
    addEventListener: (name, fn) => { listeners[name] = fn; },
    querySelector: () => card
  };
  const window = {
    gbT: (key, fallback) => fallback,
    __gbHr: withChat ? { showFeedback: (m) => feedback.push(m) } : { showFeedback: (m) => feedback.push(m) }
  };
  if (withChat) {
    window.GBEntityChat = { open: (record) => calls.push(record) };
  }
  const sandbox = { window, document, console };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(chat, sandbox, { filename: "07_chat.js" });
  listeners.click({ target: { closest: () => button }, preventDefault() {} });
  return { calls, feedback };
}

const seeded = runHandoff(true);
assert.strictEqual(seeded.calls.length, 1, "one click seeds one draft");
assert.strictEqual(seeded.calls[0].type, "person", "the draft is a person context");
assert.strictEqual(seeded.calls[0].id, "50000000-0000-4000-8000-000000000001",
  "the draft carries the clicked record id");
assert.strictEqual(seeded.calls[0].name, "Ana Souza", "the draft names the record the user clicked");

const unavailable = runHandoff(false);
assert.strictEqual(unavailable.calls.length, 0, "no draft when Chat is absent");
assert.strictEqual(unavailable.feedback.length, 1, "the missing Chat is reported");

console.log("[PASS] HR candidates reconcile by evidence and Chat only seeds a draft");
