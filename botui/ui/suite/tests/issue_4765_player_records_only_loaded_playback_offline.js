#!/usr/bin/env node
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const modules = ["01_state", "03_playback", "03b_transport", "04_queue", "05_playlists"];
const app = vm.createContext({ window: {}, AbortController, URL, Blob });
for (const file of modules) {
    vm.runInContext(fs.readFileSync(path.join(__dirname, "../player/modules", file + ".js"), "utf8"), app);
}
const state = vm.runInContext("PL", app);
const track = { id: "t", media_path: "music/clip.mp4", title: "Demo" };
const list = { id: "p", items: [track] };
const events = [];
const noop = () => {};
let denied = true;
let downloads = 0;
let preview;
state.owner = {};
state.playlist = list;
Object.assign(app, {
    plOwnerCanRender: owner => owner === state.owner,
    plJson: async (url, options) => {
        if (url === "/api/player/playbacks") {
            events.push(JSON.parse(options.body));
            return;
        }
        if (denied) throw new Error("403");
        return list;
    },
    plFetch: async () => {
        downloads++;
        return { ok: true, blob: async () => new Blob(["fixture"]) };
    },
    plElement: () => null, plRenderNext: noop, plSyncActions: noop, plMarkCurrent: noop,
    plAnnounce: noop, plOffline: () => false, plResetStage: noop, plResetProgress: noop,
    plSyncControls: noop, plSaveCurrentPosition: noop, plShowError: message => assert.fail(message),
    plShowVideo: () => {
        state.player = { currentTime: 2.8, pause: noop, removeAttribute: noop, load: noop };
        app.plBindMedia(state.player);
    },
    plShowDocument: (_, title) => { preview = title; },
});

(async () => {
    assert.equal(app.plIsPlayable(track), true, "use the MP4 path despite a custom title");
    await app.plPlayPlaylist("p");
    assert.equal(downloads, 0, "denied refresh must not play cached items");
    denied = false;
    const fetchMedia = app.plFetch;
    app.plFetch = async () => { throw new Error("download failed"); };
    app.plShowError = message => assert.equal(message, "download failed");
    assert.equal(await app.plPlayPlaylist("p"), false);
    assert.deepEqual(events, [], "failed download records nothing");
    app.plFetch = fetchMedia;
    app.plShowError = message => assert.fail(message);
    await app.plPlayPlaylist("p");
    assert.equal(downloads, 1);
    assert.deepEqual(events, [], "download alone is not playback");
    state.player.onplay();
    state.player.onplay();
    assert.deepEqual(events, [{
        playlist_id: "p", item_id: "t", media_path: track.media_path,
        event_type: "play", position_seconds: 2,
    }]);
    state.player.onpause();
    state.player.onplay();
    assert.deepEqual(events.map(e => e.event_type), ["play", "pause", "resume"]);
    app.plRecordPlaybackEvent({ path: "other/clip.mp4", name: "clip.mp4" }, "play", 0);
    assert.equal(events.at(-1).item_id, null, "same filename in another folder is unrelated");
    list.items = [{ id: "d", title: "Guide", media_path: "docs/guide.pdf" }];
    await app.plPlayPlaylist("p");
    assert.equal(preview, "Guide");
    assert.equal(events.at(-1).item_id, "d");
    app.plStopPlayback();
    console.log("issue 4765 playlist playback events: PASS");
})().catch(error => {
    console.error(error);
    process.exitCode = 1;
});
