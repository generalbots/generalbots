"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync(require.resolve("../../login/js/signup-progress.js"), "utf8");
const resume = require("../../login/js/signup-resume.js");
function fixture() {
  const nodes = {}, calls = [], events = {}, timers = new Map();
  const doc = {
    getElementById: id => nodes[id] ||= {
      hidden: id === "signup-progress", textContent: "", value: "",
      setAttribute() {}, removeAttribute() {}, contains: () => false,
      focus() { doc.activeElement = this; },
      querySelector: () => doc.getElementById(id + "-value")
    },
    addEventListener: (name, cb) => { events[name] = cb; }
  };
  const button = {};
  for (const action of ["status", "retry", "template", "start_over", "resend"]) {
    button[action] = { dataset: { action }, addEventListener(_, cb) { this.click = cb; } };
  }
  const get = doc.getElementById;
  get("signup-progress").querySelectorAll = () => Object.values(button);
  const window = { GBSignupResume: resume, confirm: () => false, addEventListener: doc.addEventListener };
  vm.runInNewContext(source, {
    document: doc, window, AbortController, _t: key => key,
    setTimeout(fn, ms) { timers.set(fn, ms); return fn; },
    clearTimeout: fn => timers.delete(fn),
    fetch(url, options) {
      assert.equal(url, "/api/cloud/auth/signup");
      assert.equal(options.credentials, "same-origin");
      assert.equal(options.method, "POST");
      return new Promise((resolve, reject) => calls.push({
        body: JSON.parse(options.body), signal: options.signal,
        fail(error = new Error("offline")) { reject(error); },
        async reply(data, status = 200) {
          resolve({ status, json: async () => data });
          await new Promise(setImmediate);
        }
      }));
    }
  });
  return { doc, window, get, button, calls, events, timers, ui: window.GBSignupProgress };
}
const pending = { state: "awaiting_verification", can_resend: true, can_start_over: true };

test("reopening checks status only, restores the form on 401, and blocks duplicate create", async () => {
  const h = fixture();
  assert.equal(h.ui.beginCreate(), false);
  assert.deepEqual(h.calls[0].body, { action: "status" });
  await h.calls[0].reply({}, 401);
  assert.equal(h.ui.beginCreate(), true);
  h.get("signup-password").value = "placeholder";
  h.ui.render(pending);
  assert.equal(h.get("signup-password").value, "");
  assert.equal(h.ui.beginCreate(), false);
  assert.equal(h.doc.activeElement, h.get("signup-progress-title"));
  assert.equal(h.button.retry.hidden, true);
  assert.equal(h.timers.size, 1);
  h.button.resend.click();
  h.button.resend.click();
  assert.equal(h.calls.length, 2);
  assert.deepEqual(h.calls[1].body, { action: "resend" });
  await h.calls[1].reply({ ...pending, resend_after_seconds: 45 }, 429);
  assert.equal(h.button.resend.hidden, true);
});

test("failed automatic status poll retries within the cap", async () => {
  const h = fixture();
  await h.calls[0].reply(pending);
  const poll = [...h.timers.keys()][0];
  poll();
  assert.equal(h.calls.length, 2);
  h.calls[1].fail();
  await new Promise(setImmediate);
  assert.equal(h.timers.size, 1);
  const retry = [...h.timers.keys()][0];
  retry();
  assert.equal(h.calls.length, 3);
  await h.calls[2].reply(pending);
  assert.equal(h.timers.size, 1);
});

test("template substitution needs an explicit choice and ready uses the returned bot", async () => {
  const h = fixture();
  await h.calls[0].reply({ state: "needs_template_choice", can_retry: true });
  assert.equal(h.timers.size, 0);
  h.button.retry.click();
  assert.equal(h.calls.length, 1);
  h.button.template.click();
  assert.deepEqual(h.calls[1].body, { action: "retry", use_default_template: true });
  await h.calls[1].reply({ state: "ready", ready: true, first_bot_id: "first" });
  assert.equal(h.get("signup-progress-bot-value").textContent, "first");
  assert.equal(h.get("signup-progress-login").hidden, false);
  assert.equal(h.timers.size, 0);
});

test("leaving cancels a pending request and ignores the stale reply", async () => {
  const h = fixture();
  await h.calls[0].reply(pending);
  h.doc.hidden = true;
  h.events.visibilitychange();
  assert.equal(h.timers.size, 0);
  h.doc.hidden = false;
  h.events.visibilitychange();
  h.events.pagehide();
  assert.equal(h.calls[1].signal.aborted, true);
  await h.calls[1].reply({ state: "ready", ready: true });
  assert.equal(h.get("signup-progress-message").textContent, "auth-check-email");
  assert.equal(h.timers.size, 0);
});

test("start over requires confirmation and a server cancellation", async () => {
  const h = fixture();
  await h.calls[0].reply(pending);
  h.button.start_over.click();
  assert.equal(h.calls.length, 1);
  h.window.confirm = () => true;
  h.button.start_over.click();
  assert.deepEqual(h.calls[1].body, { action: "start_over" });
  assert.equal(h.get("signup-form").hidden, true);
  await h.calls[1].reply({ state: "cancelled", cancelled: true });
  assert.equal(h.get("signup-form").hidden, false);
  assert.equal(h.timers.size, 0);
});

test("a quote is a receipt, never a ready bot or a scheduled registration", async () => {
  const h = fixture();
  await h.calls[0].reply({ state: "quote_requested", quote_only: true, support_reference: "test" });
  assert.equal(h.get("signup-progress-message").textContent, "signup-resume-quote");
  assert.equal(h.get("signup-progress-reference-value").textContent, "test");
  assert.equal(h.get("signup-progress-bot").hidden, true);
  assert.equal(h.timers.size, 0);
  assert.equal(h.calls.length, 1);
});

test("verified login with pending setup resumes inside the frame before any parent handoff", async () => {
  const destinations = [], writes = [], notifications = [];
  const fields = {};
  const document = {
    addEventListener() {},
    getElementById(id) {
      return fields[id] ||= {
        value: "fixture", style: {}, classList: { add() {}, remove() {} },
        setAttribute() {}, removeAttribute() {}
      };
    }
  };
  const window = {
    location: { href: "http://localhost:5000/login", search: "?provider=host&offer=std&email=private",
      assign: url => destinations.push(url) },
    GB_SSO_HANDOFF: { selfTest() {} }, self: {}, top: {},
    parent: { postMessage: data => notifications.push(data) }
  };
  const ctx = {
    window, document, URL, URLSearchParams, setTimeout, clearTimeout, AbortController,
    localStorage: { getItem: () => "en", setItem: key => writes.push(key) },
    fetch: async () => ({ ok: true, status: 200, text: async () => JSON.stringify({
      token: "fixture", setup_pending: true, signup: { state: "verified_setup_pending" }
    }) })
  };
  vm.runInNewContext(fs.readFileSync(require.resolve("../../login/js/cloud-auth.js"), "utf8"), ctx);
  await ctx.handleLogin();
  assert.deepEqual(destinations, ["/signup?provider=host&offer=std"]);
  assert.deepEqual(notifications, []);
  assert.deepEqual(writes, []);
});

test("expired progress returns keyboard focus to the visible review step", async () => {
  const h = fixture();
  const steps = [];
  h.window.__gbSignupReview = { goToStep: step => steps.push(step) };
  await h.calls[0].reply(pending);
  h.get("signup-progress").contains = element => element === h.doc.activeElement;
  h.button.status.click();
  await h.calls[1].reply({}, 401);
  assert.deepEqual(steps, [0]);
  assert.equal(h.get("signup-form").hidden, false);
});
