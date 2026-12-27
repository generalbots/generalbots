#!/usr/bin/env node
"use strict";
/* #4775 — a stale announcements response cannot replace the selected view. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const source = fs.readFileSync(path.join(__dirname, "../social/social.js"), "utf8");
const start = source.indexOf("window.showAnnouncements = function");
const end = source.indexOf("\n        function escapeHtml", start);
assert.ok(start >= 0 && end > start, "announcement view handler exists");
const handler = source.slice(start, end);
assert.match(handler, /var request = beginContentLoad\(content\)/,
  "announcements acquire content ownership before the request");
assert.match(handler, /return ownsContentLoad\(content, request\)/,
  "the handler checks that it still owns the current content view");
assert.equal((handler.match(/if\s*\(!isCurrent\(\)\)\s*return/g) || []).length, 2,
  "both stale success and stale failure responses are ignored");
console.log("issue 4775 Social announcement request ownership: PASS");
