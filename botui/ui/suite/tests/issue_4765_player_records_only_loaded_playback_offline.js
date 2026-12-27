#!/usr/bin/env node
"use strict";
/* #4765 — playlist playback events are recorded only after the media load succeeds. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const source = fs.readFileSync(path.join(__dirname, "../player/modules/04_queue.js"), "utf8");
const start = source.indexOf("async function plQueuePlayAt(index) {");
const end = source.indexOf("\nfunction plPlayQueueIndex", start);
assert.ok(start >= 0 && end > start, "playlist play function remains present");
const item = { id: "item-1", media_path: "media/track.mp3", title: "Track", kind: "audio" };
const recorded = [];
let loadResult = false;
const context = {
  PL: { queue: [item], owner: "owner-1", queueIndex: -1 },
  plOwnerCanRender: () => true,
  plBaseName: (value) => value.split("/").pop(),
  plKindFor: () => "audio",
  plPlayEntry: async () => loadResult,
  plRecordPlayback: (value) => recorded.push(value.id),
};
vm.runInNewContext(source.slice(start, end) + "\nthis.playAt = plQueuePlayAt;", context);

(async () => {
  await context.playAt(0);
  assert.deepStrictEqual(recorded, [], "failed media load records no playback event");
  loadResult = true;
  await context.playAt(0);
  assert.deepStrictEqual(recorded, ["item-1"], "a successfully loaded playlist item records once");
  console.log("issue 4765 loaded-playback event: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
