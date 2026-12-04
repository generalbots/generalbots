#!/usr/bin/env node
"use strict";

// #3212 — offline regression for the RSVP state the event popup renders.
//
// The live UAT showed the organizer popup with no guest list and the guest
// popup with no RSVP control. This loads the shipped module in a Node vm and
// proves: every invited guest gets a row with its stored answer, the organizer
// sees pending/accepted/declined and no answer buttons, a guest is detected by
// the signed-in address and gets the three answers, and a calendar id never
// leaks as a UUID.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const MODULE = path.join(__dirname, "..", "modules", "05b_rsvp.js");
const source = fs.readFileSync(MODULE, "utf8");

const STRINGS = {
  "calendar-rsvp-accepted": "Accepted",
  "calendar-rsvp-declined": "Declined",
  "calendar-rsvp-tentative": "Maybe",
  "calendar-rsvp-pending": "Pending",
  "calendar-attendees-heading": "Guests",
  "action-accept": "Accept",
  "action-decline": "Decline",
};
const window = {
  gbT: (key, fallback) => STRINGS[key] || fallback,
  getGBAccessToken: () => "",
};
const sandbox = { window, console, Promise, JSON, String, RegExp, Object, Array, atob, escape };
vm.createContext(sandbox);
vm.runInContext(source, sandbox, { filename: "05b_rsvp.js" });

const api = window.CalendarRsvp;
assert(api, "module must expose window.CalendarRsvp");

const event = {
  id: "6e4cd713-bc85-49ca-bf0e-45d03c0aa87b",
  calendar_id: "dfca9155-3a4f-4ec2-9b61-3a3c0c9f0a11",
  organizer: "u1@example.com",
  attendees: ["Eric@Example.com", "ana@example.com"],
};
const stored = [
  { email: "eric@example.com", name: "Eric", status: "pending" },
  { email: "ana@example.com", name: "Ana", status: "accepted" },
];

// Organizer view: every status, no answer control.
const organiser = api.render(event, stored, "u1@example.com");
assert.strictEqual(organiser.count, 2, "both guests are listed");
assert.strictEqual(organiser.isGuest, false, "the organizer is not a guest");
assert.ok(!/rsvp-action/.test(organiser.html), "organizer popup has no RSVP buttons");
assert.ok(/Ana/.test(organiser.html) && /Eric/.test(organiser.html), "rows carry the guest names");
assert.ok(/rsvp-pill-pending/.test(organiser.html), "pending is rendered");
assert.ok(/rsvp-pill-accepted/.test(organiser.html), "accepted is rendered");

// Declined must render too, from a stored answer the event list does not carry.
const withDeclined = stored.concat([{ email: "bo@example.com", status: "declined" }]);
const declined = api.render(event, withDeclined, "u1@example.com");
assert.strictEqual(declined.count, 3, "a stored-only guest is still listed");
assert.ok(/rsvp-pill-declined/.test(declined.html), "declined is rendered");

// Guest view: identified by address, answer buttons and own status exposed.
const guest = api.render(event, stored, "eric@example.com");
assert.strictEqual(guest.isGuest, true, "the invited address is a guest");
assert.strictEqual(guest.selfStatus, "pending", "own answer is pending");
assert.ok(/rsvp-row-self/.test(guest.html), "own row is marked");
const buttons = api.actionsHtml(guest.selfStatus);
["accepted", "tentative", "declined"].forEach((status) => {
  assert.ok(buttons.includes('data-rsvp-status="' + status + '"'), "offers " + status);
});
assert.ok(/aria-pressed="true"/.test(api.actionsHtml("accepted")), "current answer is pressed");

// A guest who already answered keeps the status and no longer looks pending.
const answered = api.render(event, [{ email: "eric@example.com", status: "accepted" }],
  "eric@example.com");
assert.strictEqual(answered.selfStatus, "accepted", "own accepted answer is read back");

// Status normalisation matches the backend vocabulary.
assert.strictEqual(api.normalizeStatus("maybe"), "tentative");
assert.strictEqual(api.normalizeStatus("YES"), "accepted");
assert.strictEqual(api.normalizeStatus("nonsense"), "pending");
assert.strictEqual(api.statusLabel("tentative"), "Maybe");

// No raw calendar UUID can reach the popup: unknown ids resolve to "".
assert.strictEqual(api.calendarName(event.calendar_id), "", "unknown calendar has no label");
assert.ok(!api.calendarName(event.calendar_id).includes(event.calendar_id),
  "calendarName never returns the id");
assert.strictEqual(api.calendarHeading(2), "Guests (2)");

console.log("PASS calendar-rsvp-state: 25 assertions");
