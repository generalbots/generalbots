#!/usr/bin/env node
"use strict";
/* #4763 — stale album cards must not report a successful rename. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const source = read("botui/ui/suite/photos/modules/06_albums.js");
const stored = new Map();
let writes = 0;
const store = {
  getItem(key) { return stored.has(key) ? stored.get(key) : null; },
  setItem(key, value) { writes += 1; stored.set(key, value); },
};
const window = { console: console };
vm.runInNewContext(source, { window, console });
const albums = window.GBPhotosAlbums;
albums.configure({ store, user: "photos-test-user" });
const album = albums.createAlbum("Trip", [{ path: "photos/one.jpg", name: "one.jpg" }]);
assert.ok(album, "fixture album is created");
const beforeMissingRename = writes;
assert.strictEqual(albums.renameAlbum("missing-album", "Renamed"), false,
  "missing album rename fails");
assert.strictEqual(writes, beforeMissingRename, "missing album rename does not write storage");
assert.strictEqual(albums.statusInfo().key, "photos-album-not-found", "a localized error is exposed");
assert.strictEqual(albums.renameAlbum(album.id, "Weekend"), true, "existing album rename still succeeds");
assert.strictEqual(albums.list()[0].name, "Weekend", "successful rename is persisted");

for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/photos.ftl`);
  assert.strictEqual(catalog.split("\n").filter((line) => line.startsWith("photos-album-not-found =")).length, 1,
    `${locale} has one stale-album message`);
}
console.log("issue 4763 Photos missing-album rename: PASS");
