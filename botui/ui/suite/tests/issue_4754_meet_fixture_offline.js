#!/usr/bin/env node
"use strict";

/* #4754 — deterministic Meet fixture, DB-backed rooms/participants/chat and
 * metadata-only recordings contract. Offline only.
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const fixture = read("botserver/crates/botsampledata/src/fixtures/meet.rs");
for (const marker of [
  "PLANNED_ROWS: usize = 22",
  "meeting_rooms",
  "scheduled_meetings",
  "meetings",
  "meeting_participants",
  "meeting_chat_messages",
  "meeting_polls",
  "meeting_recordings",
  "meeting_transcriptions",
  "GB4754 synthetic check-in A",
  "GB4754 synthetic check-in B",
  "Synthetic UAT: agenda is ready.",
  "Synthetic UAT: proceed with the sample agenda?",
  "Synthetic transcript: sample agenda reviewed.",
  "Synthetic transcript: ready recording reviewed.",
  "recording-ready",
  "transcript-ready",
  "meet_ready_media.webm",
  "'synthetic-metadata'",
  "'synthetic-ready'",
  "'ready'",
  "metadata_only",
  "ready_media",
  "seed_ready_media_object",
  "ON CONFLICT (id) DO NOTHING",
]) {
  assert.ok(fixture.includes(marker), "meet fixture misses " + marker);
}
for (const forbidden of ["reqwest", "http://", "https://", "smtp", "Command::new", "LiveKit", "Uuid::new_v4"]) {
  assert.ok(!fixture.includes(forbidden), "meet fixture must stay local/deterministic: " + forbidden);
}
const boot = read("botserver/crates/botsampledata/src/seed_all_apps/count.rs");
const branch = read("botserver/crates/botsampledata/src/branch/common/platform.rs");
assert.ok(boot.includes("crate::fixtures::meet::seed"));
assert.ok(boot.includes("crate::branch::row_id(s.branch_id, \"meet\", \"weekly-room\")"));
assert.ok(branch.includes("crate::fixtures::meet::seed"));
assert.ok(branch.includes("row.table, row.id"));
const inventory = read("botserver/crates/botsampledata/src/branch/inventory.rs");
const meetBlock = inventory.slice(inventory.indexOf('name: "meet"'), inventory.indexOf('name: "canvas"'));
assert.ok(/planned_rows: 28/.test(meetBlock));
for (const table of [
  "meeting_rooms", "meeting_participants", "meeting_recordings",
  "meeting_transcriptions", "meeting_chat_messages", "meeting_polls",
  "scheduled_meetings", "meetings", "meet_minutes", "minutes_actions",
]) {
  assert.ok(meetBlock.includes(`"${table}"`), "meet module owns " + table);
}
const layers = read("botserver/crates/botsampledata/src/branch/layers.rs");
for (const table of ["meeting_polls", "scheduled_meetings", "meetings", "meeting_transcriptions"]) {
  assert.ok(layers.includes(`"${table}"`), "meet layer includes " + table);
}
const store = read("botserver/crates/botsampledata/src/branch/store.rs");
for (const marker of [
  '"meeting_transcriptions"',
  '"meeting_chat_messages"',
  '"meeting_polls" => 0',
  '"meeting_rooms" => 3',
]) {
  assert.ok(store.includes(marker), "meet purge ranking misses " + marker);
}

const configure = read("botserver/crates/botmeet/src/configure.rs");
const chat = read("botserver/crates/botmeet/src/room_chat.rs");
const voice = read("botserver/crates/botmeet/src/voice_start.rs");
const polls = read("botserver/crates/botmeet/src/polls.rs");
assert.ok(configure.includes('"/api/meet/rooms/:id/messages"'));
assert.ok(configure.includes("get(room_chat::list_messages)"));
assert.ok(chat.includes("meeting_chat_messages"));
assert.ok(chat.includes("require_room_member"));
assert.ok(chat.includes("persisted_room_id"));
assert.ok(chat.includes("room_code = $1"));
assert.ok(voice.includes("persisted_rooms"));
assert.ok(voice.includes("meeting_participants"));
assert.ok(voice.includes("persisted_room_for_join"));
assert.ok(voice.includes("record_join_membership"));
assert.ok(voice.includes("ensure_room(&room.id"));
assert.ok(voice.includes("hx-post=\"/api/meet/rooms/{id}/join\" hx-swap=\"none\""));
assert.ok(polls.includes("meeting_polls"));
assert.ok(polls.includes("csrf") || read("botui/ui/suite/meet/modules/52_polls.js").includes("X-CSRF-Token"));

const roomJs = read("botui/ui/suite/meet/modules/30_room.js");
const recordingsJs = read("botui/ui/suite/meet/modules/60_recordings.js");
assert.ok(roomJs.includes("function loadChatHistory(roomId)"));
assert.ok(roomJs.includes("'/api/meet/rooms/' + encodeURIComponent(roomId) + '/messages'"));
assert.ok(roomJs.includes("await loadChatHistory(roomId)"));
assert.ok(recordingsJs.includes("var hasFile = Boolean(r.file_url || r.download_url);"));
assert.ok(recordingsJs.includes("if (ready && hasFile)"));
assert.ok(recordingsJs.includes("meet-call-transcript"));
const meetHtml = read("botui/ui/suite/meet/meet.html");
assert.ok(meetHtml.includes("30_room.js?v=10"));
assert.ok(meetHtml.includes("60_recordings.js?v=8"));

const doc = read("botbook/src/07-user-interface/apps/meet.md");
for (const marker of [
  "fixtures/meet.rs",
  "GB4754-<branch>-A",
  "GB4754-<branch>-B",
  "metadata-only recordings",
  "meet_ready_media.webm",
  "ready-media fixture",
  "/api/meet/rooms/:id/messages",
  "meeting_polls",
  "join_membership",
  "Lightpanda",
]) {
  assert.ok(doc.includes(marker), "BotBook Meet misses " + marker);
}
const sample = read("botbook/src/07-user-interface/apps/sample.md");
assert.ok(sample.includes("330 records"));
assert.ok(sample.includes("340"));
assert.ok(sample.includes("planned_rows` = 28"));
const uat = read("UAT.md");
assert.ok(uat.includes("330 common entries"));
assert.ok(uat.includes("GB4754-<suffix>-A/B"));
assert.ok(!/automations,\nvault secrets/.test(uat), "automations is no longer a blocked sample surface");
const manifest = read("security/assurance/suite-data-scope.toml");
assert.ok(manifest.includes("[fixture.evidence.meet]"));
assert.ok(manifest.includes("tracking_issue = 4754"));
assert.ok(manifest.includes('"meet",\n'));
const contract = read("issues/app-contracts/apps.toml");
const appBlock = contract.slice(contract.indexOf("[app.meet]"), contract.indexOf("[app.memory]"));
assert.ok(appBlock.includes('qa_fixture = "authored"'));
assert.ok(appBlock.includes("qa_fixture_issue = 4754"));
assert.ok(appBlock.includes("/api/meet/rooms/:id/messages"));
const collabFix = JSON.parse(read("scripts/tests/fixtures/issue_3060_office_collab_uat.json"));
assert.equal(collabFix.fixture_provider.seed_modules.meet.planned_rows, 28);
assert.ok(collabFix.fixture_provider.seed_modules.meet.tables.includes("meeting_polls"));

console.log("issue 4754 meet fixture, DB room/chat and recordings contract: PASS");
