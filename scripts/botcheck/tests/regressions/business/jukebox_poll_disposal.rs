//! Offline Rust regression for #4408: JukeBox overlapping job polls and
//! audio/source release on window disposal. Executes the shipped helper and
//! playback modules inside QuickJS with synthetic fetch/timer/audio objects;
//! no browser, Node, Python or server is started.

use std::env;
use std::fs;
use std::path::PathBuf;

use rquickjs::{Context, Runtime};

const HELPERS_JS: &str = include_str!("../../../../../botui/ui/suite/jukebox/modules/01_helpers.js");
const PLAYBACK_JS: &str = include_str!("../../../../../botui/ui/suite/jukebox/modules/04_playback.js");
const MAX_JOBS: usize = 200_000;

const SETUP_JS: &str = r#"
globalThis.window = globalThis;
var timerSeq = 0;
var timers = Object.create(null);
globalThis.setTimeout = function (fn, delay) {
  var id = ++timerSeq;
  timers[id] = { fn: fn, delay: delay };
  return id;
};
globalThis.clearTimeout = function (id) { delete timers[id]; };
function runTimers() {
  Object.keys(timers).forEach(function (key) {
    var entry = timers[key];
    delete timers[key];
    if (entry) entry.fn();
  });
}
globalThis.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
globalThis.localStorage = { getItem: function () { return null; }, setItem: function () {} };
var urlSeq = 0;
var activeUrls = Object.create(null);
globalThis.URL = {
  createObjectURL: function () {
    var url = "blob:jb-" + (++urlSeq);
    activeUrls[url] = true;
    return url;
  },
  revokeObjectURL: function (url) { delete activeUrls[url]; }
};
function activeUrlCount() { return Object.keys(activeUrls).length; }
function FakeAbortController() {
  var listeners = [];
  this.signal = {
    aborted: false,
    addEventListener: function (type, fn) { if (type === "abort") listeners.push(fn); },
    removeEventListener: function (type, fn) {
      var index = listeners.indexOf(fn);
      if (index !== -1) listeners.splice(index, 1);
    }
  };
  var signal = this.signal;
  this.abort = function () {
    if (signal.aborted) return;
    signal.aborted = true;
    listeners.slice().forEach(function (fn) { fn(); });
    listeners = [];
  };
}
globalThis.AbortController = FakeAbortController;
var fetchCalls = [];
var reads = [];
globalThis.fetch = function (url, options) {
  fetchCalls.push(String(url));
  return new Promise(function (resolve, reject) {
    reads.push({ url: String(url), options: options || {}, resolve: resolve, reject: reject });
  });
};
function response(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(body || {}); },
    blob: function () { return Promise.resolve({ size: 8, type: "audio/wav" }); }
  };
}
function assert(condition, message) {
  if (!condition) throw new Error("assertion failed: " + message);
}
async function settle(rounds) {
  var total = rounds || 40;
  for (var i = 0; i < total; i += 1) await Promise.resolve();
}
function resetNetwork() { fetchCalls = []; reads = []; }
function findRead(fragment, fromIndex) {
  var start = fromIndex || 0;
  for (var i = start; i < reads.length; i += 1) {
    if (reads[i].url.indexOf(fragment) !== -1) return reads[i];
  }
  return null;
}
function makePlayer() {
  var state = {
    genre: "ambient", highlighted: "ambient", stationActive: false,
    engineReady: true, engineState: "ready", queue: [], current: null,
    pending: null, objectUrl: null, sequence: 0, primed: false,
    token: 0, retryGenre: null, retrying: false, advancePromise: null
  };
  var audio = {
    src: "", paused: true, ended: false, currentTime: 0, duration: 60, volume: 1,
    played: 0, pauseCalls: 0,
    play: function () { audio.paused = false; audio.played += 1; return Promise.resolve(); },
    pause: function () { audio.paused = true; audio.pauseCalls += 1; },
    removeAttribute: function (name) { if (name === "src") audio.src = ""; },
    load: function () {}
  };
  var ui = { statuses: [], buffers: [], messages: [], renders: 0, controls: 0 };
  var deps = {
    state: state, audio: audio, GENRES: window.GBJukeboxHelpers.GENRES, BUFFER_TARGET: 2,
    t: function (key, fallback, params) {
      var text = fallback == null ? key : String(fallback);
      Object.keys(params || {}).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    apiFetch: window.GBJukeboxHelpers.apiFetch,
    audioBlob: window.GBJukeboxHelpers.audioBlob,
    createRequestScope: window.GBJukeboxHelpers.createRequestScope,
    buildPayload: window.GBJukeboxHelpers.buildPayload,
    trackFromResult: window.GBJukeboxHelpers.trackFromResult,
    trackDetail: window.GBJukeboxHelpers.trackDetail,
    setStatus: function (title, detail) { ui.statuses.push([title, detail]); },
    setBuffer: function (value) { ui.buffers.push(value); },
    renderQueue: function () { ui.renders += 1; },
    setControls: function () { ui.controls += 1; },
    showMessage: function (message) { ui.messages.push(message); },
    updateGenreDisplay: function () {},
    saveGenre: function () {},
    closeGenreMenu: function () {},
    checkEngine: function () { return Promise.resolve(); }
  };
  var playback = window.GBJukeboxPlayback.create(deps);
  return { state: state, audio: audio, ui: ui, playback: playback };
}
"#;
const SCENARIO_JS: &str = r#"
async function scenarioOverlap() {
  resetNetwork();
  var player = makePlayer();
  await player.playback.pollPending();
  assert(fetchCalls.length === 0, "idle poll performs no job read");
  var generated = player.playback.generateNext();
  await settle();
  assert(fetchCalls.length === 1 && fetchCalls[0].indexOf("/api/jukebox/generate") !== -1,
    "generate starts one job");
  findRead("/api/jukebox/generate").resolve(response(200, { job_id: "job-a", status: "queued" }));
  await settle();
  await generated;
  assert(player.state.pending && player.state.pending.job_id === "job-a", "pending job recorded");
  resetNetwork();
  var first = player.playback.pollPending();
  var second = player.playback.pollPending();
  var third = player.playback.pollPending();
  await settle();
  assert(fetchCalls.length === 1 && fetchCalls[0].indexOf("/api/jukebox/jobs/job-a") !== -1,
    "slow job has at most one status request in flight");
  findRead("/api/jukebox/jobs/job-a").resolve(response(200, {
    status: "succeeded", tracks: [{ audio_path: "/a.wav", title: "Track A", duration: 60 }]
  }));
  await settle();
  await first; await second; await third;
  await settle();
  assert(player.state.pending === null, "ready job clears pending once");
  assert(player.state.queue.length === 1 && player.state.queue[0].title === "Track A",
    "ready track appears exactly once");
  assert(fetchCalls.length === 1, "no extra reads after completion");
  await player.playback.pollPending();
  assert(fetchCalls.length === 1, "idle poll after completion performs no reads");
  player.playback.dispose();
}
async function scenarioCancelSameJob() {
  resetNetwork();
  var player = makePlayer();
  var generated = player.playback.generateNext();
  await settle();
  findRead("/api/jukebox/generate").resolve(response(200, { job_id: "job-same", status: "queued" }));
  await settle();
  await generated;
  resetNetwork();
  var oldPoll = player.playback.pollPending();
  await settle();
  assert(fetchCalls.length === 1 && fetchCalls[0].indexOf("/api/jukebox/jobs/job-same") !== -1,
    "first poll for job-same started");
  var oldRead = reads[0];
  player.playback.stopStation();
  await settle();
  var nextGenerate = player.playback.generateNext();
  await settle();
  findRead("/api/jukebox/generate").resolve(response(200, { job_id: "job-same", status: "queued" }));
  await settle();
  await nextGenerate;
  resetNetwork();
  var newPoll = player.playback.pollPending();
  var skippedPoll = player.playback.pollPending();
  await settle();
  assert(fetchCalls.length === 1 && fetchCalls[0].indexOf("/api/jukebox/jobs/job-same") !== -1,
    "cancelled guard released for the newer job and skips the duplicate tick");
  var newRead = reads[0];
  oldRead.resolve(response(200, {
    status: "succeeded", tracks: [{ audio_path: "/old.wav", title: "Old Track", duration: 60 }]
  }));
  await settle();
  await oldPoll; await skippedPoll;
  await settle();
  assert(player.state.queue.length === 0, "old request cannot write queue");
  assert(player.state.pending && player.state.pending.job_id === "job-same",
    "old request leaves newer pending job");
  assert(player.ui.messages.length === 0, "old request cannot show an error or message");
  var duplicate = player.playback.pollPending();
  await settle();
  assert(fetchCalls.length === 1, "old completion did not unlock the newer flight guard");
  newRead.resolve(response(200, {
    status: "succeeded", tracks: [{ audio_path: "/new.wav", title: "New Track", duration: 60 }]
  }));
  await settle();
  await newPoll; await duplicate;
  await settle();
  assert(player.state.queue.length === 1 && player.state.queue[0].title === "New Track",
    "newer job resolves to one track");
  player.playback.dispose();
}
async function scenarioClosePendingReads() {
  resetNetwork();
  var pollPlayer = makePlayer();
  var generated = pollPlayer.playback.generateNext();
  await settle();
  findRead("/api/jukebox/generate").resolve(response(200, { job_id: "job-close", status: "queued" }));
  await settle();
  await generated;
  resetNetwork();
  var statusPoll = pollPlayer.playback.pollPending();
  await settle();
  assert(fetchCalls.length === 1, "status read pending before close");
  var delayedStatus = reads[0];
  pollPlayer.playback.dispose();
  await settle();
  var statusesBefore = pollPlayer.ui.statuses.length;
  var rendersBefore = pollPlayer.ui.renders;
  var messagesBefore = pollPlayer.ui.messages.length;
  var playedBefore = pollPlayer.audio.played;
  delayedStatus.resolve(response(200, {
    status: "succeeded", tracks: [{ audio_path: "/stale.wav", title: "Stale Track", duration: 60 }]
  }));
  await settle();
  await statusPoll;
  await settle();
  assert(pollPlayer.state.queue.length === 0, "delayed status cannot write queue after close");
  assert(pollPlayer.ui.statuses.length === statusesBefore, "delayed status cannot write status after close");
  assert(pollPlayer.ui.renders === rendersBefore, "delayed status cannot rerender queue after close");
  assert(pollPlayer.ui.messages.length === messagesBefore, "delayed status cannot show message after close");
  assert(pollPlayer.audio.played === playedBefore, "delayed status cannot start playback after close");
  assert(fetchCalls.length === 1, "closed instance performs no further status reads");
  await pollPlayer.playback.pollPending();
  assert(fetchCalls.length === 1, "closed poll is a no-op");
  var savedAbortController = globalThis.AbortController;
  globalThis.AbortController = undefined;
  resetNetwork();
  var fallbackPlayer = makePlayer();
  fallbackPlayer.state.queue = [{ id: "track-fb", path: "/fb.wav", title: "Fallback", genre: "ambient", meta: null }];
  var ready = fallbackPlayer.playback.playNextReady();
  await settle();
  assert(fetchCalls.length === 1 && fetchCalls[0].indexOf("/api/jukebox/audio") !== -1,
    "audio download starts once");
  reads[0].resolve(response(503, { detail: "retry me" }));
  await settle();
  assert(Object.keys(timers).length === 1, "fallback retry scheduled once after server failure");
  fallbackPlayer.playback.dispose();
  await settle();
  await ready;
  await settle();
  assert(Object.keys(timers).length === 0, "dispose cancels the fallback retry timer");
  runTimers();
  await settle();
  assert(fetchCalls.length === 1, "abort starts no fallback audio download");
  assert(activeUrlCount() === 0 && fallbackPlayer.audio.src === "",
    "disposed fallback owns no audio source or blob URL");
  assert(fallbackPlayer.ui.messages.length === 0, "abort produces no error message");
  globalThis.AbortController = savedAbortController;
  resetNetwork();
  var audioPlayer = makePlayer();
  audioPlayer.state.queue = [{ id: "track-a", path: "/a.wav", title: "Audio A", genre: "ambient", meta: null }];
  var audioReady = audioPlayer.playback.playNextReady();
  await settle();
  assert(fetchCalls.length === 1, "audio read pending before close");
  var delayedAudio = reads[0];
  audioPlayer.playback.dispose();
  await settle();
  delayedAudio.resolve(response(200, {}));
  await settle();
  await audioReady;
  await settle();
  assert(activeUrlCount() === 0, "delayed audio cannot own a blob URL after close");
  assert(audioPlayer.audio.src === "" && audioPlayer.audio.played === 0,
    "delayed audio cannot attach or play after close");
  assert(fetchCalls.length === 1, "closed audio instance performs no fallback read");
}
async function scenarioCycles() {
  for (var cycle = 0; cycle < 5; cycle += 1) {
    resetNetwork();
    var player = makePlayer();
    player.state.genre = cycle % 2 === 0 ? "ambient" : "lofi";
    player.state.highlighted = player.state.genre;
    player.state.queue = [{
      id: "track-" + cycle, path: "/clip-" + cycle + ".wav",
      title: "Station " + cycle, genre: player.state.genre, meta: null
    }];
    var ready = player.playback.playNextReady();
    await settle();
    assert(reads.length >= 1 && reads[0].url.indexOf("/api/jukebox/audio") !== -1,
      "cycle " + cycle + " loads one pre-generated clip");
    reads[0].resolve(response(200, {}));
    await settle();
    await ready;
    await settle();
    assert(activeUrlCount() === 1 && player.state.objectUrl && player.audio.src === player.state.objectUrl,
      "cycle " + cycle + " owns exactly one blob URL");
    assert(player.audio.paused === false && player.audio.played === 1,
      "cycle " + cycle + " plays the clip");
    var readsBefore = fetchCalls.length;
    player.playback.dispose();
    player.playback.dispose();
    await settle();
    assert(activeUrlCount() === 0 && player.state.objectUrl === null && player.audio.src === "",
      "cycle " + cycle + " releases blob URL and audio source");
    assert(player.audio.paused === true, "cycle " + cycle + " pauses audio on close");
    assert(fetchCalls.length === readsBefore, "cycle " + cycle + " performs no reads after close");
    await player.playback.pollPending();
    assert(fetchCalls.length === readsBefore, "cycle " + cycle + " stops polling after close");
  }

  resetNetwork();
  var fresh = makePlayer();
  fresh.state.genre = "jazz";
  fresh.state.highlighted = "jazz";
  var generated = fresh.playback.generateNext();
  await settle();
  assert(fetchCalls.length === 1 && fetchCalls[0].indexOf("/api/jukebox/generate") !== -1,
    "new station requests a job");
  reads[0].resolve(response(200, { job_id: "job-fresh", status: "queued" }));
  await settle();
  await generated;
  resetNetwork();
  var poll = fresh.playback.pollPending();
  await settle();
  assert(fetchCalls.length === 1, "new station polls its job once");
  reads[0].resolve(response(200, {
    status: "succeeded", tracks: [{ audio_path: "/fresh.wav", title: "Fresh Track", duration: 60 }]
  }));
  await settle();
  await poll;
  await settle();
  assert(fresh.state.queue.length === 1 && fresh.state.queue[0].title === "Fresh Track",
    "new station playlist ready");
  resetNetwork();
  fresh.state.queue = [{
    id: "fresh-track", path: "/fresh.wav", title: "Fresh Track", genre: "jazz", meta: null
  }];
  var playReady = fresh.playback.playNextReady();
  await settle();
  assert(reads.length >= 1 && reads[0].url.indexOf("/api/jukebox/audio") !== -1,
    "new station loads audio");
  reads[0].resolve(response(200, {}));
  await settle();
  await playReady;
  await settle();
  assert(activeUrlCount() === 1 && fresh.audio.src.indexOf("blob:jb-") === 0 && fresh.audio.played === 1,
    "valid new station remains playable after five cycles");
  fresh.playback.dispose();
  await settle();
  assert(activeUrlCount() === 0, "final cleanup releases blob URL");
}
globalThis.__RESULT__ = "pending";
(async function () {
  try {
    await scenarioOverlap();
    await scenarioCancelSameJob();
    await scenarioClosePendingReads();
    await scenarioCycles();
    globalThis.__RESULT__ = "ok";
  } catch (error) {
    globalThis.__RESULT__ = "FAIL: " + (error && error.stack ? error.stack : String(error));
  }
})();
"#;
fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}
fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}
#[test]
fn jukebox_disposal_is_instance_scoped_and_aborts_audio_fallback() {
    let page = repo_file("botui/ui/suite/jukebox/jukebox.js");
    let playback = repo_file("botui/ui/suite/jukebox/modules/04_playback.js");
    let helpers = repo_file("botui/ui/suite/jukebox/modules/01_helpers.js");
    let html = repo_file("botui/ui/suite/jukebox/jukebox.html");
    assert_contains(&page, "offDispose = GBAppLifecycle.onDispose(key, disposeJukebox);", "binds one disposer to the owning instance");
    assert_contains(&page, "offDispose();", "disposer detaches its lifecycle hook");
    assert_contains(&page, "clearInterval(pollTimer); pollTimer = null;", "disposal stops the 3.5s poll interval");
    assert_contains(&page, "createRequestScope: HELPERS.createRequestScope,", "playback owns abortable requests");
    assert_contains(&playback, "function cancelFlights()", "poll cancellation releases the in-flight guard");
    assert_contains(&playback, "if (state.pending !== pending || token !== state.token) return;", "late poll results stay ignored");
    assert_contains(&playback, "if (token !== state.token) return", "late track loads stay ignored");
    assert_contains(&playback, "requests.abortAll();", "disposal aborts owned reads");
    assert_contains(&playback, "clearCurrentAudio();", "disposal reuses the audio release helper");
    assert_contains(&helpers, "function createRequestScope()", "helpers own request cancellation");
    assert_contains(&helpers, "if (isAbort(error, signal, cancel))", "abort detection covers fallback retries");
    assert_contains(&page, "playback.clearSession();", "session loss releases media");
    let version = html
        .split_once("jukebox/modules/04_playback.js?v=")
        .and_then(|(_, suffix)| suffix.split_once('"'))
        .and_then(|(value, _)| value.parse::<u32>().ok());
    assert!(version.is_some_and(|v| v >= 4), "playback must use cache version 4 or later");
}
#[test]
fn jukebox_polls_once_and_releases_audio_on_dispose() {
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let loaded = context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>(SETUP_JS)
            .map_err(|error| format!("load harness: {error}"))?;
        ctx.eval::<(), _>(HELPERS_JS)
            .map_err(|error| format!("load jukebox helpers: {error}"))?;
        ctx.eval::<(), _>(PLAYBACK_JS)
            .map_err(|error| format!("load jukebox playback: {error}"))?;
        ctx.eval::<(), _>(SCENARIO_JS)
            .map_err(|error| format!("run jukebox scenarios: {error}"))?;
        Ok(())
    });
    if let Err(error) = loaded {
        panic!("{error}");
    }
    context
        .with(|ctx| ctx.drain_jobs())
        .unwrap_or_else(|error| panic!("jukebox scenario raised an exception in a Promise job: {error}"));
    let result = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''"))
        .expect("read jukebox scenario result");
    assert_eq!(result, "ok");
}
