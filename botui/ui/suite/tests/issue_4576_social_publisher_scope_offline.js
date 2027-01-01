#!/usr/bin/env node
"use strict";
/* #4576 — the native Social composer keeps its community scope while the
 * shared external publishing panel is documented and mounted beside it. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const composer = read("botui/ui/suite/social/social-inline.js");
assert.match(composer, /data-i18n="social-publisher-scope"/,
  "composer exposes the localized publisher scope note");
assert.match(composer, /social-publisher-scope">This composer publishes to General Bots communities\. External social channels are not available here\./,
  "fallback text accurately describes the inline composer");
const html = read("botui/ui/suite/social/social.html");
assert.ok(html.indexOf("publishing-client.js") < html.indexOf("social-publishing.js"),
  "Social loads the shared publishing client before its mount");
assert.match(html, /src="\/suite\/social\/social-publishing\.js(\?v=\d+)?"/,
  "Social mounts the shared external publishing panel");

const docs = read("botbook/src/07-user-interface/apps/social.md");
assert.match(docs, /The inline composer posts only to General Bots communities/,
  "BotBook records the inline composer boundary");
assert.match(docs, /\*\*Publish to destinations\*\* panel beside the inline composer/,
  "BotBook documents the shared external publishing panel");
assert.match(docs, /Each destination gets its own receipt/,
  "BotBook explains per-destination receipts");
assert.match(docs, /retry only a failed destination/,
  "BotBook explains retry isolation");
assert.doesNotMatch(docs, /No external social-channel publishing in this composer/,
  "stale blanket no-external wording is removed");

for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/suite-social.ftl`);
  assert.strictEqual(catalog.split("\n").filter((line) => line.startsWith("social-publisher-scope =")).length, 1,
    `${locale} has one social-publisher-scope entry`);
}
console.log("issue 4576 Social publisher scope: PASS");
