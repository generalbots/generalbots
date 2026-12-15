"use strict";

// #4076 — a late 30-minute availability result must never replace a 60-minute
// search or shorten the draft, and a draft is re-checked before it is saved.
// Offline: deferred, local responses drive the real modules.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const document = createDocument();
document.body.innerHTML = `
  <button id="calendar-find-slot"></button>
  <div id="calendar-free-slot-modal" class="hidden">
    <form id="free-slot-form">
      <p id="free-slot-window"></p>
      <div id="free-slot-calendars"></div>
      <input id="free-slot-duration" value="30">
      <input id="free-slot-day-start" value="09:00">
      <input id="free-slot-day-end" value="18:00">
      <button type="submit"></button>
    </form>
    <p id="free-slot-status"></p>
    <ul id="free-slot-results"></ul>
    <p id="free-slot-busy"></p>
  </div>
  <div id="calendar-quick-create" class="hidden">
    <form id="quick-create-form">
      <input id="quick-create-title">
      <input id="quick-create-start">
      <input id="quick-create-end">
      <select name="calendar_id"><option value="primary">Primary</option></select>
      <button type="submit"></button>
      <button id="quick-create-cancel" type="button"></button>
      <p id="quick-create-status"></p>
    </form>
  </div>`;
const byId = (id) => document.getElementById(id);
const form = byId("quick-create-form");
form.reset = () => { byId("quick-create-title").value = ""; };
const requests = [];
const read = (data) => ({ ok: true, json: async () => data });

const window = {
  __calCS: { currentView: "day", selectedDate: new Date(2026, 11, 16) },
  CalendarModule: { loadEvents() {} },
  CalendarDirect: {},
  gbT(_key, fallback, params) {
    return fallback.replace(/\{(\w+)\}/g, (match, name) => params?.[name] ?? match);
  }
};
const sandbox = vm.createContext({
  window, document,
  fetch(url, options) {
    if (url.endsWith("/calendars")) return Promise.resolve(read({ calendars: [{ id: "primary", name: "Primary" }] }));
    return new Promise((resolve, reject) => requests.push({ url, query: JSON.parse(options.body), resolve, reject }));
  }
});
for (const file of ["09_free_slots.js", "calendar-invite-prompt.js"]) {
  vm.runInContext(fs.readFileSync(path.join(__dirname, "..", "calendar", "modules", file), "utf8"), sandbox, { filename: file });
}
window.CalendarDirect.openQuickCreate = window.CalendarPrompt.openQuickCreate;
const dialog = window.CalendarFreeSlots;
const list = byId("free-slot-results");
const status = byId("free-slot-status");
const start = byId("quick-create-start");
const end = byId("quick-create-end");
const title = byId("quick-create-title");

function iso(hour, minute = 0) { return new Date(2026, 11, 16, hour, minute).toISOString(); }
function slots(start, end) {
  return read({ free_slots: [{ start, end }], searched_calendars: 1, busy: [] });
}
async function open() {
  dialog.open();
  for (let i = 0; i < 10; i++) await Promise.resolve();
}
function edit(node, value) {
  node.value = value;
  node.dispatchEvent({ type: "input" });
}
function save() {
  return form._listeners.submit[0]({ preventDefault() {} });
}

(async function run() {
  await open();
  const slow = dialog.submit();
  edit(byId("free-slot-duration"), "60");
  const latest = dialog.submit();
  assert.equal(requests[0].query.duration_minutes, 30);
  assert.equal(requests[1].query.duration_minutes, 60);
  requests[1].resolve(slots(iso(15), iso(16)));
  await latest;
  requests[0].resolve(slots(iso(12), iso(12, 30)));
  await slow;
  assert.equal(list.querySelector("button").getAttribute("data-slot-start"), iso(15));

  const detached = list.querySelector("button");
  edit(byId("free-slot-day-start"), "10:00");
  assert.match(status.textContent, /Search again/);
  assert.equal(list.children.length, 0);
  detached.click();
  assert(byId("calendar-quick-create").classList.contains("hidden"));

  const closing = dialog.submit();
  dialog.close();
  await open();
  const reopened = dialog.submit();
  requests[3].resolve(slots(iso(15), iso(16)));
  await reopened;
  requests[2].reject(new Error("old request"));
  await closing;
  assert.equal(list.children.length, 1);
  assert.doesNotMatch(status.textContent, /Could not search/);

  list.querySelector("button").click();
  assert.equal(Date.parse(end.value) - Date.parse(start.value), 60 * 60000);
  assert.equal(requests.length, 4, "opening a draft has no write or invitation");
  title.value = "Planning";
  const blocked = save();
  assert.equal(requests[4].url, "/api/calendar/free-slots");
  assert.equal(requests[4].query.duration_minutes, 60);
  requests[4].resolve(read({ free_slots: [], searched_calendars: 1 }));
  await blocked;
  assert.equal(requests.length, 5, "a conflicting time cannot create an event");
  assert.equal(title.value, "Planning");
  assert.match(byId("quick-create-status").textContent, /no longer free/);

  const retried = save();
  requests[5].resolve(slots(iso(15), iso(16)));
  for (let i = 0; i < 16; i++) await Promise.resolve();
  assert.equal(requests[6].url, "/api/calendar/events");
  assert.equal(requests[6].query.notify, "never");
  assert.equal(requests[6].query.attendees.length, 0);
  requests[6].resolve(read({ title: "Planning" }));
  await retried;
  assert(byId("calendar-quick-create").classList.contains("hidden"));
  console.log("PASS calendar slot race and draft recheck");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
