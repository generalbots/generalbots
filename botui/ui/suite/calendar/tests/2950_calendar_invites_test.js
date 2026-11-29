#!/usr/bin/env node
"use strict";

// Offline regression for the calendar invitation producer. The module is
// loaded in a VM with stubbed window/fetch so no server or browser is needed.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const modulePath = path.join(__dirname, "..", "modules", "04_invites.js");
const source = fs.readFileSync(modulePath, "utf8");

const calls = [];
function fakeFetch(url, options) {
  calls.push({ url, options });
  if (url === "/api/email/accounts") {
    return Promise.resolve({
      ok: true,
      json: () => Promise.resolve({ data: [{ id: "acc-1", email: "organizer@example.com", is_primary: true }] }),
    });
  }
  return Promise.resolve({ ok: true });
}
const sandbox = {
  console,
  fetch: fakeFetch,
  Promise,
  Object,
  String,
  Date,
  window: {
    gbT: (key, fallback, params) => fallback.replace(/\{(\w+)\}/g, (_, name) => (params || {})[name] || ""),
    getGBAccessToken: () => "test-token",
  },
};
vm.createContext(sandbox);
vm.runInContext(source, sandbox, { filename: modulePath });

const invites = sandbox.window.CalendarInvites;
assert(invites, "module must expose CalendarInvites");

const parsed = invites.parseAttendees(" a@example.com ,, B@example.com;a@example.com,not-an-email,z@c.io ");
assert.strictEqual(JSON.stringify(parsed), JSON.stringify(["a@example.com", "B@example.com", "z@c.io"]));
assert.strictEqual(invites.whenOf({ start_time: "2026-12-05T11:00:00Z" }), "2026-12-05T11:00");

(async () => {
  const event = {
    id: "d7d1bb8f-1111-2222-3333-444455556666",
    title: "Planning sync",
    start_time: "2026-12-05T11:00:00Z",
    location: "Room 1",
  };
  const result = await invites.sendInvites(event, "guest@example.com, other@example.com");
  assert.strictEqual(result.sent, 2);
  assert.strictEqual(result.failed, 0);
  assert.strictEqual(JSON.stringify(result.attendees), JSON.stringify(["guest@example.com", "other@example.com"]));
  const sends = calls.filter((call) => call.url === "/api/email/send");
  assert.strictEqual(sends.length, 2, "one invite per guest");
  const payload = JSON.parse(sends[0].options.body);
  assert.strictEqual(payload.account_id, "acc-1");
  assert.strictEqual(payload.to, "guest@example.com");
  assert(/^Meeting: Planning sync$/.test(payload.subject), "subject must be Meeting: <title>");
  assert(/When: 2026-12-05T11:00/.test(payload.body), "body must carry the Mail app's When: marker");
  assert(payload.body.includes("Event ID: " + event.id), "body must carry event id for RSVP sync");
  console.log("PASS calendar-invite-producer: 8 assertions");
})().catch((error) => {
  console.error("FAIL calendar-invite-producer", error);
  process.exit(1);
});
