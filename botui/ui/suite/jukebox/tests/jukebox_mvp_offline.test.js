"use strict";

// Deterministic offline regression for #4748: brief-driven song / instrumental
// / vocal variation payload normalization, idempotent library storage, export
// filenames and single-track playback guards. Runs with Node and synthetic
// audio/network objects; no browser, server or paid generation.
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const dir = path.join(__dirname, "..");
const helpersSource = fs.readFileSync(path.join(dir, "modules/01_helpers.js"), "utf8");
const studioHelpersSource = fs.readFileSync(path.join(dir, "modules/05_studio_helpers.js"), "utf8");
const playbackSource = fs.readFileSync(path.join(dir, "modules/04_playback.js"), "utf8");

let fetchCalls = [];
let reads = [];
let timers = [];

function resetNetwork() {
  fetchCalls = [];
  reads = [];
}

function resetStorage() {
  Object.keys(storage).forEach(function (key) { delete storage[key]; });
}

const storage = {};

const sandbox = {
  console: console,
  Promise: Promise,
  URL: {
    createObjectURL: function () { return "blob:jb-" + reads.length; },
    revokeObjectURL: function () {}
  },
  AbortController: function FakeAbortController() {
    let listeners = [];
    this.signal = {
      aborted: false,
      addEventListener: function (type, fn) { if (type === "abort") listeners.push(fn); },
      removeEventListener: function (type, fn) {
        const index = listeners.indexOf(fn);
        if (index !== -1) listeners.splice(index, 1);
      }
    };
    const signal = this.signal;
    this.abort = function () {
      if (signal.aborted) return;
      signal.aborted = true;
      listeners.slice().forEach(function (fn) { fn(); });
      listeners = [];
    };
  },
  setTimeout: function (fn, delay) {
    const id = timers.length + 1;
    timers.push({ id: id, fn: fn, delay: delay });
    return id;
  },
  clearTimeout: function (id) {
    timers = timers.filter(function (entry) { return entry.id !== id; });
  },
  localStorage: {
    getItem: function (key) { return Object.prototype.hasOwnProperty.call(storage, key) ? storage[key] : null; },
    setItem: function (key, value) { storage[key] = String(value); },
    removeItem: function (key) { delete storage[key]; }
  },
  sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
  fetch: function (url, options) {
    fetchCalls.push(String(url));
    return new Promise(function (resolve, reject) {
      reads.push({ url: String(url), options: options || {}, resolve: resolve, reject: reject });
    });
  }
};
sandbox.window = sandbox;
sandbox.globalThis = sandbox;
vm.createContext(sandbox);
vm.runInContext(helpersSource, sandbox, { filename: "01_helpers.js" });
vm.runInContext(studioHelpersSource, sandbox, { filename: "05_studio_helpers.js" });
vm.runInContext(playbackSource, sandbox, { filename: "04_playback.js" });

const HELPERS = sandbox.GBJukeboxHelpers;
const STUDIO_HELPERS = sandbox.GBJukeboxStudioHelpers;

function response(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(body || {}); },
    blob: function () { return Promise.resolve({ size: 8, type: "audio/wav" }); }
  };
}

async function settle(rounds) {
  const total = rounds || 40;
  for (let i = 0; i < total; i += 1) await Promise.resolve();
}

function findRead(fragment, fromIndex) {
  const start = fromIndex || 0;
  for (let i = start; i < reads.length; i += 1) {
    if (reads[i].url.indexOf(fragment) !== -1) return reads[i];
  }
  return null;
}

