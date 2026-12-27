#!/usr/bin/env node
"use strict";
/* #4787 — future camera timestamps must not be presented as live footage. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/video/modules/20_camera_review.js"), "utf8");
const now = Date.parse("2026-12-27T12:00:00Z");
class FixedDate extends Date {
  constructor(...args) { super(...(args.length ? args : [now])); }
  static now() { return now; }
}
const window = {};
vm.runInNewContext(source, { window, Date: FixedDate, Number });
const review = window.GBVideoReview;
assert.equal(review.cameraState({ status: "online", last_seen: new Date(now + 1000).toISOString() }, false), "stale");
assert.equal(review.cameraState({ status: "online", last_seen: new Date(now - 89999).toISOString() }, false), "live");
assert.equal(review.cameraState({ status: "online", last_seen: new Date(now - 90000).toISOString() }, false), "stale");
assert.equal(review.cameraState({ status: "offline", recording: true, last_seen: new Date(now + 1000).toISOString() }, false), "recorded");
console.log("issue 4787 video future camera frame: PASS");
