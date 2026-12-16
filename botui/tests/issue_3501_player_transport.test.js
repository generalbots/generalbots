"use strict";

/*
 * #3501 — offline contract for the compact Player transport:
 *   - pointer/arrow/Home/End seeking, with a clear non-seekable state;
 *   - a reorder that never restarts playback;
 *   - a saved position restored on reopen and a clean missing-item skip;
 *   - the shared Chat handoff carrying only the media name and timestamp.
 *
 * Run: node botui/tests/issue_3501_player_transport.test.js
 */

const assert = require("assert");
const path = require("path");
const fs = require("fs");
const vm = require("vm");
const dom = require("./lib/apps_dom");

const SUITE = path.resolve(__dirname, "..", "ui", "suite");
const IDS = [
  "progressTrack", "seek-preview", "player-status", "video-element", "audio-element",
  "document-frame", "image-element", "progress-fill", "progress-handle", "current-time",
  "total-time", "file-duration", "btn-captions", "file-name", "file-type", "file-size",
  "playlist-items", "queue-now-playing", "player-next", "playlist-picker", "queue-banner",
  "empty-state", "empty-title", "empty-hint", "playback-controls",
];

function response(body) {
  const text = body === undefined ? "" : JSON.stringify(body);
  return { ok: true, status: 200, text: async () => text };
}

function loadTransport(options) {
  const opts = options || {};
  const document = dom.makeDocument({ readyState: "loading" });
  IDS.forEach((id) => document.register(id));
  document.register("progressTrack", "button");
  const storage = opts.storage || dom.memoryStorage();
  const calls = [];
  const fetchImpl = opts.fetch || (async () => response({}));
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {} },
    localStorage: storage,
    navigator: { onLine: true },
    URL: {
      createObjectURL: () => "blob:test",
      revokeObjectURL(url) { calls.push({ method: "revoke", url }); },
    },
    setTimeout(callback) { if (callback) callback(); return 0; },
    clearTimeout() {},
    fetch(url, init) {
      calls.push({ method: (init && init.method) || "GET", url: String(url), init: init || {} });
      return fetchImpl(String(url), init || {});
    },
    matchMedia() { return { matches: true }; },
    gbT(key, fallback, params) {
      let text = fallback === undefined ? key : String(fallback);
      Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
  };
  sandbox.window = sandbox;
  const context = vm.createContext(sandbox);
  [
    "player/modules/01_state.js",
    "player/modules/03b_transport.js",
    "player/modules/04_queue.js",
    "player/modules/03_playback.js",
    "player/modules/99_init.js",
  ].forEach((file) => dom.runIn(context, file));
  vm.runInContext("plBindProgress(); plBindSeekPreview(); plBindKeyboard();", context);
  return { context, sandbox, document, storage, calls };
}

function mediaStub(duration, currentTime) {
  return {
    duration,
    currentTime: currentTime || 0,
    volume: 0.5,
    muted: false,
    paused: true,
    pause() { this.paused = true; },
    play() { this.paused = false; },
    removeAttribute() {},
    load() {},
  };
}

