"use strict";

// Deterministic offline regression for #4365: station tune/play buffering,
// pause/resume, Up-next reorder + Next ready, Stop late-result guards and
// unavailable-engine genre persistence + retry-once recovery. Runs with Node
// and synthetic audio/network objects; no browser, server or paid generation.
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const dir = path.join(__dirname, "..");
const helpersSource = fs.readFileSync(path.join(dir, "modules/01_helpers.js"), "utf8");
const playbackSource = fs.readFileSync(path.join(dir, "modules/04_playback.js"), "utf8");

let fetchCalls = [];
let reads = [];
let urlSeq = 0;
const activeUrls = new Set();
let timers = [];

function resetNetwork() {
  fetchCalls = [];
  reads = [];
}

function fakeUrl() {
  return {
    createObjectURL: function () {
      const url = "blob:jb-" + (++urlSeq); activeUrls.add(url); return url;
    },
    revokeObjectURL: function (url) { activeUrls.delete(url); }
  };
}

function FakeAbortController() {
  let listeners = [];
  this.signal = {
    aborted: false,
    addEventListener: function (type, fn) {
      if (type === "abort") listeners.push(fn);
    },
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
}

const sandbox = {
  console: console,
  Promise: Promise,
  URL: fakeUrl(),
  AbortController: FakeAbortController,
  setTimeout: function (fn, delay) {
    const id = timers.length + 1;
    timers.push({ id: id, fn: fn, delay: delay });
    return id;
  },
  clearTimeout: function (id) {
    timers = timers.filter(function (entry) { return entry.id !== id; });
  },
  localStorage: { getItem: function () { return null; }, setItem: function () {} },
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
vm.runInContext(playbackSource, sandbox, { filename: "04_playback.js" });

const HELPERS = sandbox.GBJukeboxHelpers;

function response(status, body) {
  return {
    ok: status >= 200 && status < 300, status: status,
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
    retrying: false, advancePromise: null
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
    lastMessage: "", renders: 0, controls: 0, checkEngineCalls: 0, savedGenre: null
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
    saveGenre: function () { ui.savedGenre = state.genre; },
    closeGenreMenu: function () {},
    checkEngine: function () { return Promise.resolve(); }
  };
  const playback = sandbox.GBJukeboxPlayback.create(deps);
  return { state: state, audio: audio, ui: ui, deps: deps, playback: playback };
}

function readyTrack(id, title, genre, fixture) {
  return { id: id, path: "/" + id + ".wav", title: title, genre: genre || "ambient", fixture: !!fixture, meta: null };
}

async function scenarioFixtureHelpers() {
  assert.strictEqual(HELPERS.wantsFixture("?app=jukebox&fixture=1"), true);
  assert.strictEqual(HELPERS.wantsFixture("?fixture=10"), false);
  assert.strictEqual(HELPERS.wantsFixture(""), false);
  assert.strictEqual(HELPERS.withFixture("/api/jukebox/health", true), "/api/jukebox/health?fixture=1");
  assert.strictEqual(HELPERS.withFixture("/api/jukebox/audio?path=x", true), "/api/jukebox/audio?path=x&fixture=1");
  assert.strictEqual(HELPERS.withFixture("/api/jukebox/health", false), "/api/jukebox/health");
  const track = HELPERS.trackFromResult(
    { audio_path: "/fixture/tone-0.wav", title: "Tone A", fixture: true },
    { id: "pending-1", title: "Tone A", genre: "jazz" }, 0
  );
  assert.strictEqual(track.fixture, true);

  resetNetwork();
  const player = makePlayer({ fixture: true, genre: "jazz", highlighted: "jazz" });
  const generated = player.playback.generateNext();
  await settle();
  assert(findRead("/api/jukebox/generate?fixture=1"), "fixture query is forwarded to generation");
  player.playback.dispose();
  await settle();
  void generated;
}

async function scenarioTunePlayBufferingAndPauseResume() {
  resetNetwork();
  const player = makePlayer();
  player.playback.activateGenre("jazz");
  assert.strictEqual(player.state.genre, "jazz");
  assert.strictEqual(player.state.highlighted, "jazz");
  assert.strictEqual(player.ui.savedGenre, "jazz");
  assert.strictEqual(player.state.stationActive, false);

  const play = player.playback.togglePlayback();
  await settle();
  assert.strictEqual(player.state.stationActive, true);
  assert.strictEqual(player.audio.played, 0, "audio waits while tracks are pending");
  assert(player.state.pending, "first job is pending");
  assert(player.ui.buffers[player.ui.buffers.length - 1].indexOf("BUFFERING") === 0,
    "pending station shows buffering");
  assert(player.ui.status.title.indexOf("JAZZ") !== -1, "deck reports the tuned station");
  const firstGenerate = findRead("/api/jukebox/generate");
  assert(firstGenerate, "generate request started");
  firstGenerate.resolve(response(200, { job_id: "job-a", status: "queued" }));
  await settle();
  await play;

  const pollA = player.playback.pollPending();
  await settle();
  const jobA = findRead("/api/jukebox/jobs/job-a");
  assert(jobA, "first job polled");
  jobA.resolve(response(200, {
    status: "succeeded",
    tracks: [{ audio_path: "/a.wav", title: "Jazz Radio 01", duration: 4, fixture: false }]
  }));
  await settle();
  const secondGenerate = findRead("/api/jukebox/generate", 1);
  assert(secondGenerate, "playlist reserve requests the second track");
  secondGenerate.resolve(response(200, { job_id: "job-b", status: "queued" }));
  await settle();
  await pollA;
  assert.strictEqual(player.state.queue.length, 1);
  assert.strictEqual(player.state.queue[0].title, "Jazz Radio 01");
  assert.strictEqual(player.audio.played, 0, "first track waits for the reserve");

  const pollB = player.playback.pollPending();
  await settle();
  const jobB = findRead("/api/jukebox/jobs/job-b");
  assert(jobB, "second job polled");
  jobB.resolve(response(200, {
    status: "succeeded",
    tracks: [{ audio_path: "/b.wav", title: "Jazz Radio 02", duration: 4 }]
  }));
  await settle();
  const audioLoad = findRead("/api/jukebox/audio?path=%2Fa.wav");
  assert(audioLoad, "ready track audio requested");
  audioLoad.resolve(response(200, {}));
  await settle();
  await pollB;
  assert.strictEqual(player.state.current && player.state.current.title, "Jazz Radio 01");
  assert.strictEqual(player.audio.played, 1);
  assert.strictEqual(player.audio.paused, false);
  assert(player.state.objectUrl && player.audio.src === player.state.objectUrl);
  assert.strictEqual(player.ui.status.title, "JAZZ RADIO 01", "title matches the playing track");
  assert(player.ui.status.detail.indexOf("JAZZ") !== -1, "station detail matches the playing track");
  assert(player.ui.buffers[player.ui.buffers.length - 1].indexOf("BUFFERING") === 0,
    "next pending track still reports buffering without replacing the title");

  const playingSrc = player.audio.src;
  const beforePlayed = player.audio.played;
  await player.playback.togglePlayback();
  assert.strictEqual(player.audio.paused, true);
  assert.strictEqual(player.state.current.title, "Jazz Radio 01");
  assert.strictEqual(player.audio.src, playingSrc);
  await player.playback.togglePlayback();
  await settle();
  assert.strictEqual(player.audio.paused, false);
  assert.strictEqual(player.state.current.title, "Jazz Radio 01");
  assert.strictEqual(player.audio.src, playingSrc, "resume keeps the same track blob");
  assert.strictEqual(player.audio.played, beforePlayed + 1);
  player.playback.dispose();
  await settle();
}

async function scenarioReorderAndNextReady() {
  resetNetwork();
  const player = makePlayer({
    stationActive: true, primed: true,
    queue: [readyTrack("b", "Track B", "ambient"), readyTrack("c", "Track C", "ambient")],
    current: readyTrack("a", "Track A", "ambient"),
    objectUrl: "blob:old"
  });
  player.audio.src = "blob:old";
  player.audio.paused = false;
  player.audio.played = 1;
  activeUrls.add("blob:old");

  assert.strictEqual(player.playback.queueTrackNext("c"), true);
  assert.deepStrictEqual(player.state.queue.map(function (track) { return track.id; }), ["c", "b"]);
  assert.strictEqual(player.state.current.id, "a", "current track keeps playing");
  assert.strictEqual(player.audio.src, "blob:old");
  assert.strictEqual(player.audio.played, 1);
  assert.strictEqual(player.audio.paused, false);

  const next = player.playback.playNextReady();
  await settle();
  assert.strictEqual(player.audio.paused, true, "previous track pauses when Next ready starts loading");
  const audioRead = findRead("/api/jukebox/audio?path=%2Fc.wav");
  assert(audioRead, "chosen front track audio requested");
  assert.strictEqual(findRead("/api/jukebox/audio?path=%2Fb.wav"), null, "other queued track not loaded");
  audioRead.resolve(response(200, {}));
  await settle();
  await next;
  assert.strictEqual(player.state.current.id, "c", "Next ready starts the chosen track");
  assert.notStrictEqual(player.audio.src, "blob:old");
  assert.strictEqual(player.audio.paused, false);
  assert.strictEqual(player.audio.played, 2, "only the chosen track starts");
  assert.deepStrictEqual(player.state.queue.map(function (track) { return track.id; }), ["b"]);
  assert.strictEqual(player.ui.status.title, "TRACK C");
  player.playback.dispose();
  await settle();
}

async function scenarioStopAndLateResults() {
  resetNetwork();
  const pendingPlayer = makePlayer();
  const startPromise = pendingPlayer.playback.togglePlayback();
  await settle();
  const generateRead = findRead("/api/jukebox/generate");
  assert(generateRead, "generate pending before Stop");
  pendingPlayer.playback.stopStation();
  assert.strictEqual(pendingPlayer.state.stationActive, false);
  assert.strictEqual(pendingPlayer.state.pending, null);
  assert.strictEqual(pendingPlayer.audio.paused, true);
  generateRead.resolve(response(200, { job_id: "job-late", status: "queued" }));
  await settle();
  await startPromise;
  assert.strictEqual(pendingPlayer.state.pending, null, "late generate cannot restore pending");
  assert.strictEqual(pendingPlayer.state.queue.length, 0);
  assert.strictEqual(pendingPlayer.audio.played, 0);
  pendingPlayer.playback.dispose();

  resetNetwork();
  const pollPlayer = makePlayer({ stationActive: true });
  const generated = pollPlayer.playback.generateNext();
  await settle();
  findRead("/api/jukebox/generate").resolve(response(200, { job_id: "job-stop", status: "queued" }));
  await settle();
  await generated;
  const poll = pollPlayer.playback.pollPending();
  await settle();
  const jobRead = findRead("/api/jukebox/jobs/job-stop");
  assert(jobRead, "poll pending before Stop");
  pollPlayer.playback.stopStation();
  jobRead.resolve(response(200, {
    status: "succeeded",
    tracks: [{ audio_path: "/late.wav", title: "Late Track", duration: 4 }]
  }));
  await settle();
  await poll;
  assert.strictEqual(pollPlayer.state.queue.length, 0, "late job result cannot fill queue after Stop");
  assert.strictEqual(pollPlayer.state.current, null);
  assert.strictEqual(pollPlayer.audio.played, 0, "late job result cannot restart audio");
  assert.strictEqual(pollPlayer.audio.paused, true);
  assert.strictEqual(pollPlayer.state.stationActive, false);
  pollPlayer.playback.dispose();

  resetNetwork();
  const loadPlayer = makePlayer({
    stationActive: true,
    queue: [readyTrack("late", "Late Load", "ambient")]
  });
  const next = loadPlayer.playback.playNextReady();
  await settle();
  const audioRead = findRead("/api/jukebox/audio?path=%2Flate.wav");
  assert(audioRead, "audio load pending before Stop");
  loadPlayer.playback.stopStation();
  audioRead.resolve(response(200, {}));
  await settle();
  await next;
  assert.strictEqual(loadPlayer.state.current, null, "late audio load cannot become current");
  assert.strictEqual(loadPlayer.audio.src, "", "late audio load cannot attach a source");
  assert.strictEqual(loadPlayer.audio.played, 0, "late audio load cannot play after Stop");
  resetNetwork();
  const laterPlay = loadPlayer.playback.togglePlayback();
  await settle();
  assert.strictEqual(loadPlayer.state.stationActive, true);
  assert(findRead("/api/jukebox/generate"), "later Play is an explicit new user action");
  loadPlayer.playback.dispose();
  await settle();
  void laterPlay;
}

async function scenarioBlobBlockedByCspFallsBackToSameOriginAudio() {
  resetNetwork();
  const player = makePlayer();
  const listeners = {};
  let loads = 0;
  player.audio.addEventListener = function (type, fn) {
    (listeners[type] = listeners[type] || []).push(fn);
  };
  player.audio.removeEventListener = function (type, fn) {
    const list = listeners[type] || [];
    const index = list.indexOf(fn);
    if (index !== -1) list.splice(index, 1);
  };
  player.audio.load = function () {
    loads += 1;
    const requested = player.audio.src;
    Promise.resolve().then(function () {
      const type = requested.indexOf("blob:") === 0 ? "error" : "loadedmetadata";
      (listeners[type] || []).slice().forEach(function (fn) { fn(); });
    });
  };
  player.state.queue = [readyTrack("csp", "CSP Track", "jazz")];
  const ready = player.playback.playNextReady();
  await settle();
  const audioRead = findRead("/api/jukebox/audio?path=%2Fcsp.wav");
  assert(audioRead, "audio preflight still requests the track");
  audioRead.resolve(response(200, {}));
  await settle(80);
  await ready;
  assert.strictEqual(loads, 2, "blocked blob source retries with the direct endpoint");
  assert.strictEqual(player.audio.src, "/api/jukebox/audio?path=%2Fcsp.wav",
    "same-origin audio URL is allowed by CSP default-src 'self'");
  assert.strictEqual(player.state.objectUrl, null, "blocked blob URL is released");
  assert.strictEqual(player.state.current && player.state.current.id, "csp");
  assert.strictEqual(player.audio.played, 1);
  assert.strictEqual(player.audio.paused, false);
  player.playback.dispose();
  await settle();
  assert.strictEqual(timers.length, 0, "fallback clears its source timeout");
}

async function scenarioUnavailableGenreAndRetryOnce() {
  resetNetwork();
  const player = makePlayer({ engineReady: false, engineState: "unavailable" });
  player.playback.activateGenre("jazz");
  assert.strictEqual(player.state.genre, "jazz", "genre selection persists offline");
  assert.strictEqual(player.state.highlighted, "jazz");
  assert.strictEqual(player.ui.savedGenre, "jazz");
  assert.strictEqual(player.state.retryGenre, "jazz", "chosen genre stays recoverable");
  assert.strictEqual(player.state.current, null);
  assert.strictEqual(player.ui.status.title, "ENGINE UNAVAILABLE");
  assert(player.ui.lastMessage.indexOf("Your station is preserved") !== -1);
  assert.strictEqual(fetchCalls.length, 0, "offline tune does not call the engine");
  await player.playback.togglePlayback();
  assert.strictEqual(player.state.retryGenre, "jazz");
  assert.strictEqual(fetchCalls.length, 0, "offline Play keeps the honest unavailable state");
  assert.strictEqual(player.audio.played, 0);

  player.deps.checkEngine = function () {
    player.ui.checkEngineCalls += 1;
    player.state.engineReady = true;
    player.state.engineState = "ready";
    return Promise.resolve();
  };
  const first = player.playback.retryStation();
  const second = player.playback.retryStation();
  await settle();
  assert.strictEqual(player.ui.checkEngineCalls, 1, "retry rechecks once and ignores a concurrent retry");
  const generateReads = reads.filter(function (read) {
    return read.url.indexOf("/api/jukebox/generate") !== -1;
  });
  assert.strictEqual(generateReads.length, 1, "recovery starts the station once");
  assert.strictEqual(player.state.genre, "jazz");
  assert.strictEqual(player.state.stationActive, true);
  assert.strictEqual(player.state.pending && player.state.pending.genre, "jazz");
  assert.strictEqual(player.audio.played, 0, "no overlapping playback before a track is ready");
  generateReads[0].resolve(response(200, { job_id: "job-recovered", status: "queued" }));
  await settle();
  await first;
  await second;
  assert.strictEqual(player.state.retryGenre, null, "retry is cleared after the station starts");
  assert.strictEqual(player.state.pending && player.state.pending.job_id, "job-recovered");
  player.playback.dispose();
  await settle();

  resetNetwork();
  const stillDown = makePlayer({ engineReady: false, engineState: "unavailable", retryGenre: "jazz" });
  stillDown.deps.checkEngine = function () {
    stillDown.state.engineReady = false;
    stillDown.state.engineState = "unavailable";
    return Promise.resolve();
  };
  await stillDown.playback.retryStation();
  assert.strictEqual(stillDown.state.stationActive, false);
  assert.strictEqual(stillDown.state.retryGenre, "jazz");
  assert.strictEqual(fetchCalls.length, 0, "retry while still offline does not start playback");
  stillDown.playback.dispose();
  await settle();
}

(async function () {
  await scenarioFixtureHelpers();
  await scenarioTunePlayBufferingAndPauseResume();
  await scenarioReorderAndNextReady();
  await scenarioStopAndLateResults();
  await scenarioBlobBlockedByCspFallsBackToSameOriginAudio();
  await scenarioUnavailableGenreAndRetryOnce();
  console.log("jukebox offline regression: PASS");
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : String(error));
  process.exitCode = 1;
});
