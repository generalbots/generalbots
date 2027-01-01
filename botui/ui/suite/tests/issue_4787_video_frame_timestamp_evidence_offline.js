#!/usr/bin/env node
"use strict";
/* #4787 — record metadata updates are not evidence that a camera produced a frame. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/video/modules/20_camera_review.js"), "utf8");
const window = {};
vm.runInNewContext(source, { window, Date });
const review = window.GBVideoReview;
const recent = new Date(Date.now() - 1000).toISOString();
assert.strictEqual(review.cameraState({ status: "online", updated_at: recent }, false), "stale",
  "metadata-only timestamp does not claim a live frame");
assert.strictEqual(review.lastConfirmed({ updated_at: recent }), "No confirmed frame",
  "metadata-only timestamp is not shown as a confirmed frame");
for (const field of ["last_seen", "last_frame_at", "last_confirmed_at"]) {
  assert.strictEqual(review.cameraState({ status: "online", [field]: recent }, false), "live",
    `${field} is accepted as explicit frame evidence`);
}
const videoDoc = path.join(root, "botbook/src/07-user-interface/apps/video.md");
if (fs.existsSync(videoDoc)) {
  assert.match(fs.readFileSync(videoDoc, "utf8"),
    /general `updated_at` timestamp does not prove that a frame arrived/);
}
console.log("issue 4787 Video frame timestamp evidence: PASS");
