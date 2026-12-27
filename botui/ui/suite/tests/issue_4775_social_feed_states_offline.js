#!/usr/bin/env node
"use strict";
/* #4775 — feed failures and permission denials must not render as empty data. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const source = read("botui/ui/suite/social/social.js");
const start = source.indexOf("window.showFeed = function");
const end = source.indexOf("\n        window.showCommunities = function", start);
assert.ok(start >= 0 && end > start, "feed loader is present");
const loader = source.slice(start, end);
assert.match(loader, /if\s*\(!response\.ok\)/, "HTTP failures do not become empty feed responses");
assert.match(loader, /Array\.isArray\(d\.posts\)/, "feed response shape is validated");
assert.match(loader, /social-feed-empty/);
assert.match(loader, /social-feed-denied/);
assert.match(loader, /social-feed-failed/);
assert.match(loader, /social-feed-loading/);
assert.match(source, /function socialStateMessage[\s\S]*?setAttribute\('role', 'status'\)[\s\S]*?setAttribute\('aria-live', 'polite'\)/,
  "feed status states are announced accessibly");

for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/suite-social.ftl`);
  for (const key of ["social-feed-loading", "social-feed-empty", "social-feed-denied", "social-feed-failed"]) {
    assert.strictEqual(catalog.split("\n").filter((line) => line.startsWith(`${key} =`)).length, 1,
      `${locale} has one ${key} entry`);
  }
}
assert.match(read("botbook/src/07-user-interface/apps/social.md"),
  /separate localized loading, empty, permission-denied and unavailable states/);
console.log("issue 4775 Social feed states: PASS");
