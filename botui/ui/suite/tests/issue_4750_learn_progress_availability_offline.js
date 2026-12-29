#!/usr/bin/env node
"use strict";
/* #4750 — unavailable progress must not be presented as measured zero. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const app = read("botui/ui/suite/learn/learn-app.js");
const loaderStart = app.indexOf("async function loadProgress()");
const loaderEnd = app.indexOf("\n  function showModal", loaderStart);
assert.ok(loaderStart >= 0 && loaderEnd > loaderStart, "progress loader is present");
const loader = app.slice(loaderStart, loaderEnd);
assert.match(loader, /typeof data\.hours_learned === "number"/,
  "progress summary requires a numeric hours value");
assert.match(loader, /typeof data\.courses_completed === "number"/,
  "progress summary requires a numeric completed count");
assert.match(loader, /typeof data\.courses_in_progress === "number"/,
  "progress summary requires a numeric in-progress count");
assert.match(loader, /progressAvailable = Boolean\(hasSummary\)/,
  "failed or malformed responses stay unavailable");
assert.match(app, /progressAvailable \? Number\(progress\.hours_learned\)\.toFixed\(1\) : unavailable/,
  "hours are zero only after a valid response");
assert.match(app, /if \(!progressAvailable \|\| !Array\.isArray\(progress\.badges\)\)[\s\S]*?learn-app-status-unavailable/,
  "unavailable badges are distinct from an empty earned-badge list");

const html = read("botui/ui/suite/learn/learn-app.html");
assert.match(html, /id="la-stat-hours" data-i18n="learn-app-status-unavailable"/);
assert.match(html, /id="la-stat-completed" data-i18n="learn-app-status-unavailable"/);
for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/apps.ftl`);
  assert.strictEqual(catalog.split("\n").filter((line) => line.startsWith("learn-app-status-unavailable =")).length, 1,
    `${locale} has one unavailable label`);
}
assert.match(read("botbook/src/07-user-interface/apps/learn.md"),
  /actual zero is shown only after that\s+summary loads/);
console.log("issue 4750 Learn progress availability: PASS");
