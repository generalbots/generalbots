#!/usr/bin/env node
"use strict";

// #3156 — offline regression for the calendar parity work:
//   1. editing an event keeps all_day / recurrence / reminder / calendar,
//   2. iCal export and import talk to the per-calendar routes,
//   3. the attendee field suggests org contacts from the CRM route.
// Each module is loaded in its own vm sandbox with a fake DOM and fetch, so
// the assertions are about the requests the UI builds, not about a live server.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const MODULES = path.join(__dirname, "..", "modules");

function read(name) {
  return fs.readFileSync(path.join(MODULES, name), "utf8");
}

function t(key, fallback, params) {
  return String(fallback || "").replace(/\{\$?(\w+)\}/g, (_, name) => (params || {})[name] || "");
}

/* ---------------------------------------------------------------- 05 edit */
const EVENT_ID = "11111111-2222-3333-4444-555555555555";
const CALENDAR_ID = "99999999-8888-7777-6666-555555555555";
const editCalls = [];
const fields = {
  '[name="title"]': { value: "Planning sync" },
  '[name="start"]': { value: "2026-12-10T09:00" },
  '[name="end"]': { value: "2026-12-10T10:30" },
  '[name="all_day"]': { checked: true },
  '[name="reminder"]': { value: "15m" },
  '[name="repeat"]': { value: "weekly" },
  '[name="location"]': { value: "Room 3" },
  'textarea[name="description"]': { value: "Weekly planning" },
  '[name="attendees"]': null,
};
const editForm = {
  id: "event-form",
  getAttribute: (name) => (name === "data-edit-event-id" ? EVENT_ID : null),
  removeAttribute: () => {},
  querySelector: (selector) => fields[selector] || null,
  reset: () => {},
};
const listeners = { submit: [], click: [] };
let reloads = 0;
const fakeWindow05 = {
  __calCS: {
    events: [{
      id: EVENT_ID,
      calendar_id: CALENDAR_ID,
      title: "Planning sync",
      all_day: true,
      recurrence: "FREQ=WEEKLY",
      reminder_minutes: 15,
      attendees: ["ana@example.com"],
    }],
  },
  CalendarModule: { loadEvents: () => { reloads += 1; } },
  gbT: t,
  getGBAccessToken: () => "tok",
};
const sandbox05 = {
  window: fakeWindow05,
  console,
  Promise,
  Object,
  Array,
  String,
  JSON,
  Date,
  encodeURIComponent,
  fetch: (url, options) => {
    editCalls.push({ url, options });
    if (url === "/api/ui/calendar/calendars/new") {
      return Promise.resolve({
        ok: true,
        text: () => Promise.resolve('<form class="calendar-form"></form>'),
      });
    }
    return Promise.resolve({ ok: true, json: () => Promise.resolve({}) });
  },
  document: {
    addEventListener: (type, handler) => { (listeners[type] = listeners[type] || []).push(handler); },
    getElementById: () => null,
    querySelector: () => null,
    dispatchEvent: () => {},
  },
};
vm.createContext(sandbox05);
vm.runInContext(read("05_popup_actions.js"), sandbox05, { filename: "05_popup_actions.js" });

const submitEvent = {
  target: editForm,
  preventDefault: () => {},
  stopImmediatePropagation: () => {},
};
listeners.submit.forEach((handler) => handler(submitEvent));

const put = editCalls.filter((call) => call.options && call.options.method === "PUT")[0];
assert(put, "editing an event must issue a PUT");
assert.strictEqual(put.url, "/api/calendar/events/" + EVENT_ID);
const payload = JSON.parse(put.options.body);
assert.strictEqual(payload.all_day, true, "all_day survives an edit");
assert.strictEqual(payload.recurrence, "FREQ=WEEKLY", "the recurring rule survives an edit");
assert.strictEqual(payload.reminder_minutes, 15, "the reminder survives an edit");
assert.strictEqual(payload.calendar_id, CALENDAR_ID, "the event stays in its calendar");
assert.strictEqual(payload.location, "Room 3");
assert.strictEqual(put.options.headers["Content-Type"], "application/json", "the JSON body declares its type");
assert.strictEqual(put.options.headers.Authorization, "Bearer tok");

