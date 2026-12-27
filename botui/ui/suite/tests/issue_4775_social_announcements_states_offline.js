#!/usr/bin/env node
"use strict";
/* #4775 — an unavailable announcements API must not look like an empty list. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const source = read("botui/ui/suite/social/social.js");
const start = source.indexOf("window.showAnnouncements = function");
const end = source.indexOf("\n        function escapeHtml", start);
assert.ok(start >= 0 && end > start, "announcement loader is present");
const loader = source.slice(start, end);
assert.match(loader, /if\s*\(!response\.ok\)\s*throw/);
assert.match(loader, /if\s*\(!Array\.isArray\(posts\)\)\s*throw/);
assert.match(loader, /social-announcements-empty/);
assert.match(loader, /social-announcements-failed/);
assert.match(loader, /setAttribute\('role', 'status'\)/);
for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/suite-social.ftl`);
  for (const key of ["social-announcements-loading", "social-announcements-empty", "social-announcements-failed"]) {
    assert.strictEqual(catalog.split("\n").filter((line) => line.startsWith(`${key} =`)).length, 1,
      `${locale} has one ${key} entry`);
  }
}
console.log("issue 4775 announcements state contract: PASS");
