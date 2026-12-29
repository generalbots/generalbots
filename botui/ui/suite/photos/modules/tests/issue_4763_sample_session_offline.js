"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const sample = "70000000-0000-0000-0000-000000000010";
const other = "other-user";
const otherKey = "gb-photos-albums:" + other;
const sampleKey = "gb-photos-albums:" + sample;
const original = JSON.stringify({ albums: [{ id: "private", name: "Private", members: [] }] });
const stored = new Map([[otherKey, original]]);
const ready = [];
const window = {
  __GB_SESSION__: { is_authenticated: true, user_id: other },
  addEventListener(event, callback) {
    if (event === "gb:session:ready") ready.push(callback);
  },
  localStorage: {
    getItem(key) { return stored.get(key) ?? null; },
    setItem(key, value) { stored.set(key, value); }
  }
};
function switchTo(user) {
  window.__GB_SESSION__ = { is_authenticated: true, user_id: user };
  ready.slice().forEach(callback => callback());
}

for (const file of ["06_albums.js", "10_sample_fixture.js"]) {
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "..", file), "utf8"), { window });
}
const albums = window.GBPhotosAlbums;
albums.init();
window.GBSession = { ready: Promise.resolve() };
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../../photos-session.js"), "utf8"),
  { window, document: {} });
const actions = [];
window.GBPhotosSession.watch({
  gbPhotosEditorBridge: { discard() { actions.push("discard"); } },
  gbPhotosLightbox: { close() { actions.push("close"); } }
}, () => actions.push("reload"));
switchTo(other);
assert.deepEqual(actions, [], "same user keeps the current edit");
assert.equal(stored.has(sampleKey), false);
switchTo(sample);
assert.deepEqual(actions, ["discard", "close", "reload"], "remove private editor state before reload");
assert.equal(albums.list().length, 1, "seed on the first sample session before a gallery refresh");
const saved = JSON.parse(stored.get(sampleKey)).albums[0];
assert.equal(saved.id, "album-sample-4763");
assert.deepEqual(saved.members.map(member => member.path),
  ["blue", "orange", "green"].map(color => `users/${sample}/photos/sample-${color}.png`));
albums.renameAlbum(saved.id, "My edits");
switchTo(other);
assert.equal(albums.list()[0].id, "private");
assert.equal(stored.get(otherKey), original);
switchTo(sample);
assert.equal(albums.list().length, 1);
assert.equal(albums.list()[0].name, "My edits");
console.log("issue 4763 Photos sample session: PASS");
