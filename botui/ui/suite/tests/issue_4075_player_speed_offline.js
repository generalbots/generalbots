#!/usr/bin/env node
"use strict";

const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const player = path.resolve(__dirname, "../player/modules");
const nodes = {};
function node(extra) {
  return Object.assign({
    classList: { add() {}, remove() {}, toggle() {} },
    setAttribute() {},
    removeAttribute() {},
    textContent: "",
    value: "",
    disabled: false,
  }, extra || {});
}
nodes["audio-player"] = node();
nodes["video-player"] = node();
nodes["audio-element"] = node({ play() {}, pause() {}, load() {} });
nodes["video-element"] = node({ play() {}, pause() {}, load() {} });
nodes["playback-controls"] = node();
nodes["speed-select"] = node({ value: "1" });
nodes["btn-prev"] = node();
nodes["btn-next"] = node();
nodes["play-pause-btn"] = node();
nodes["btn-mute"] = node();
nodes["volume-slider"] = node();
const sandbox = {
  console,
  URL,
  document: {
    getElementById(id) { return nodes[id] || null; },
    querySelectorAll() { return []; },
  },
  window: {},
  plElement(id) { return nodes[id] || null; },
  plTr(key, fallback) { return fallback || key; },
  plResetStage() {},
  plResetProgress() {},
  plUpdateCaptionsButton() {},
  plRestorePosition() {},
  plUpdateSeekAvailability() {},
  plFormatTime() { return "0:00"; },
  plAnnounce() {},
  plSaveCurrentPosition() {},
  plMaybeSavePosition() {},
  plClearPosition() {},
  plQueueStep() {},
  plShowError() {},
  plVolumeIcon() { return ""; },
  plRenderNowPlaying() {},
  plRenderNext() {},
  isFinite,
  PL: { current: null, queue: [], player: null, seekable: null, blobUrl: null, positionSavedAt: 0, playbackRate: 1 },
};
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(path.join(player, "03_playback.js"), "utf8"), sandbox);

sandbox.plSetSpeed("1.5");
assert.equal(sandbox.PL.playbackRate, 1.5, "speed selection is retained in player state");
sandbox.plShowAudio("blob:audio");
assert.equal(nodes["audio-element"].playbackRate, 1.5, "audio receives the retained speed");
sandbox.plShowVideo("blob:video");
assert.equal(nodes["video-element"].playbackRate, 1.5, "video receives the retained speed");
sandbox.plSetSpeed("1");
assert.equal(nodes["video-element"].playbackRate, 1, "active media follows a later speed change");
console.log("issue_4075_player_speed_offline: all checks passed");
