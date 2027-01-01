#!/usr/bin/env node
"use strict";
/*
 * #4662 — offline guard for the Office branch fixture object layout.
 * The fixture bytes, shares and stars must live in the dedicated sample user's
 * personal Drive (user-<id> / users/<id>/) rather than a branch bucket.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const office = read("botserver/crates/botsampledata/src/branch/common/office.rs");
const tests = read("botserver/crates/botsampledata/src/branch/common/office_object_tests.rs");
const docs = read("botbook/src/07-user-interface/apps/drive.md");

assert.match(office, /use crate::photos::\{object_key, user_bucket\}/,
  "Office fixture reuses the personal Drive bucket/key helpers");
assert.match(office, /scope\.user_id != SAMPLE_USER_ID/,
  "Office fixture bytes are limited to the dedicated sample user");
assert.match(office, /let bucket = user_bucket\(scope\.user_id\)/,
  "object storage uses the sample user's personal bucket");
assert.match(office, /let key = object_key\(scope\.user_id, path\)/,
  "object keys use the personal users/<id>/ prefix");
assert.match(office, /let file_path = object_key\(scope\.user_id, spec\.path\)/,
  "drive_files index rows use the personal object key for Recent and move");
assert.doesNotMatch(office, /sample-\{\}\.gborg|sample-\{suffix\}\.gborg/,
  "Office fixture navigation never writes to a branch bucket");
assert.match(office, /drive_shares[\s\S]*?let path = object_key\(scope\.user_id, spec\.path\)/,
  "share grants target the personal object key");
assert.match(office, /let path = object_key\(scope\.user_id, spec\.path\)[\s\S]*?drive_starred/,
  "starred rows target the personal object key");

assert.match(tests, /only_the_dedicated_sample_user_can_receive_office_objects/,
  "regression covers a wrong owner on the sample branch");
assert.match(tests, /only_the_dedicated_sample_branch_can_receive_office_objects/,
  "regression covers a non-sample branch");
assert.match(tests, /partial_object_failure_is_completed_by_retry/,
  "regression covers retry after partial object failure");
assert.match(tests, /existing_objects_are_not_overwritten/,
  "regression preserves user edits across enable");
assert.match(tests, /office_manifest_covers_every_file_row_with_real_office_bytes/,
  "regression checks all nine fixture paths and file signatures");

assert.match(docs, /## Sample Office fixtures/, "BotBook documents the Office fixture");
assert.match(docs, /retains the uploaded bytes/, "BotBook records disable byte retention");

const cli = read("botserver/crates/botsampledata/src/branch/cli.rs");
assert.match(cli, /if scope\.branch_id == SAMPLE_BRANCH_ID\s*&& report\.enabled[^\n]*"office"[^{}]*\{\s*match drive/,
  "only the dedicated sample branch attempts Office uploads after metadata seeding");

const platform = read("botserver/crates/botsampledata/src/branch/common/platform.rs");
assert.match(platform, /format!\("SAMPLE-ROOM-\{\}", branch_suffix\(branch\)\)/,
  "Meet room code is isolated by sample branch suffix");
for (const doc of ["botbook/src/07-user-interface/apps/sample.md",
  "botbook/src/07-user-interface/apps/meet.md", "UAT.md"]) {
  assert.match(read(doc), /SAMPLE-ROOM-<branch_suffix>/, `${doc} names the branch-scoped room code`);
}

console.log("issue 4662 Office Drive fixture layout: PASS");
