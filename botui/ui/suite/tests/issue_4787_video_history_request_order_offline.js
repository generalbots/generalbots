#!/usr/bin/env node
"use strict";
/* #4787 — stale clip-history pages must not overwrite a newer refresh. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const source = read("botui/ui/suite/video/modules/10_image_to_video.js");
const start = source.indexOf("async function loadHistory(reset)");
const end = source.indexOf("\n  async function loadTemplates", start);
assert.ok(start >= 0 && end > start, "history loader is present");
const loader = source.slice(start, end);
assert.match(source, /let historyRequestSeq = 0;/, "history has a request generation");
assert.match(loader, /const request = \+\+historyRequestSeq;/, "each page request claims a generation");
assert.match(loader, /if \(request !== historyRequestSeq\) return;[\s\S]*?historyItems\.push/,
  "stale responses are ignored before merging results");
assert.match(loader, /catch \(err\) \{\s*if \(request !== historyRequestSeq\) return;/,
  "stale failures cannot replace the current status");
assert.match(loader, /const request = \+\+historyRequestSeq;\s*if \(reset\)[\s\S]*?historyOffset = 0;[\s\S]*?historyHasMore = false;/,
  "refresh resets pagination before fetching the replacement page");
if (fs.existsSync(path.join(root, "botbook/src/07-user-interface/apps/video.md"))) {
  assert.match(read("botbook/src/07-user-interface/apps/video.md"),
    /a slower\nin-flight page cannot append stale entries after that refresh/);
}
console.log("issue 4787 Video history request ordering: PASS");
