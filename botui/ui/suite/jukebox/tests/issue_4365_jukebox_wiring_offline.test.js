"use strict";

/* #4365 — wiring regressions found during live UAT:
   - station transport listeners call deps.setControls()/deps.renderQueue() on
     audio play/pause/ended; the station factory must receive them or pause
     leaves the button saying PAUSE / NOW PLAYING.
   - fixture mode from the URL must survive a transient degraded health reply so
     Retry still asks the fixture engine.
   - a blocked blob: media URL (CSP default-src 'self' without media-src blob:)
     must fall back to the same-origin audio endpoint. */

const fs = require("fs");
const path = require("path");
const assert = require("assert");

const ROOT = path.join(__dirname, "..", "..", "..", "..", "..");
const page = fs.readFileSync(path.join(ROOT, "botui/ui/suite/jukebox/jukebox.js"), "utf8");
const playback = fs.readFileSync(path.join(ROOT, "botui/ui/suite/jukebox/modules/04_playback.js"), "utf8");

const stationStart = page.indexOf("window.GBJukeboxStation.create({");
const stationEnd = page.indexOf("var assistantHost", stationStart);
assert.ok(stationStart > 0 && stationEnd > stationStart, "station factory call exists");
const stationDeps = page.slice(stationStart, stationEnd);
assert.ok(stationDeps.indexOf("setControls: setControls,") !== -1,
  "station listeners receive setControls so pause/resume repaints");
assert.ok(stationDeps.indexOf("renderQueue: renderQueue,") !== -1,
  "station listeners receive renderQueue so pause/resume repaints");

assert.ok(/state\.fixture\s*=\s*fixtureMode\s*\|\|/.test(page),
  "URL fixture mode is preserved across a degraded health response");

assert.ok(playback.indexOf("function audioSourceUrl(path)") !== -1,
  "playback computes the same-origin audio endpoint");
assert.ok(playback.indexOf("function waitForAudioSource(request)") !== -1,
  "playback waits for media load/error before deciding to fall back");
assert.ok(playback.indexOf("audio.src = audioSourceUrl(track.path);") !== -1,
  "blocked blob audio falls back to the same-origin endpoint");

console.log("issue 4365 jukebox wiring/CSP fallback: PASS");
