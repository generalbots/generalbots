#!/usr/bin/env node
"use strict";
/* #4755 — transcript draft stays attached to its meeting and remains editable text. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../");
const fragment = fs.readFileSync(path.join(root, "botserver/crates/botuifragments/src/ui_fragments/minutes_app.rs"), "utf8");
const page = fs.readFileSync(path.join(root, "botui/ui/suite/minutes/minutes.js"), "utf8");
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

assert.match(fragment, /let meeting_id = t\.get\("meeting_id"\)/);
assert.match(fragment, /Uuid::parse_str\(meeting_id\)\.is_ok\(\)/);
assert.match(fragment, /data-meeting-id="\{meeting_id\}"/);
assert.doesNotMatch(fragment, /data-transcript=/);
assert.match(fragment, /meeting_id = htmx_escape\(meeting_id\)/);
assert.match(fragment, /content = htmx_escape\(&content\)/);
assert.match(page, /form\.elements\.meeting_id\.value = button\.dataset\.meetingId/);
assert.match(page, /button\.closest\("\.min-card"\)/);
assert.match(page, /form\.elements\.content\.value = transcript\.textContent/);
assert.match(page, /note\.textContent = minText\("minutes-draft-source"/);
assert.match(page, /id === "min-doc-modal"[\s\S]*sourceNote\.textContent = ""[\s\S]*sourceNote\.hidden = true/);
assert.match(page, /minutes-draft-title", "Meeting minutes: \{ \$meeting \}", \{ meeting:/);
assert.doesNotMatch(page, /data-minutes-draft-transcript[\s\S]{0,700}innerHTML/);
for (const locale of locales) {
  const text = fs.readFileSync(path.join(root, `botlib/locales/${locale}/minutes.ftl`), "utf8");
  for (const key of ["minutes-generate-draft", "minutes-draft-source", "minutes-draft-title"]) {
    assert.match(text, new RegExp(`^${key} = .+`, "m"), `${locale} has ${key}`);
  }
}

process.stdout.write("issue 4755 transcript draft UI checks: PASS\n");