async function pointerAndKeyboardSeek() {
  const app = loadTransport();
  const ctx = app.context;
  const track = app.document.getElementById("progressTrack");
  track.getBoundingClientRect = () => ({ left: 0, width: 200 });
  const media = mediaStub(100, 40);
  ctx.__media = media;
  vm.runInContext("PL.player = __media; PL.seekable = true;", ctx);

  track.dispatchEvent({ type: "pointerdown", clientX: 50, pointerId: 1, preventDefault() {} });
  assert.strictEqual(media.currentTime, 25, "pointerdown seeks to the clicked ratio");
  track.dispatchEvent({ type: "pointermove", clientX: 100, pointerId: 1, preventDefault() {} });
  assert.strictEqual(media.currentTime, 50, "pointermove preview/scrub updates the target");
  track.dispatchEvent({ type: "pointerup", pointerId: 1, preventDefault() {} });

  track.dispatchEvent({ type: "keydown", key: "ArrowRight", preventDefault() {} });
  assert.strictEqual(media.currentTime, 55, "ArrowRight seeks forward five seconds");
  track.dispatchEvent({ type: "keydown", key: "ArrowLeft", preventDefault() {} });
  assert.strictEqual(media.currentTime, 50, "ArrowLeft seeks back five seconds");
  track.dispatchEvent({ type: "keydown", key: "Home", preventDefault() {} });
  assert.strictEqual(media.currentTime, 0, "Home seeks to the start");
  track.dispatchEvent({ type: "keydown", key: "End", preventDefault() {} });
  assert.strictEqual(media.currentTime, 100, "End seeks to the duration");

  vm.runInContext("plUpdateSeekAvailability(__media)", Object.assign(ctx, { __media: media }));
  assert.strictEqual(track.getAttribute("aria-disabled"), "false", "a seekable source enables the track");

  vm.runInContext("PL.seekable = false;", ctx);
  media.currentTime = 40;
  track.dispatchEvent({ type: "pointerdown", clientX: 150, pointerId: 2, preventDefault() {} });
  assert.strictEqual(media.currentTime, 40, "a non-seekable source ignores pointer seeks");
  track.dispatchEvent({ type: "keydown", key: "ArrowRight", preventDefault() {} });
  assert.strictEqual(media.currentTime, 40, "a non-seekable source ignores arrow seeks");
  app.document.dispatchEvent({
    type: "keydown", key: "ArrowRight", target: app.document.body, preventDefault() {},
  });
  assert.strictEqual(media.currentTime, 40, "the page keyboard also refuses a non-seekable source");
  assert(/cannot be seeked/.test(app.document.getElementById("player-status").textContent),
    "the non-seekable state is announced");

  const stalled = mediaStub(0, 0);
  ctx.__stalled = stalled;
  vm.runInContext("plUpdateSeekAvailability(__stalled)", ctx);
  assert.strictEqual(track.getAttribute("aria-disabled"), "true", "an unknown duration disables seeking");
  assert.strictEqual(track.classList.contains("not-seekable"), true, "the track carries the non-seekable style");
  assert.strictEqual(app.document.getElementById("seek-preview").hidden, true,
    "the target-time preview is hidden when seeking is unavailable");

  // Global transport keys still work away from the progress track.
  ctx.__media = media;
  vm.runInContext("PL.player = __media; PL.seekable = true;", ctx);
  media.currentTime = 40;
  app.document.dispatchEvent({
    type: "keydown", key: "ArrowRight", target: app.document.body, preventDefault() {},
  });
  assert.strictEqual(media.currentTime, 50, "ArrowRight on the page seeks forward ten seconds");
  media.currentTime = 40;
  app.document.dispatchEvent({
    type: "keydown", key: "ArrowLeft", target: app.document.body, preventDefault() {},
  });
  assert.strictEqual(media.currentTime, 30, "ArrowLeft on the page seeks back ten seconds");
  app.document.dispatchEvent({
    type: "keydown", key: "ArrowUp", target: app.document.body, preventDefault() {},
  });
  assert.strictEqual(media.volume, 0.6, "ArrowUp raises the volume");
  media.currentTime = 40;
  app.document.dispatchEvent({
    type: "keydown", key: "ArrowDown", target: app.document.body, preventDefault() {},
  });
  assert.strictEqual(media.volume, 0.5, "ArrowDown lowers the volume");
  media.currentTime = 40;
  app.document.dispatchEvent({
    type: "keydown", key: "ArrowRight", target: { closest: () => "input" }, preventDefault() {},
  });
  assert.strictEqual(media.currentTime, 40, "typing in an input never seeks the media");
}

async function resumeAndMissingRecovery() {
  const app = loadTransport();
  const ctx = app.context;
  const media = mediaStub(100, 0);
  ctx.__media = media;
  vm.runInContext("PL.current = { path: 'a/mix.mp3', name: 'Mix' };", ctx);
  app.storage.setItem("gb-player-position:a/mix.mp3", "42");
  vm.runInContext("plRestorePosition(__media)", ctx);
  assert.strictEqual(media.currentTime, 42, "a saved position is restored after reopening");
  assert(/Resuming at 0:42/.test(app.document.getElementById("player-status").textContent),
    "the restored position is announced");

  media.currentTime = 0;
  app.storage.setItem("gb-player-position:a/mix.mp3", "98");
  vm.runInContext("plRestorePosition(__media)", ctx);
  assert.strictEqual(media.currentTime, 0, "a position at the end is not restored");

  const short = mediaStub(5, 0);
  ctx.__short = short;
  vm.runInContext("PL.current = { path: 'short.mp3', name: 'Short' }; plRestorePosition(__short)", ctx);
  assert.strictEqual(short.currentTime, 0, "a source too short to resume starts clean");

  media.currentTime = 50;
  vm.runInContext("PL.player = __media; PL.current = { path: 'a/mix.mp3', name: 'Mix' }; plSaveCurrentPosition()", ctx);
  assert.strictEqual(app.storage.getItem("gb-player-position:a/mix.mp3"), "50",
    "playing saves the current position");
  media.currentTime = 97;
  vm.runInContext("plSaveCurrentPosition()", ctx);
  assert.strictEqual(app.storage.getItem("gb-player-position:a/mix.mp3"), null,
    "reaching the end clears the saved position");

  // Missing item: drop it, keep the queue and step to the next playable item.
  vm.runInContext(`
    PL.queue = [
      { path: "gone.mp3", name: "Gone", kind: "audio" },
      { path: "next.mp3", name: "Next", kind: "audio" }
    ];
    PL.queueIndex = 0;
    PL.current = { path: "gone.mp3", name: "Gone" };
    PL.skippedMissing = 0;
    plQueueStep = function (delta, automatic) { globalThis.__step = [delta, automatic]; };
    plHandleMissingItem({ path: "gone.mp3" });
  `, ctx);
  assert.deepStrictEqual(
    Array.from(dom.evaluate(ctx, "PL.queue.map(function (item) { return item.path; })")),
    ["next.mp3"], "the missing item is removed from the queue");
  assert.strictEqual(dom.evaluate(ctx, "PL.current"), null, "the missing item stops being current");
  assert.deepStrictEqual(JSON.parse(JSON.stringify(ctx.__step)), [1, true],
    "recovery automatically steps to the next item");
  assert(/Skipping to the next playable item/.test(app.document.getElementById("player-status").textContent),
    "the missing item is explained inline");
}

