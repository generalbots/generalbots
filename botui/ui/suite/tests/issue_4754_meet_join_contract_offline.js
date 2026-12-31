#!/usr/bin/env node
"use strict";

/* #4754 — room-card Join must enter the existing Meet room UI, not replace
 * #meeting-room with the JSON participant response. The htmx branch returns
 * Hx-Trigger gb-meet-joined (which 30_room.js turns into enterMeeting()) and
 * the card button must not swap its response over #meeting-room. */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const voice = read("botserver/crates/botmeet/src/voice_start.rs");
const roomJs = read("botui/ui/suite/meet/modules/30_room.js");
const templates = read("botui/ui/suite/meet/meet-templates.js");
const polls = read("botui/ui/suite/meet/modules/52_polls.js");

assert.ok(voice.includes('hx-post="/api/meet/rooms/{id}/join" hx-swap="none"'),
  "room-card Join must not swap over #meeting-room");
assert.ok(!voice.includes('hx-target="#meeting-room" hx-swap="outerHTML"'),
  "room-card Join must not replace the full #meeting-room shell");
assert.ok(voice.includes("fn is_htmx_request"), "join handler must detect htmx requests");
assert.ok(voice.includes('"gb-meet-joined"') && voice.includes('"hx-trigger"'),
  "htmx join must emit gb-meet-joined via Hx-Trigger");
assert.ok(voice.includes("(StatusCode::OK, Json(serde_json::json!(participant)))"),
  "non-htmx JSON API contract must stay intact");

assert.ok(roomJs.includes("addEventListener('gb-meet-joined'") && roomJs.includes("window.enterMeeting()"),
  "Meet room JS must enter the room on gb-meet-joined");
assert.ok(roomJs.includes("meetingRoom.classList.remove('hidden')"),
  "enterMeeting reveals the existing full room shell");
assert.ok(templates.includes("meeting-room") && templates.includes("room-sidebar") &&
  templates.includes("minutes-btn"),
  "shell owns the full room, sidebar and minutes anchor");
assert.ok(polls.includes('"meeting-room"') && polls.includes('".room-sidebar"'),
  "polls panel mounts inside the preserved room sidebar");

console.log("issue 4754 meet join htmx contract: PASS");
