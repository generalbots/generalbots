#!/usr/bin/env node
"use strict";
/* #4576 — the native Social composer must state its current destination scope. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const composer = read("botui/ui/suite/social/social-inline.js");
assert.match(composer, /data-i18n="social-publisher-scope"/,
  "composer exposes the localized publisher scope note");
assert.match(composer, /social-publisher-scope">This composer publishes to General Bots communities\. External social channels are not available here\./,
  "fallback text accurately describes this composer");

const docs = read("botbook/src/07-user-interface/apps/social.md");
assert.match(docs, /No external social-channel publishing in this composer/,
  "BotBook records the current publishing boundary");

for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/suite-social.ftl`);
  assert.strictEqual(catalog.split("\n").filter((line) => line.startsWith("social-publisher-scope =")).length, 1,
    `${locale} has one social-publisher-scope entry`);
}
console.log("issue 4576 Social publisher scope: PASS");
