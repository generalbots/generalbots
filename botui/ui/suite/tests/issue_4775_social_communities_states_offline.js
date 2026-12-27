#!/usr/bin/env node
"use strict";
/* #4775 — community-list failures and malformed responses must not look empty. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const source = read("botui/ui/suite/social/social.js");
const start = source.indexOf("window.showCommunities = function");
const end = source.indexOf("\n        window.showAnnouncements = function", start);
assert.ok(start >= 0 && end > start, "community loader is present");
const loader = source.slice(start, end);
assert.match(loader, /if\s*\(!response\.ok\)/, "HTTP failures do not become empty community lists");
assert.match(loader, /Array\.isArray\(d\)/, "community response shape is validated");
for (const state of ["loading", "empty", "denied", "failed"]) {
  assert.match(loader, new RegExp(`social-communities-${state}`), `${state} state is rendered`);
}
assert.match(loader, /error\.status === 401 \|\| error\.status === 403/, "permission failures are distinguished");
assert.match(loader, /content\.replaceChildren\(socialStateMessage/, "states use accessible status messages");

for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/suite-social.ftl`);
  for (const state of ["loading", "empty", "denied", "failed"]) {
    const key = `social-communities-${state}`;
    assert.strictEqual(catalog.split("\n").filter((line) => line.startsWith(`${key} =`)).length, 1,
      `${locale} has one ${key} entry`);
  }
}
assert.match(read("botbook/src/07-user-interface/apps/social.md"),
  /Communities.*localized loading, empty, permission-denied and unavailable states/);
console.log("issue 4775 Social community states: PASS");
