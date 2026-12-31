"use strict";
const assert = require("node:assert/strict");
const test = require("node:test");
const read = path => require("node:fs").readFileSync(require.resolve(path), "utf8");
const html = read("../profile.html");

test("both Cloud profile field pairs collapse on narrow screens", () => {
  assert.equal(html.match(/class="profile-form-grid"/g).length, 2);
  assert.match(read("../css/cloud-responsive.css"),
    /@media \(max-width: 560px\)\s*\{\s*\.profile-form-grid \{ grid-template-columns: minmax\(0, 1fr\);/);
});

test("each profile input has a linked localized label and autocomplete purpose", () => {
  const fields = [...html.matchAll(/<input [^>]*id="([^"]+)"[^>]*>/g)];
  assert.equal(fields.length, 6);
  for (const [tag, id] of fields) {
    assert.match(tag, /autocomplete="(name|email|organization|current-password|new-password)"/);
    assert.match(html, new RegExp('<label for="' + id + '"[^>]*data-i18n="cloud-profile-'));
  }
});
