"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const Resume = require("../../login/js/signup-resume.js");

test("ready state requires an explicit clean ready response", () => {
  const ready = Resume.classify({ state: "ready", ready: true, first_bot_id: "bot-1" });
  assert.equal(ready.ready, true);
  assert.equal(ready.firstBotId, "bot-1");
  assert.equal(ready.nextAction, "open_home");
  assert.equal(Resume.canNotifyEmbeddedParent({ state: "ready", ready: true }), true);
  assert.equal(Resume.navigationTarget({ state: "ready", ready: true }), "home");

  for (const body of [
    { state: "ready" },
    { state: "provisioning", ready: true },
    { state: "ready", ready: true, quote_only: true },
    { state: "ready", ready: true, verification_required: true },
    { state: "ready", ready: true, setup_pending: true },
  ]) {
    assert.equal(Resume.classify(body).ready, false);
    assert.equal(Resume.canNotifyEmbeddedParent(body), false);
  }
});

test("pending setup remains pending and polling honors server delay bounds and cap", () => {
  const pending = { state: "provisioning", setup_pending: true, refresh_after_seconds: 8 };
  assert.equal(Resume.classify(pending).setupPending, true);
  assert.equal(Resume.classify(pending).ready, false);
  assert.equal(Resume.navigationTarget(pending), "setup_pending");
  assert.equal(Resume.nextPollDelayMs(pending, 1), 8000);
  assert.equal(Resume.nextPollDelayMs({ state: "working", refresh_after_seconds: 0 }, 1), 1000);
  assert.equal(Resume.nextPollDelayMs({ state: "working", refresh_after_seconds: 90 }, 1), 30000);
  assert.equal(Resume.nextPollDelayMs({ state: "working" }, 0), 5000);
  assert.equal(Resume.nextPollDelayMs({ state: "working" }, 59), 5000);
  assert.equal(Resume.nextPollDelayMs({ state: "working" }, 60), null);
  assert.equal(Resume.nextPollDelayMs({ state: "working" }, 61), null);
});

test("terminal and paused states stop polling", () => {
  for (const state of ["ready", "quote_requested", "needs_template_choice", "failed", "expired", "cancelled"]) {
    const result = Resume.classify({ state });
    assert.equal(result.terminal, true, state);
    assert.equal(Resume.nextPollDelayMs({ state }, 1), null, state);
  }
  assert.equal(Resume.nextPollDelayMs({ state: "provisioning", polling_paused: true }, 1), null);
  assert.equal(Resume.navigationTarget({ state: "quote_requested", quote_only: true }), "quote_request");
  assert.equal(Resume.navigationTarget({ state: "expired" }), "sign_up");
});

test("action payload keeps safe fields and drops unsafe credential and prototype keys", () => {
  const extra = JSON.parse('{"attempt_id":"a-1","retry":true,"access_token":"secret","password_hint":"secret","authorization":"secret","__proto__":{"polluted":true},"constructor":"blocked","prototype":"blocked"}');
  const payload = Resume.actionPayload("resume", extra);
  assert.deepEqual(payload, { action: "resume", attempt_id: "a-1", retry: true });
  assert.equal(Object.prototype.polluted, undefined);
});
