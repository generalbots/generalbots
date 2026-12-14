#!/usr/bin/env node
"use strict";

/*
 * #3520 — JukeBox: the highlighted station is separate from the one playing,
 * the last requested stream wins, a failure offers retry without lying about
 * Now playing, volume/selection return without autoplay and Chat only gets the
 * selected genre/options. Offline contract checks over committed code.
 *
 * Run: node botui/ui/suite/tests/issue_3520_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const html = read("botui/ui/suite/jukebox/jukebox.html");
const app = read("botui/ui/suite/jukebox/jukebox.js");
const helpers = read("botui/ui/suite/jukebox/modules/01_helpers.js");
const station = read("botui/ui/suite/jukebox/modules/02_station.js");
const playback = read("botui/ui/suite/jukebox/modules/04_playback.js");
const assistant = read("botui/ui/suite/jukebox/modules/03_assistant.js");

/* ── Highlighted station vs actually playing ─────────────────────────── */
check(app.includes("highlighted: savedGenre") && app.includes("stationActive: false") &&
  app.includes("current: null"),
  "the highlighted station is separate from the active/playing station");
check(helpers.includes("function nowPlayingText(current, playing, stopped, t)") &&
  helpers.includes('"NOW PLAYING"') && helpers.includes('"PAUSED"') &&
  helpers.includes('"STOPPED"'),
  "Now playing distinguishes playing, paused and stopped");
check(app.includes("nowPlayingText(state.current") && app.includes("state.current.title"),
  "Now playing names the actual current track");
check(!app.includes("state.current = track") && playback.includes("state.current = track"),
  "Now playing changes only after a track is loaded");
check(html.includes("jukeboxPreview") && helpers.includes("function previewText(station, playing, active, t)") &&
  helpers.includes("keeps playing until you tune"),
  "choosing a station previews it before switching");

/* ── Keyboard selection is silent until activated ────────────────────── */
check(station.includes('event.key === "ArrowDown" || event.key === "ArrowUp"') &&
  station.includes("deps.highlightGenre(list[next].dataset.genre)"),
  "arrow keys only highlight a station");
check(station.includes('event.key === "Enter" || event.key === " "') &&
  station.includes("selectOption(chosen)"),
  "Enter/Space explicitly tunes the highlighted station");
check(station.includes("deps.tuneButton.addEventListener") &&
  station.includes("deps.activateGenre(state.highlighted)"),
  "the tune button activates the highlighted station");

/* ── Persistent play/pause, volume, current station and buffering ────── */
check(html.includes('id="jukeboxPlay"') && html.includes('id="jukeboxVolume"') &&
  html.includes('id="jukeboxVolumeDown"') && html.includes('id="jukeboxVolumeUp"'),
  "play/pause and volume stay visible");
check(html.includes('id="jukeboxTrackTitle"') && html.includes('id="jukeboxTrackStatus"'),
  "the current station and its status stay visible");
check(html.includes('id="jukeboxBuffer"') && app.includes("function setBuffer"),
  "buffering has its own persistent status");
check(playback.includes('setBuffer(t("jukebox-buffering", "BUFFERING")') &&
  playback.includes('t("jukebox-loading-track", "LOADING")'),
  "buffering and track loading are distinctly reported");
check(playback.includes("trackDetail(track)") && helpers.includes("function trackDetail(track)"),
  "real track metadata is shown when the engine reports it");

/* ── Only the last requested stream plays; failure is truthful ───────── */
check(playback.includes("var token = state.token") &&
  playback.includes("if (state.pending !== pending || token !== state.token) return") &&
  playback.includes("if (token !== state.token) return"),
  "late responses from an older station request are ignored");
check(app.includes("token: 0") && playback.includes("state.token += 1"),
  "every tune advances the request token");
check(playback.includes("state.retryGenre = requestedGenre") &&
  playback.includes("ENGINE UNAVAILABLE") && playback.includes("PRESS RETRY"),
  "a failed station offers retry without claiming a track");
check(!app.includes("state.current = track") && playback.includes("state.current = track"),
  "a failure does not replace Now playing");
check(playback.includes("function retryStation()") &&
  playback.includes("state.retryGenre || state.highlighted || state.genre"),
  "retry resumes the failed/highlighted station deliberately");
check(html.includes('id="jukeboxRetry"'), "a visible retry control is offered");

/* ── Restore volume/selection without autoplay; explicit stop ────────── */
check(helpers.includes("VOLUME_KEY") && helpers.includes("function loadVolume()") &&
  helpers.includes("function saveVolume(value)"),
  "volume is stored and restored");
check(app.includes("applyVolume(loadVolume(), false)"),
  "the stored volume is applied without starting playback");
check(helpers.includes("function loadGenre") && helpers.includes("function saveGenre"),
  "the selected station is stored and restored");
check(app.includes("stationActive: false") && !/autoplay\s*=\s*true/.test(app),
  "reopening restores selection without forcing autoplay");
check(playback.includes("function stopStation()") &&
  app.includes("stopStation: function ()") && html.includes('id="jukeboxStop"'),
  "Stop is an explicit control and stops playback");

/* ── Contextual Chat: genre/options only, no history or stream URLs ──── */
check(html.includes("/suite/js/entity-chat.js") && html.includes("/suite/css/entity-chat.css"),
  "JukeBox uses the shared Assistant/Chat style");
check(assistant.includes("window.GBEntityChat.attach") &&
  app.includes('"Suggest a station for this activity"'),
  "the requested station question is offered");
check(helpers.includes("function chatContext(station, options, t)") &&
  helpers.includes("Selected station: {station}. Supported stations: {stations}."),
  "the context carries only the selected genre and supported options");
check(app.includes("selectionContext()") && app.includes("chatContext(chosen.label, HELPERS.genreOptions(), t)"),
  "the context follows the highlighted station");
check(!/localStorage|history|streamUrl|audio\.src|blob:/i.test(
  helpers.split("function chatContext")[1].split("function previewText")[0]),
  "listening history and stream addresses stay out of the Chat context");
check(assistant.includes("recheck: config.recheck") &&
  !/sendMessage\s*\(|\.send\s*\(/.test(assistant),
  "access is rechecked and nothing is sent automatically");

/* ── Assistant style, touch, focus and narrow windows ────────────────── */
check(!/(^|[^.\w$])alert\s*\(/.test(app + playback + station),
  "JukeBox uses inline status, not a blocking alert");
check(html.includes('type="button"') && station.includes("addEventListener"),
  "station commands are real buttons, usable by touch");
check(app.includes("assistantHost") && html.includes('id="jukeboxAssistant"'),
  "the contextual Chat lives in a named host");
check(read("botui/ui/suite/jukebox/jukebox.css").includes("@media"),
  "the player has narrow-window rules");

console.log("issue_3520_offline: " + passed + " checks passed");
