"use strict";

/* #4754 — Meet polls must send the CSRF token on POST and use complete
   meet-poll-* i18n keys that the static i18n gate can verify. */

const fs = require("fs");
const path = require("path");
const assert = require("assert");

const ROOT = path.join(__dirname, "..", "..", "..", "..");
const source = fs.readFileSync(
  path.join(ROOT, "botui/ui/suite/meet/modules/52_polls.js"), "utf8");
const locales = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];

assert.ok(source.includes('function csrfHeaders()'), "polls need a CSRF header helper");
assert.ok(source.includes("X-CSRF-Token"), "polls must send X-CSRF-Token");
assert.ok(source.includes("headers: csrfHeaders()"), "poll POST must use the CSRF headers");
assert.ok(!/t\("(?:title|create|refresh|empty|denied|error|question|first|second)"/.test(source),
  "poll translation calls must use full meet-poll-* keys");

for (const key of [
  "meet-poll-title", "meet-poll-question", "meet-poll-first", "meet-poll-second",
  "meet-poll-create", "meet-poll-refresh", "meet-poll-empty", "meet-poll-denied", "meet-poll-error",
]) {
  assert.ok(source.includes('t("' + key + '"') || source.includes('"' + key + '"'),
    "module must reference " + key);
  for (const locale of locales) {
    const catalog = fs.readFileSync(path.join(ROOT, "botlib/locales", locale, "meet.ftl"), "utf8");
    assert.ok(new RegExp("^" + key + "\\s*=", "m").test(catalog),
      locale + " is missing " + key);
  }
}

console.log("issue 4754 meet polls CSRF and i18n: PASS");
