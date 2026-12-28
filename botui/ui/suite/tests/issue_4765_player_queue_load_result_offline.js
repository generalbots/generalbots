#!/usr/bin/env node
"use strict";
/* #4765 — playlist playback propagates the actual media-load result. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const source = fs.readFileSync(path.join(__dirname, "../player/modules/04_queue.js"), "utf8");
const start = source.indexOf("async function plQueuePlayAt(index) {");
const end = source.indexOf("\nfunction plPlayQueueIndex", start);
assert.ok(start >= 0 && end > start, "playlist play function remains present");

const item = { id: "item-1", media_path: "media/track.mp3", title: "Track", kind: "audio" };
const attempts = [];
let loadResult = false;
const context = {
    PL: { queue: [item], owner: "owner-1", queueIndex: -1, playlist: { id: "playlist-1" } },
    plOwnerCanRender: () => true,
    plBaseName: (value) => value.split("/").pop(),
    plKindFor: () => "audio",
    plPlayEntry: async (entry, owner) => {
        attempts.push({ path: entry.path, playlistItemId: entry.playlistItemId, owner });
        return loadResult;
    },
};

vm.runInNewContext(source.slice(start, end) + "\nthis.playAt = plQueuePlayAt;", context);

(async () => {
    assert.strictEqual(await context.playAt(0), false, "failed media load is propagated");
    loadResult = true;
    assert.strictEqual(await context.playAt(0), true, "successful media load is propagated");
    assert.deepStrictEqual(attempts, [
        { path: "media/track.mp3", playlistItemId: "item-1", owner: "owner-1" },
        { path: "media/track.mp3", playlistItemId: "item-1", owner: "owner-1" },
    ], "playlist metadata and owner reach the playback loader");
    assert.strictEqual(context.PL.queueIndex, 0, "queue index is set before loading");
    console.log("issue 4765 playlist load result: PASS");
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
