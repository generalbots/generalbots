#!/usr/bin/env node
"use strict";
/* #4763 — the deterministic sample tenant has the real Photos flow fixture. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const repo = path.resolve(__dirname, "../../../..");
const read = (relative) => fs.readFileSync(path.join(repo, relative), "utf8");
const rust = read("botserver/crates/botsampledata/src/photos.rs");
const seedSocial = read("botserver/crates/botsampledata/src/db/seed_social.rs");
const driveSeed = read("botserver/crates/botsampledata/src/drive.rs");
const userScope = read("botserver/crates/botdrive/src/user_scope.rs");
const photosHtml = read("botui/ui/suite/photos/photos.html");
const editorHtml = read("botui/ui/suite/photos/photos-editor.html");

assert.equal((rust.match(/key: "sample-[a-z]+"/g) || []).length, 3, "server fixture has three photos");
assert.equal((rust.match(/mime: \"image\/png\"/g) || []).length, 3, "all fixture bytes are images");
assert.match(rust, /object_key\(user_id: Uuid, path: &str\)/, "fixture documents user-scoped keys");
assert.match(rust, /row_id\(branch_id: Uuid, key: &str\)/, "fixture documents deterministic row ids");
assert.match(seedSocial, /photos::PHOTO_FIXTURES/);
assert.ok(read("botserver/crates/botsampledata/src/db/seed.rs").includes('("photos", seed_photos)'));
const photoInsert = seedSocial.split("for photo in crate::photos::PHOTO_FIXTURES")[1].split(".execute(conn)")[0];
assert.match(photoInsert, /ON CONFLICT DO NOTHING/);
assert.doesNotMatch(photoInsert, /bot_id/, "migration 6.5.25 removed drive_files.bot_id");
assert.match(photoInsert, /indexed,\s+user_id, scope, branch_id, path/);
assert.match(photoInsert, /\$4, 'user', \$5, \$2, \$6, \$7/);
assert.match(photoInsert, /bind::<SqlUuid, _>\(s\.user_id\)\s*\.bind::<SqlUuid, _>\(s\.branch_id\)/);
assert.match(driveSeed, /let bucket = user_bucket\(SAMPLE_USER_ID\)/,
  "fixture uses the canonical user bucket helper");
assert.match(userScope, /const USER_BUCKET_PREFIX: &str = "user-"/);
assert.match(userScope, /format!\("\{USER_BUCKET_PREFIX\}\{limited\}"\)/);
assert.match(userScope, /format!\("users\/\{user_id\}\/"\)/);

assert.match(photosHtml, /modules\/10_sample_fixture\.js/);
assert.match(photosHtml, /id="photosGrid"/);
assert.match(photosHtml, /id="photosLightbox"/);
assert.match(photosHtml, /id="photosLbApply"/);
assert.match(editorHtml, /id="peBrightness"/);
assert.match(editorHtml, /id="peSaveBtn"/);
assert.match(editorHtml, /id="peSaveAsBtn"/);

const stored = new Map();
const listeners = Object.create(null);
const sampleUser = "70000000-0000-0000-0000-000000000010";
const window = {
  console,
  __GB_SESSION__: { is_authenticated: true, user_id: sampleUser },
  localStorage: {
    getItem(key) { return stored.has(key) ? stored.get(key) : null; },
    setItem(key, value) { stored.set(key, String(value)); },
  },
  addEventListener(name, fn) { (listeners[name] || (listeners[name] = [])).push(fn); },
  gbT(key, fallback) { return key === "photos-fixture-album" ? "Fixture Highlights" : fallback; },
};
const context = { window, console, Set, Object, Array, JSON, Date, Math };
vm.runInNewContext(read("botui/ui/suite/photos/modules/06_albums.js"), context);
vm.runInNewContext(read("botui/ui/suite/photos/modules/10_sample_fixture.js"), context);

listeners["gb:session:ready"].forEach((listener) => listener());
const key = `gb-photos-albums:${sampleUser}`;
const saved = JSON.parse(stored.get(key));
assert.equal(saved.albums.length, 1, "sample album is seeded once");
assert.equal(saved.albums[0].id, "album-sample-4763");
assert.equal(saved.albums[0].name, "Fixture Highlights", "album name is localized at seed time");
assert.deepEqual(saved.albums[0].members.map((member) => member.path), [
  `users/${sampleUser}/photos/sample-blue.png`,
  `users/${sampleUser}/photos/sample-orange.png`,
  `users/${sampleUser}/photos/sample-green.png`,
]);

listeners["gb:session:ready"].forEach((listener) => listener());
assert.equal(JSON.parse(stored.get(key)).albums.length, 1, "rerunning does not duplicate the album");

window.__GB_SESSION__ = { is_authenticated: true, user_id: "not-the-sample-user" };
listeners["gb:session:ready"].forEach((listener) => listener());
assert.equal(stored.has("gb-photos-albums:not-the-sample-user"), false,
  "fixture is not installed for another account");

for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/photos.ftl`);
  assert.equal((catalog.match(/^photos-fixture-album =/gm) || []).length, 1,
    `${locale} has one fixture album label`);
  assert.equal((catalog.match(/^photos-album-fixture-name =/gm) || []).length, 1,
    `${locale} has one sample album label`);
}

console.log("issue 4763 Photos fixture contract: PASS");
