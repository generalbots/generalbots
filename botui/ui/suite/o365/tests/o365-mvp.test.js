"use strict";
/* Offline unit checks for the o365 MVP transport/translation and create form. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "..");

function loadNet() {
  const context = {
    window: null,
    document: { cookie: "csrf_token=abc.1700000000" },
    fetch: null,
    URL,
    console,
    Promise,
    Object,
    String,
    RegExp,
    parseInt,
    isFinite,
    decodeURIComponent
  };
  context.window = context;
  context.GBSecurity = {
    getCsrfToken: () => "abc.1700000000",
    getToken: () => "session-token",
    getSessionId: () => "sid-1"
  };
  const calls = [];
  context.fetch = (url, opts) => {
    calls.push({ url, opts });
    if (url.endsWith("/fail")) {
      return Promise.resolve({
        ok: false,
        status: 403,
        text: () => Promise.resolve("no Microsoft OAuth client is configured for this deployment")
      });
    }
    return Promise.resolve({
      ok: true,
      status: 200,
      text: () => Promise.resolve(JSON.stringify({ ok: true }))
    });
  };
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(path.join(root, "o365-net.js"), "utf8"), context);
  return { context, calls };
}

async function testTransport() {
  const { context, calls } = loadNet();
  const result = await context.window.O365Net.request("/api/o365/calendar", {
    method: "POST",
    body: JSON.stringify({ subject: "x" })
  });
  assert.strictEqual(result.ok, true);
  assert.strictEqual(context.window.O365Net.csrfToken(), "abc.1700000000");
  const first = await context.window.O365Net.request("/api/o365/fixtures/seed", { method: "POST" });
  assert.strictEqual(first.ok, true);
  const opts = calls[0].opts;
  assert.strictEqual(opts.headers["X-CSRF-Token"], "abc.1700000000");
  assert.strictEqual(opts.headers.Authorization, "Bearer session-token");
  assert.strictEqual(opts.headers["Content-Type"], "application/json");
  assert.strictEqual(opts.credentials, "same-origin");
  const failed = await context.window.O365Net.request("/api/o365/fail", { method: "POST" });
  assert.strictEqual(failed.ok, false);
  assert.strictEqual(failed.status, 403);
  assert.ok(failed.message.includes("OAuth client"));
  assert.strictEqual(
    context.window.O365Net.t("o365-items-count", "{ $count } items", { count: 4 }),
    "4 items"
  );
  assert.strictEqual(
    context.window.O365Net.t("x-" + "missing", "Fallback { $count }", { count: 2 }),
    "Fallback 2"
  );
}

async function testCreateFormValidation() {
  const elements = {
    "calendar-event-subject": { value: "", focus() {} },
    "calendar-event-start": { value: "2027-03-10T09:00" },
    "calendar-event-end": { value: "2027-03-10T08:00" },
    "calendar-event-location": { value: "Room A" },
    "calendar-event-attendees": { value: "a@example.invalid, b@example.invalid" },
    "calendar-form-status": { textContent: "", className: "" },
    "calendar-create-form": { hidden: false, querySelectorAll: () => [], reset() {} }
  };
  let posted = null;
  const context = {
    window: null,
    document: {
      getElementById: (id) => elements[id] || null,
      querySelector: () => null,
      addEventListener() {}
    },
    console,
    Promise,
    Object,
    String,
    RegExp,
    Date,
    isNaN,
    parseInt
  };
  context.window = context;
  context.O365Net = {
    t: (key, fallback, params) => {
      let out = fallback == null ? key : String(fallback);
      if (params) {
        Object.keys(params).forEach((name) => {
          out = out.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
        });
      }
      return out;
    },
    escapeHtml: (value) => String(value == null ? "" : value),
    request: (url, options) => {
      posted = { url, options };
      return Promise.resolve({ ok: true, status: 201, data: { id: "event-1" } });
    }
  };
  context.GBAppKit = { showFeedback() {} };
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(path.join(root, "o365-calendar.js"), "utf8"), context);

  // Missing subject is rejected without a request.
  context.window.O365Calendar.submitForm({ preventDefault() {} });
  assert.strictEqual(posted, null);
  assert.ok(elements["calendar-form-status"].textContent.includes("subject"));

  // End before start is rejected without a request.
  elements["calendar-event-subject"].value = "Team sync";
  context.window.O365Calendar.submitForm({ preventDefault() {} });
  assert.strictEqual(posted, null);
  assert.ok(elements["calendar-form-status"].textContent.includes("after start"));

  // Valid payload posts ISO timestamps and attendees.
  elements["calendar-event-end"].value = "2027-03-10T10:00";
  context.window.O365Calendar.submitForm({ preventDefault() {} });
  await new Promise((resolve) => setImmediate(resolve));
  assert.strictEqual(posted.url, "/api/o365/calendar");
  const body = JSON.parse(posted.options.body);
  assert.strictEqual(body.subject, "Team sync");
  assert.strictEqual(body.attendees.length, 2);
  assert.ok(/^\d{4}-\d{2}-\d{2}T/.test(body.start));
  assert.strictEqual(elements["calendar-form-status"].textContent, "");
}

(async () => {
  await testTransport();
  await testCreateFormValidation();
  console.log("o365 MVP unit checks passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