async function reorderDoesNotRestartPlayback() {
  const app = loadTransport({ fetch: async () => response({ ok: true }) });
  const ctx = app.context;
  const media = mediaStub(100, 55);
  ctx.__media = media;
  vm.runInContext(`
    PL.player = __media;
    PL.playlist = { id: "pl1", name: "Mix", items: [
      { id: "a", media_path: "a.mp3", title: "A" },
      { id: "b", media_path: "b.mp3", title: "B" },
      { id: "c", media_path: "c.mp3", title: "C" }
    ] };
    PL.queueIndex = 0;
    PL.current = { path: "a.mp3", name: "A" };
    plRenderQueue();
    plQueueMoveTo("c", 0);
  `, ctx);
  assert.strictEqual(dom.evaluate(ctx, "PL.player === __media"), true,
    "reordering keeps the same media element");
  assert.strictEqual(media.currentTime, 55, "reordering never seeks or restarts playback");
  assert.strictEqual(dom.evaluate(ctx, "PL.queueIndex"), 0, "reordering keeps the current queue index");
  assert.deepStrictEqual(
    app.document.getElementById("playlist-items").children.map((row) => row.getAttribute("data-id")),
    ["c", "a", "b"], "the upcoming items are reordered",
  );
  await dom.flush();
  assert.strictEqual(app.calls.filter((call) => call.method === "PUT").length, 1,
    "the new order is persisted once");
}

async function chatHandoffStaysNarrow() {
  const app = loadTransport();
  const ctx = app.context;
  const media = mediaStub(100, 65);
  ctx.__media = media;
  let mounted = null;
  app.sandbox.GBEntityChat = { mount(options) { mounted = options; } };
  vm.runInContext(`
    PL.player = __media;
    PL.current = { path: "a/mix.mp3", name: "Mix" };
    PL.media = [{ path: "a/mix.mp3", name: "Mix", kind: "audio" }];
    plAskAboutPlayback();
  `, ctx);
  assert(mounted, "the playback point opens the shared Chat handoff");
  assert.strictEqual(mounted.id, "player-playback", "the handoff has a stable slot");
  assert.strictEqual(mounted.entity.type, "app", "the handoff entity is the app, not a URL");
  assert.strictEqual(mounted.entity.name, "Mix", "the handoff carries the media name");
  assert.strictEqual(mounted.context, "Mix at 1:05", "the handoff carries only the playback timestamp");
  assert.strictEqual(mounted.recheck().allowed, true, "access is rechecked for a media still in the library");
  vm.runInContext("PL.media = [];", ctx);
  const denied = mounted.recheck();
  assert.strictEqual(denied.allowed, false, "a removed media fails the access recheck");
  assert(/no longer in your library/.test(denied.message), "the denied recheck explains why");
  assert.strictEqual(app.calls.filter((call) => call.method === "POST").length, 0,
    "the handoff never posts or sends automatically");
}

function sourceContracts() {
  const init = fs.readFileSync(path.join(SUITE, "player/modules/99_init.js"), "utf8");
  ["pointerdown", "pointermove", "ArrowRight", "ArrowLeft", "Home", "End"].forEach((token) => {
    assert(init.indexOf(token) !== -1, "the transport binds " + token);
  });
  const transport = fs.readFileSync(path.join(SUITE, "player/modules/03b_transport.js"), "utf8");
  assert(transport.indexOf("media.seekable") !== -1, "seek availability follows media.seekable");
  const html = fs.readFileSync(path.join(SUITE, "player/player.html"), "utf8");
  assert(html.indexOf('id="seek-preview"') !== -1, "markup exposes the target-time preview");
  assert(html.indexOf('id="player-next"') !== -1, "markup exposes Up next");
}

async function main() {
  await pointerAndKeyboardSeek();
  await resumeAndMissingRecovery();
  await reorderDoesNotRestartPlayback();
  await chatHandoffStaysNarrow();
  sourceContracts();
  console.log("issue #3501 offline: PASS (scrub seek, non-seekable, queue reorder, resume, missing item, Chat handoff)");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
