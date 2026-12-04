#!/usr/bin/env node
"use strict";

// #3212 — offline regression for the Mail invitation parser.
//
// The live UAT delivered a real iMIP invitation (`Invitation: …` +
// `invite.ics`, METHOD:REQUEST) and the Mail pane offered only Reply/Forward
// because the parser only knew `Meeting: …` + `When: …`. This loads the
// shipped module in a Node vm and proves both shapes are recognised, that a
// non-REQUEST part is refused, and that the RSVP identity is the signed-in
// address from the token.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const MODULE = path.join(__dirname, "..", "modules", "05_init_extras.js");
const source = fs.readFileSync(MODULE, "utf8");

function b64url(value) {
  return Buffer.from(value, "utf8").toString("base64")
    .replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

const document = {
  readyState: "loading",
  body: { addEventListener: () => {} },
  addEventListener: () => {},
  querySelector: () => null,
  querySelectorAll: () => [],
  getElementById: () => null,
  createElement: () => ({ dataset: {}, setAttribute: () => {}, appendChild: () => {} }),
};
const window = {
  gbT: (key, fallback) => fallback,
  getGBAccessToken: () => [
    b64url(JSON.stringify({ alg: "HS256" })),
    b64url(JSON.stringify({ email: "Eric@Example.com", sub: "u2" })),
    "sig",
  ].join("."),
};
const sandbox = {
  window,
  document,
  console,
  Promise,
  JSON,
  String,
  RegExp,
  Object,
  Array,
  URLSearchParams,
  atob: (value) => Buffer.from(value, "base64").toString("binary"),
  escape: global.escape,
  setTimeout: () => 0,
};
vm.createContext(sandbox);
vm.runInContext(source, sandbox, { filename: "05_init_extras.js" });

const api = window.GBMailInvites;
assert(api, "module must expose window.GBMailInvites");
assert.strictEqual(typeof api.invitationShape, "function", "exposes invitationShape");
assert.strictEqual(typeof api.parseInviteIcs, "function", "exposes parseInviteIcs");

const REQUEST = [
  "BEGIN:VCALENDAR",
  "VERSION:2.0",
  "PRODID:-//GeneralBots//Calendar//EN",
  "METHOD:REQUEST",
  "BEGIN:VEVENT",
  "UID:6e4cd713-bc85-49ca-bf0e-45d03c0aa87b",
  "SUMMARY:Quarterly review",
  "DTSTART:20261205T150000Z",
  "ATTENDEE;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:eric@example.com",
  "END:VEVENT",
  "END:VCALENDAR",
].join("\r\n");

// Positive: the delivered iMIP shape is an actionable invitation.
const imip = api.invitationShape("Invitation: Quarterly review", ["invite.ics"]);
assert.strictEqual(JSON.stringify(imip), JSON.stringify({ kind: "imip", ics: "invite.ics" }),
  "REQUESTS: iMIP shape detected");

const parsed = api.parseInviteIcs(REQUEST);
assert(parsed, "METHOD:REQUEST must parse");
assert.strictEqual(parsed.eventId, "6e4cd713-bc85-49ca-bf0e-45d03c0aa87b", "UID is the event id");
assert.strictEqual(parsed.title, "Quarterly review", "SUMMARY becomes the title");

// RFC 5545 folding: the UID continues on the next line with a leading space.
const folded = REQUEST.replace(
  "UID:6e4cd713-bc85-49ca-bf0e-45d03c0aa87b",
  "UID:6e4cd713-bc85-49ca-bf0e-\r\n 45d03c0aa87b"
);
assert.strictEqual(api.parseInviteIcs(folded).eventId, parsed.eventId, "folded UID unfolds");

// Negative: without the calendar part there is nothing to answer.
assert.strictEqual(
  api.invitationShape("Invitation: Quarterly review", []), null,
  "an Invitation: subject with no .ics part is not actionable"
);
assert.strictEqual(
  api.invitationShape("Lunch?", ["invite.ics"]), null,
  "a random message carrying an .ics attachment is not an invitation"
);

// Negative: a cancellation is information only.
assert.strictEqual(
  JSON.stringify(api.invitationShape("Cancelled: Quarterly review", ["invite.ics"])),
  JSON.stringify({ kind: "cancelled", ics: "invite.ics" }),
  "cancellations are recognised and get no RSVP"
);

// Negative: only METHOD:REQUEST may grow Accept/Maybe/Decline.
const reply = REQUEST.replace("METHOD:REQUEST", "METHOD:REPLY")
  .replace("PARTSTAT=NEEDS-ACTION", "PARTSTAT=ACCEPTED");
assert.strictEqual(api.parseInviteIcs(reply), null, "METHOD:REPLY is refused");
assert.strictEqual(api.parseInviteIcs(REQUEST.replace("METHOD:REQUEST", "METHOD:CANCEL")), null,
  "METHOD:CANCEL is refused");
assert.strictEqual(api.parseInviteIcs(REQUEST.replace(parsed.eventId, "not-a-uuid")), null,
  "a UID that is not one of our event ids is refused");

// Legacy plain-text shape keeps working.
assert.strictEqual(JSON.stringify(api.invitationShape("Meeting: Planning sync", [])),
  JSON.stringify({ kind: "meeting", ics: "" }), "legacy Meeting: shape still recognised");

// The RSVP is posted as the signed-in user.
assert.strictEqual(api.signedInAddress(window.getGBAccessToken()), "eric@example.com",
  "RSVP identity comes from the JWT email claim, lower-cased");

console.log("PASS imip-invite-parser: 16 assertions");
