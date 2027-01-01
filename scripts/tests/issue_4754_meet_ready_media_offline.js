#!/usr/bin/env node
"use strict";
/*
 * #4754 — deterministic Meet ready-media/transcript fixture. Verifies the
 * recording row, saved transcript, webm fixture bytes, sample-branch object
 * seeding and docs. Offline only: no browser, server or network.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const fixture = read("botserver/crates/botsampledata/src/fixtures/meet.rs");
for (const marker of [
  "pub const PLANNED_ROWS: usize = 22;",
  "pub const READY_RECORDING_KEY: &str = \"recording-ready\";",
  "pub const READY_TRANSCRIPT_KEY: &str = \"transcript-ready\";",
  "pub const READY_MEDIA_FILE_NAME: &str = \"meet_ready_media.webm\";",
  "include_bytes!(concat!",
  "/../botmeet/fixtures/meet_ready_media.webm",
  "SAMPLE_BRANCH_ID",
  "seed_ready_media_object",
  "meet/recordings/{recording_id}.webm",
  "video/webm",
  "'synthetic-ready'",
  "/api/meet/rooms/{}/recordings/{}/file",
  "1, 'ready'",
  "ready_media",
  "Synthetic transcript: ready recording reviewed.",
]) {
  assert.ok(fixture.includes(marker), "meet ready fixture misses " + marker);
}
assert.ok(!fixture.includes("LiveKit"), "fixture must not require LiveKit");
assert.ok(!fixture.includes("reqwest") && !fixture.includes("https://"));

const mediaPath = path.join(
  ROOT,
  "botserver/crates/botmeet/fixtures/meet_ready_media.webm"
);
const bytes = fs.readFileSync(mediaPath);
assert.ok(bytes.length > 0 && bytes.length < 64 * 1024, "tiny synthetic WebM fixture");
assert.deepStrictEqual([...bytes.subarray(0, 4)], [0x1a, 0x45, 0xdf, 0xa3],
  "ready media starts with the EBML/WebM signature");

const drive = read("botserver/crates/botsampledata/src/drive.rs");
assert.ok(drive.includes("crate::fixtures::meet::seed_ready_media_object"));
assert.ok(drive.includes("SAMPLE_BRANCH_ID"));
const cli = read("botserver/crates/botsampledata/src/branch/cli.rs");
assert.match(cli, /scope\.branch_id == SAMPLE_BRANCH_ID[\s\S]*?module == "meet"[\s\S]*?seed_ready_media_object/);
assert.match(cli, /meet-media/);

const inventory = read("botserver/crates/botsampledata/src/branch/inventory.rs");
assert.match(inventory, /name: "meet"[\s\S]*?planned_rows: 28/);
const tests = read("botserver/crates/botsampledata/src/fixtures/tests.rs");
assert.ok(tests.includes("assert_eq!(MEET_PLANNED, 22);"));
assert.ok(tests.includes("meet::ready_media_bytes()"));

const doc = read("botbook/src/07-user-interface/apps/meet.md");
for (const marker of [
  "recording-ready",
  "transcript-ready",
  "meet_ready_media.webm",
  "ready-media fixture",
]) {
  assert.ok(doc.includes(marker), "Meet docs miss " + marker);
}
const sample = read("botbook/src/07-user-interface/apps/sample.md");
assert.ok(sample.includes("planned_rows` = 28"));
assert.ok(sample.includes("meet_ready_media.webm"));
const uat = read("UAT.md");
assert.ok(uat.includes("issue_4754_meet_ready_media_offline.js"));

console.log("issue 4754 Meet ready media/transcript fixture: PASS");
