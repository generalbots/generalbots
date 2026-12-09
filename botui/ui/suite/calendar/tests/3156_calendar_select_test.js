#!/usr/bin/env node
"use strict";

// #3156 — the event form's calendar <select> must offer the workspace's real
// calendars and the chosen UUID must travel in the create body. The server
// deserialises `CalendarEventInput.calendar_id: Option<Uuid>`
// (botcalendar/src/models.rs:111) and resolves `null` to the default calendar
// (handlers/events.rs:155), so a friendly `personal/work/family` value can never
// be honoured.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const MODULES = path.join(__dirname, "..", "modules");

const DEFAULT_ID = "dfca9155-5119-49db-9a73-f8a25000c68b";
const SECOND_ID = "bc9abe41-982f-4a21-b37a-f7bcf5b66a4f";
const CALENDARS = [
  { id: SECOND_ID, name: "Team", color: "#22c55e", is_primary: false },
  { id: DEFAULT_ID, name: "Default", color: "#3b82f6", is_primary: true },
];

function t(key, fallback, params) {
  return String(fallback || "").replace(/\{\$?(\w+)\}/g, (_, name) => (params || {})[name] || "");
}

function makeSelect() {
  const select = {
    options: [],
    value: "",
    textContent: "",
    appendChild(option) { this.options.push(option); },
  };
  // `textContent = ""` on a real <select> drops every child option.
  let stored = "";
  Object.defineProperty(select, "textContent", {
    get: () => stored,
    set: (value) => { stored = value; if (value === "") select.options = []; },
  });
  return select;
}

function makeOption() {
  return { value: "", textContent: "", selected: false, style: {} };
}

const calls = [];
const submitListeners = [];
const select = makeSelect();
const fields = {
  'input[name="title"]': { value: "Planning sync" },
  'input[name="start"]': { value: "2026-12-10T09:00" },
  'input[name="end"]': { value: "2026-12-10T10:00" },
  'input[name="all_day"]': { checked: false },
  'select[name="reminder"]': { value: "15m" },
  'select[name="repeat"]': { value: "none" },
  'input[name="location"]': { value: "Room 3" },
  'textarea[name="description"]': { value: "" },
  'input[name="attendees"]': null,
  'select[name="calendar_id"]': select,
};
const form = {
  id: "event-form",
  dataset: {},
  querySelector: (selector) => fields[selector] || null,
  addEventListener: (type, handler) => { if (type === "submit") submitListeners.push(handler); },
  reset: () => {},
};

const document = {
  readyState: "complete",
  addEventListener: () => {},
  querySelectorAll: () => [],
  querySelector: () => null,
  getElementById: (id) => (id === "event-form" ? form : null),
  createElement: () => makeOption(),
};

const sandbox = {
  window: {
    __calCS: { events: [] },
    CalendarModule: { init: () => {}, loadEvents: () => {} },
    gbT: t,
    getGBAccessToken: () => "tok",
    localStorage: { getItem: () => "" },
  },
  console,
  Promise,
  Object,
  Array,
  String,
  JSON,
  Date,
  encodeURIComponent,
  document,
  fetch: (url, options) => {
    calls.push({ url, options: options || {} });
    if (url === "/api/calendar/calendars") {
      return Promise.resolve({ ok: true, json: () => Promise.resolve(CALENDARS) });
    }
    if (url === "/api/calendar/conflicts") {
      return Promise.resolve({ ok: true, json: () => Promise.resolve({ has_conflicts: false }) });
    }
    if (url === "/api/calendar/events") {
      return Promise.resolve({ ok: true, json: () => Promise.resolve({ id: "e1" }) });
    }
    return Promise.resolve({ ok: false, status: 404, json: () => Promise.resolve({}) });
  },
};

vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(path.join(MODULES, "03_calendar_select.js"), "utf8"), sandbox, {
  filename: "03_calendar_select.js",
});
vm.runInContext(fs.readFileSync(path.join(MODULES, "calendar-more.js"), "utf8"), sandbox, {
  filename: "calendar-more.js",
});

(async () => {
  const api = sandbox.window.CalendarModule;
  api.__bindEvents();
  assert.strictEqual(submitListeners.length, 1, "the create form is bound to a submit handler");

  /* ------------------------------------- the select lists the real calendars */
  await api.__populateCalendarSelect(select);
  assert.deepStrictEqual(
    select.options.map((option) => option.value),
    [SECOND_ID, DEFAULT_ID],
    "the options are the API calendar ids, never personal/work/family"
  );
  assert.strictEqual(select.options[0].textContent, "\u25cf Team", "a secondary calendar keeps its real name");
  assert.strictEqual(select.options[0].style.color, "#22c55e", "a secondary calendar keeps its real colour");
  assert.strictEqual(select.options[1].textContent, "Default", "the default calendar is not dotted");
  assert.strictEqual(select.value, DEFAULT_ID, "a fresh form defaults to the primary calendar");
  assert.strictEqual(select.options[1].defaultSelected, true, "a form reset returns to the primary calendar");
  const calendarsCall = calls.filter((call) => call.url === "/api/calendar/calendars")[0];
  assert(calendarsCall, "the select is filled from GET /api/calendar/calendars");
  assert(call_authorized(calendarsCall), "the calendar list request carries the bearer token");

  /* ------------------------------------ the chosen UUID travels in the body */
  select.value = SECOND_ID;
  submitListeners[0]({ preventDefault: () => {} });
  await new Promise((resolve) => setImmediate(resolve));
  await new Promise((resolve) => setImmediate(resolve));
  const post = calls.filter((call) => call.url === "/api/calendar/events" && call.options.method === "POST")[0];
  assert(post, "saving the form posts the event");
  const body = JSON.parse(post.options.body);
  assert.strictEqual(body.calendar_id, SECOND_ID, "the create body carries the chosen calendar UUID");
  assert.notStrictEqual(body.calendar_id, "00000000-0000-0000-0000-000000000000", "no nil-UUID placeholder");
  const conflict = calls.filter((call) => call.url === "/api/calendar/conflicts").pop();
  assert.strictEqual(JSON.parse(conflict.options.body).calendar_id, SECOND_ID, "the conflict check uses the same calendar");

  /* -------------------------- an already-chosen value survives a re-populate */
  await api.__populateCalendarSelect(select);
  assert.strictEqual(select.value, SECOND_ID, "reopening the form keeps the chosen calendar");

  /* ------------------------------- a workspace without calendars sends null */
  sandbox.fetch = () => Promise.resolve({ ok: true, json: () => Promise.resolve([]) });
  api.__populateCalendarSelect(select);
  await new Promise((resolve) => setImmediate(resolve));
  const fallback = select.options[0];
  assert.strictEqual(fallback.value, "", "an empty workspace offers the server default only");
  assert.strictEqual(fallback.textContent, "Default Calendar");

  console.log("PASS calendar-3156-select: 14 assertions");
})().catch((error) => {
  console.error("FAIL calendar-3156-select", error);
  process.exit(1);
});

function call_authorized(call) {
  return call.options.headers && call.options.headers.Authorization === "Bearer tok";
}