/* ------------------------------------------------------------ 07 iCal I/O */
const CALENDARS = [
  { id: "cal-work", name: "Work", is_primary: false },
  { id: "cal-default", name: "Default", is_primary: true },
];
const icalCalls = [];
const importStatus = { textContent: "" };
let downloaded = null;
const link = { click: () => { downloaded = link.download; }, remove: () => {}, download: "" };
const icalWindow = { gbT: t, getGBAccessToken: () => "tok" };
const icalSandbox = {
  window: Object.assign(icalWindow, { setTimeout: (fn) => { fn(); return 1; } }),
  console,
  Promise,
  Object,
  Array,
  String,
  JSON,
  encodeURIComponent,
  URL: { createObjectURL: () => "blob:calendar", revokeObjectURL: () => {} },
  Blob: function Blob() {},
  FileReader: function FileReader() {
    this.readAsText = () => {
      this.result = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n";
      this.onload();
    };
  },
  fetch: (url, options) => {
    icalCalls.push({ url, options: options || {} });
    if (url === "/api/calendar/calendars") {
      return Promise.resolve({ ok: true, json: () => Promise.resolve(CALENDARS) });
    }
    if (/\/export$/.test(url)) {
      return Promise.resolve({ ok: true, blob: () => Promise.resolve({ size: 10 }) });
    }
    if (/\/import$/.test(url)) {
      return Promise.resolve({ ok: true, json: () => Promise.resolve({ imported: 3 }) });
    }
    return Promise.resolve({ ok: false, status: 404 });
  },
  document: {
    body: { appendChild: () => {} },
    createElement: () => link,
    getElementById: (id) => (id === "import-result" ? importStatus : null),
    querySelector: () => null,
    addEventListener: (type, handler) => { (listeners[type] = listeners[type] || []).push(handler); },
  },
};
icalSandbox.window.localStorage = { getItem: () => "" };
vm.createContext(icalSandbox);
vm.runInContext(read("07_ical.js"), icalSandbox, { filename: "07_ical.js" });

const importForm = {
  id: "ical-import-form",
  querySelector: (selector) => {
    if (selector === 'input[name="file"]') return { files: [{ name: "invites.ics" }], value: "" };
    if (selector === 'select[name="calendar_id"]') return { value: "" };
    return null;
  },
  preventDefault: () => {},
};