function makePlayer(overrides) {
  const state = Object.assign({
    genre: "ambient", highlighted: "ambient", stationActive: false,
    engineReady: true, engineState: "ready", fixture: false,
    queue: [], current: null, pending: null, objectUrl: null,
    sequence: 0, primed: false, token: 0, retryGenre: null,
    retrying: false, advancePromise: null, singleTrack: false
  }, overrides || {});
  const audio = {
    src: "", paused: true, ended: false, currentTime: 0, duration: 4,
    volume: 1, played: 0, pauseCalls: 0,
    play: function () { audio.paused = false; audio.played += 1; return Promise.resolve(); },
    pause: function () { audio.paused = true; audio.pauseCalls += 1; },
    removeAttribute: function (name) { if (name === "src") audio.src = ""; },
    load: function () {}
  };
  const ui = {
    status: { title: "", detail: "" }, statuses: [], buffers: [], messages: [],
    lastMessage: "", renders: 0, controls: 0, readyTracks: []
  };
  const deps = {
    state: state, audio: audio, GENRES: HELPERS.GENRES, BUFFER_TARGET: 2,
    t: function (key, fallback, params) {
      let text = fallback == null ? key : String(fallback);
      Object.keys(params || {}).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    apiFetch: HELPERS.apiFetch,
    audioBlob: HELPERS.audioBlob,
    createRequestScope: HELPERS.createRequestScope,
    buildPayload: HELPERS.buildPayload,
    apiUrl: function (url) { return HELPERS.withFixture(url, state.fixture); },
    trackFromResult: HELPERS.trackFromResult,
    trackDetail: HELPERS.trackDetail,
    setStatus: function (title, detail) {
      ui.status = { title: title, detail: detail };
      ui.statuses.push([title, detail]);
    },
    setBuffer: function (value) { ui.buffers.push(value); },
    renderQueue: function () { ui.renders += 1; },
    setControls: function () { ui.controls += 1; },
    showMessage: function (message) { ui.lastMessage = message; ui.messages.push(message); },
    updateGenreDisplay: function () {},
    saveGenre: function () {},
    closeGenreMenu: function () {},
    checkEngine: function () { return Promise.resolve(); },
    onTrackReady: function (track) { ui.readyTracks.push(track); }
  };
  const playback = sandbox.GBJukeboxPlayback.create(deps);
  return { state: state, audio: audio, ui: ui, deps: deps, playback: playback };
}

function scenarioBriefPayloadNormalization() {
  const song = STUDIO_HELPERS.normalizeBriefPayload({
    description: "  Bright   summer pop anthem ",
    lyrics: "  Sun on the water  ",
    duration: 9999
  });
  assert.strictEqual(song.mode, "song");
  assert.strictEqual(song.instrumental, false);
  assert.strictEqual(song.vocals, true);
  assert.strictEqual(song.brief, "Bright summer pop anthem");
  assert.strictEqual(song.prompt, "Bright summer pop anthem");
  assert.strictEqual(song.lyrics, "Sun on the water");
  assert.strictEqual(song.duration, 600);
  assert.strictEqual(song.title, "Bright summer pop anthem");
  assert.deepStrictEqual(STUDIO_HELPERS.normalizeBriefPayload(song), song, "normalization is idempotent");

  const instrumental = STUDIO_HELPERS.buildBriefPayload("  rainy   lofi ", "instrumental", {
    lyrics: "must be stripped", duration: 4
  });
  assert.strictEqual(instrumental.mode, "instrumental");
  assert.strictEqual(instrumental.instrumental, true);
  assert.strictEqual(instrumental.vocals, false);
  assert.strictEqual(instrumental.lyrics, "");
  assert.strictEqual(instrumental.brief, "rainy lofi");
  assert.strictEqual(instrumental.duration, 10);

  const variation = STUDIO_HELPERS.buildVariationPayload(
    { id: "track-a", title: "Sunny Days", path: "/a.wav", lyrics: "We are alive" },
    { brief: "", vocal_style: "soulful alto", duration: 90 }
  );
  assert.strictEqual(variation.mode, "vocal_variation");
  assert.strictEqual(variation.instrumental, false);
  assert.strictEqual(variation.vocals, true);
  assert.strictEqual(variation.vocal_variation, true);
  assert.strictEqual(variation.variation_of, "track-a");
  assert.strictEqual(variation.source_track_id, "track-a");
  assert.strictEqual(variation.vocal_style, "soulful alto");
  assert(variation.brief.indexOf("Vocal variation of Sunny Days") !== -1);
  assert.strictEqual(variation.title, "Sunny Days (Vocal Variation)");
  assert.deepStrictEqual(STUDIO_HELPERS.normalizeBriefPayload(variation), variation);

  const variedByFields = STUDIO_HELPERS.normalizeBriefPayload({
    kind: "vocal-variation",
    source_track_id: " fixture-track-1 ",
    prompt: "Soft R&B"
  });
  assert.strictEqual(variedByFields.mode, "vocal_variation");
  assert.strictEqual(variedByFields.variation_of, "fixture-track-1");
  assert.strictEqual(variedByFields.vocal_style, "expressive lead vocal");

  const track = HELPERS.trackFromResult(
    { audio_path: "/x.wav", title: "Song A", mode: "vocal_variation", instrumental: false, vocals: true, variation_of: "track-a", duration: 90 },
    { id: "pending-9", title: "Song A", genre: "jazz", mode: "vocal_variation", brief: "Soft R&B", lyrics: "hello", vocalStyle: "alto" },
    0
  );
  assert.strictEqual(track.mode, "vocal_variation");
  assert.strictEqual(track.instrumental, false);
  assert.strictEqual(track.vocals, true);
  assert.strictEqual(track.variationOf, "track-a");
  assert.strictEqual(track.brief, "Soft R&B");
  assert.strictEqual(track.lyrics, "hello");
  assert.strictEqual(track.duration, 90);
  assert.strictEqual(STUDIO_HELPERS.exportFilename({ title: '  My: Song / "Live" ', path: "/x.wav?x=1" }), "My- Song - -Live.wav");
  assert.strictEqual(STUDIO_HELPERS.exportFilename({ title: "Track", path: "/x.mp3" }), "Track.mp3");
}

function scenarioLibraryStoreAndExportHelpers() {
  resetStorage();
  const first = {
    id: "track-1", path: "/fixture/tone-0.wav", title: "Stored One", mode: "song",
    brief: "brief", lyrics: "words", fixture: true, duration: 4
  };
  let library = STUDIO_HELPERS.storeTrack(first);
  assert.strictEqual(library.length, 1);
  assert.strictEqual(library[0].mode, "song");
  library = STUDIO_HELPERS.storeTrack(Object.assign({}, first, { title: "Stored One Updated" }));
  assert.strictEqual(library.length, 1, "storing the same id is idempotent");
  assert.strictEqual(STUDIO_HELPERS.loadLibrary()[0].title, "Stored One Updated");
  assert.strictEqual(STUDIO_HELPERS.isTrackStored("track-1"), true);

  library = STUDIO_HELPERS.storeTrack({ id: "track-2", path: "/b.wav", title: "Second", mode: "vocal_variation", variation_of: "track-1" });
  assert.strictEqual(library.length, 2);
  assert.strictEqual(STUDIO_HELPERS.loadLibrary()[1].variationOf, "track-1");
  library = STUDIO_HELPERS.removeLibraryTrack("track-1");
  assert.strictEqual(library.length, 1);
  assert.strictEqual(STUDIO_HELPERS.isTrackStored("track-1"), false);
  assert.strictEqual(STUDIO_HELPERS.exportFilename({ title: "Stored One", path: "/fixture/tone-0.wav" }), "Stored One.wav");
}

async function scenarioPlayBriefTrackAndPlaybackGuard() {
  resetStorage();
  resetNetwork();
  const player = makePlayer();
  const track = {
    id: "studio-track-1", path: "/song.wav", title: "Brief Song", genre: "ambient",
    fixture: false, mode: "song", instrumental: false, vocals: true, meta: null
  };
  const playing = player.playback.playTrackNow(track);
  await settle();
  const audioRead = findRead("/api/jukebox/audio?path=%2Fsong.wav");
  assert(audioRead, "stored/song track audio is requested");
  audioRead.resolve(response(200, {}));
  await settle();
  await playing;
  assert.strictEqual(player.state.current.id, "studio-track-1");
  assert.strictEqual(player.state.singleTrack, true);
  assert.strictEqual(player.audio.played, 1);
  assert.strictEqual(player.audio.paused, false);
  assert(player.ui.status.detail.indexOf("SONG") !== -1, "song source label is shown");

  player.playback.stopStation();
  assert.strictEqual(player.state.stationActive, false);
  assert.strictEqual(player.audio.paused, true);
  await player.playback.togglePlayback();
  await settle();
  assert.strictEqual(player.state.stationActive, true);
  assert.strictEqual(player.state.singleTrack, true, "resuming a stopped single track does not start radio");
  assert.strictEqual(player.audio.played, 2);
  assert.strictEqual(fetchCalls.filter(function (url) { return url.indexOf("/api/jukebox/generate") !== -1; }).length, 0);
  player.playback.dispose();
  await settle();

  resetStorage();
  resetNetwork();
  const latePlayer = makePlayer();
  const late = latePlayer.playback.playTrackNow({ id: "late", path: "/late.wav", title: "Late", mode: "song" });
  await settle();
  const lateRead = findRead("/api/jukebox/audio?path=%2Flate.wav");
  assert(lateRead, "late track load started");
  latePlayer.playback.stopStation();
  lateRead.resolve(response(200, {}));
  await settle();
  await late;
  assert.strictEqual(latePlayer.state.current, null, "late single track cannot become current after Stop");
  assert.strictEqual(latePlayer.audio.played, 0);
  latePlayer.playback.dispose();
  await settle();
}

async function scenarioRadioJobNotifiesStoreCallback() {
  resetStorage();
  resetNetwork();
  const player = makePlayer();
  const generated = player.playback.generateNext();
  await settle();
  findRead("/api/jukebox/generate").resolve(response(200, { job_id: "job-store", status: "queued" }));
  await settle();
  await generated;
  const poll = player.playback.pollPending();
  await settle();
  findRead("/api/jukebox/jobs/job-store").resolve(response(200, {
    status: "succeeded",
    tracks: [{ audio_path: "/s.wav", title: "Stored Radio", duration: 4, mode: "instrumental" }]
  }));
  await settle();
  await poll;
  assert.strictEqual(player.ui.readyTracks.length, 1, "ready radio tracks notify the store callback once");
  assert.strictEqual(player.ui.readyTracks[0].title, "Stored Radio");
  player.playback.dispose();
  await settle();
}

(async function () {
  scenarioBriefPayloadNormalization();
  scenarioLibraryStoreAndExportHelpers();
  await scenarioPlayBriefTrackAndPlaybackGuard();
  await scenarioRadioJobNotifiesStoreCallback();
  console.log("jukebox MVP offline regression: PASS");
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : String(error));
  process.exitCode = 1;
});