(async () => {
  await new Promise((resolve) => setImmediate(resolve));
  assert.strictEqual(reloads, 1, "the grid reloads after a save");

  /* ------------------------------------------- 05 create calendar (JSON) */
  const inner = { innerHTML: "" };
  const calendarForm = {
    dataset: {},
    addEventListener: (type, handler) => { calendarForm._submit = handler; },
    querySelector: (selector) => {
      if (selector === 'input[name="name"]') return { value: "Team" };
      if (selector === 'input[name="color"]:checked') return { value: "#22c55e" };
      return null;
    },
  };
  const modalHost = {
    classList: { remove: () => {}, add: () => {} },
    querySelector: (selector) => (selector === ".modal-content" ? inner : (selector === ".calendar-form" ? calendarForm : null)),
  };
  sandbox05.document.getElementById = (id) => (id === "calendar-modal-content" ? modalHost : null);
  const openClick = {
    target: { closest: (selector) => (selector.indexOf("calendar-add-calendar") !== -1 ? modalHost : null) },
    preventDefault: () => {},
    stopPropagation: () => {},
  };
  listeners.click.forEach((handler) => handler(openClick));
  await new Promise((resolve) => setImmediate(resolve));
  assert(calendarForm._submit, "the injected add-calendar form is bound to a JSON submit");
  calendarForm._submit({ preventDefault: () => {} });
  const createCall = editCalls.filter((call) => call.url === "/api/calendar/calendars")[0];
  assert(createCall, "creating a calendar posts to the JSON route");
  assert.strictEqual(createCall.options.method, "POST");
  assert.deepStrictEqual(JSON.parse(createCall.options.body), { name: "Team", color: "#22c55e" });

  await icalSandbox.window.CalendarIcal.exportCalendar();
  const exportCall = icalCalls.filter((call) => /\/export$/.test(call.url))[0];
  assert(exportCall, "export must hit the per-calendar export route");
  assert.strictEqual(exportCall.url, "/api/calendar/calendars/cal-default/export", "export uses the primary calendar");
  assert.strictEqual(downloaded, "calendar.ics", "the download keeps a .ics name");
  assert(!icalCalls.some((call) => call.url === "/api/calendar/export.ics"), "the removed route is never called");

  const submitHandler = listeners.submit.filter((handler) => handler.length === 1).pop();
  submitHandler({ target: importForm, preventDefault: () => {} });
  await new Promise((resolve) => setImmediate(resolve));
  const importCall = icalCalls.filter((call) => /\/import$/.test(call.url))[0];
  assert(importCall, "import must hit the per-calendar import route");
  assert.strictEqual(importCall.url, "/api/calendar/calendars/cal-default/import");
  assert.strictEqual(importCall.options.method, "POST");
  assert(/^text\/calendar/.test(importCall.options.headers["Content-Type"]), "the body is posted as iCalendar text");
  assert(/BEGIN:VCALENDAR/.test(importCall.options.body), "the file text is the request body");
  assert(!icalCalls.some((call) => call.url === "/api/calendar/import"), "the unregistered route is never used");
  assert(/3/.test(importStatus.textContent), "the imported count is reported");

  /* ------------------------------------------------- 08 attendee contacts */
  const suggestions = [];
  const appended = [];
  const datalist = { id: "", textContent: "", children: [], appendChild: (child) => appended.push(child) };
  const attendeeInput = {
    listAttr: null,
    matches: (selector) => selector.indexOf("attendees") !== -1,
    getAttribute: () => null,
    setAttribute: (name, value) => { attendeeInput.listAttr = value; },
    value: "ana@",
  };
  const contactsSandbox = {
    window: {
      setTimeout: (fn) => { fn(); return 1; },
      clearTimeout: () => {},
      getGBAccessToken: () => "tok",
      localStorage: { getItem: () => "" },
    },
    console,
    Promise,
    Object,
    Array,
    String,
    JSON,
    encodeURIComponent,
    fetch: (url, options) => {
      suggestions.push({ url, options });
      return Promise.resolve({
        ok: true,
        json: () => Promise.resolve([{ id: "c1", name: "Ana Lima", email: "ana@example.com", company: null }]),
      });
    },
    document: {
      addEventListener: (type, handler) => { (listeners[type] = listeners[type] || []).push(handler); },
      getElementById: () => null,
      createElement: () => datalist,
      body: { appendChild: () => {} },
    },
  };
  const contactsListeners = {};
  contactsSandbox.document.addEventListener = (type, handler) => {
    (contactsListeners[type] = contactsListeners[type] || []).push(handler);
  };
  vm.createContext(contactsSandbox);
  vm.runInContext(read("08_attendee_contacts.js"), contactsSandbox, { filename: "08_attendee_contacts.js" });

  contactsListeners.focusin.forEach((handler) => handler({ target: attendeeInput }));
  assert.strictEqual(attendeeInput.listAttr, "calendar-attendee-contacts", "the field is bound to the datalist");

  contactsListeners.input.forEach((handler) => handler({ target: attendeeInput }));
  await new Promise((resolve) => setImmediate(resolve));
  const suggestionCall = suggestions[0];
  assert(suggestionCall, "typing asks the CRM for suggestions");
  assert.strictEqual(suggestionCall.url, "/api/crm/contacts/suggestions?q=ana%40");
  assert.strictEqual(suggestionCall.options.headers.Authorization, "Bearer tok");
  assert.strictEqual(appended.length, 1, "one contact option is rendered");
  assert.strictEqual(appended[0].value, "ana@example.com");
  assert.strictEqual(appended[0].label, "Ana Lima");

  console.log("PASS calendar-3156-parity: 32 assertions");
})().catch((error) => {
  console.error("FAIL calendar-3156-parity", error);
  process.exit(1);
});
