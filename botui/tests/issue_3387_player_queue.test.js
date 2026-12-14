"use strict";

/*
 * #3387 — offline contract for the rebuilt Player library, now-playing queue
 * and its failure recovery. It runs the shipped modules in the tiny DOM
 * sandbox and proves:
 *   - search/source filters and the honest empty/unsupported states;
 *   - Now playing + Up next/Playable in the queue;
 *   - reorder/remove persist, roll back on a failed write and retry;
 *   - closing releases the media/blob and a rapid A/B switch stops A first.
 *
 * Run: node botui/tests/issue_3387_player_queue.test.js
 */

const assert = require("assert");
const path = require("path");
const fs = require("fs");
const vm = require("vm");
const dom = require("./lib/apps_dom");

const SUITE = path.resolve(__dirname, "..", "ui", "suite");
const PLAYER_IDS = [
  "file-list", "library-count", "playlist-items", "queue-now-playing", "queue-banner",
  "playlist-picker", "player-status", "video-element", "audio-element", "document-frame",
  "image-element", "progress-fill", "progress-handle", "progressTrack", "current-time",
  "total-time", "file-duration", "btn-captions", "file-name", "file-type", "file-size",
  "player-container",
];

function response(body) {
  const text = body === undefined ? "" : JSON.stringify(body);
  return { ok: true, status: 200, text: async () => text };
}

function loadPlayer(options) {
  const opts = options || {};
  const document = dom.makeDocument({ readyState: "complete" });
  PLAYER_IDS.forEach((id) => document.register(id));
  document.register("progressTrack", "button");
  const storage = opts.storage || dom.memoryStorage();
  const calls = [];
  const fetchImpl = opts.fetch || (async () => response({}));
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {} },
    localStorage: storage,
    navigator: { onLine: opts.online !== false },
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
    "player/modules/02_library.js",
    "player/modules/03b_transport.js",
    "player/modules/03_playback.js",
    "player/modules/04_queue.js",
    "player/modules/05_playlists.js",
  ].forEach((file) => dom.runIn(context, file));
  return { context, sandbox, document, storage, calls };
}

function textOf(element) {
  return (element.textContent || "") + " " +
    (element.children || []).map((child) => textOf(child)).join(" ");
}

async function libraryStates() {
  const player = loadPlayer();
  const ctx = player.context;
  dom.evaluate(ctx, `PL.media = [
    { name: "mix.mp3", path: "a/mix.mp3", kind: "audio", size: 1000 },
    { name: "clip.mp4", path: "a/clip.mp4", kind: "video", size: 2000 },
    { name: "shot.png", path: "a/shot.png", kind: "image", size: 3000 },
    { name: "readme.pdf", path: "a/readme.pdf", kind: "document", size: 4000 }
  ]; PL.filter = "all"; PL.query = "";`);

  dom.evaluate(ctx, `plSetQuery("mix")`);
  let rows = player.document.getElementById("file-list").children;
  assert.strictEqual(rows.length, 1, "search narrows the library to the matching file");
  assert.strictEqual(rows[0].getAttribute("data-path"), "a/mix.mp3", "the matching row is the mix");

  dom.evaluate(ctx, `plSetQuery(""); plSetFilter("video")`);
  rows = player.document.getElementById("file-list").children;
  assert.strictEqual(rows.length, 1, "the source filter keeps only video");
  assert.strictEqual(rows[0].getAttribute("data-kind"), "video", "the row carries the video kind");

  dom.evaluate(ctx, `plSetQuery("absent")`);
  assert(/No .*files match/.test(textOf(player.document.getElementById("file-list"))),
    "a query with no hits says so instead of inventing rows");

  dom.evaluate(ctx, `PL.media = []; PL.filter = "all"; PL.query = ""; plRenderLibrary()`);
  assert(/No media in your Drive yet/.test(textOf(player.document.getElementById("file-list"))),
    "an empty library has its own honest empty state");

  assert.strictEqual(dom.evaluate(ctx, `plIsPlayable({ path: "a/mix.mp3" })`), true,
    "audio is playable");
  assert.strictEqual(dom.evaluate(ctx, `plIsPlayable({ path: "a/readme.pdf" })`), true,
    "an inline document is playable");
  assert.strictEqual(dom.evaluate(ctx, `plIsPlayable({ path: "a/archive.zip" })`), false,
    "unsupported media is not claimed to be playable");
}

async function nowPlayingAndUpNext() {
  const player = loadPlayer();
  const ctx = player.context;
  dom.evaluate(ctx, `PL.playlist = { id: "pl1", name: "Mix", items: [
      { id: "a", media_path: "a/mix.mp3", title: "Mix" },
      { id: "b", media_path: "a/clip.mp4", title: "Clip", kind: "video" },
      { id: "c", media_path: "a/notes.zip", title: "Notes" }
    ] };
    PL.queue = PL.playlist.items.slice();
    PL.queueIndex = 0;
    PL.current = { path: "a/mix.mp3", name: "Mix" };
    plRenderQueue();`);

  const rows = player.document.getElementById("playlist-items").children;
  assert.strictEqual(rows.length, 3, "every queued item is rendered");
  assert(/Mix/.test(player.document.getElementById("queue-now-playing").textContent),
    "Now playing names the active media");
  assert.strictEqual(rows[1].classList.contains("up-next"), true,
    "the next playable item is highlighted");
  assert(/Playable/.test(textOf(rows[1])), "the next item says whether it is playable");
  assert.strictEqual(rows[2].classList.contains("up-next"), false,
    "an unsupported item is not highlighted as the next playable one");
  assert.strictEqual(dom.evaluate(ctx, `plNextPlayable().title`), "Clip",
    "next skips the unsupported zip and picks the video");
}

async function failedReorderRollsBackAndRetries() {
  let failPut = true;
  const player = loadPlayer({
    fetch: async (url, init) => {
      if (String(url).indexOf("/api/player/playlists/pl1/reorder") !== -1 &&
          (init.method || "GET") === "PUT") {
        if (failPut) return Promise.reject(new Error("write refused"));
        return response({ ok: true });
      }
      return response([]);
    },
  });
  const ctx = player.context;
  dom.evaluate(ctx, `PL.playlist = { id: "pl1", name: "Mix", items: [
      { id: "a", media_path: "a.mp3", title: "A" },
      { id: "b", media_path: "b.mp3", title: "B" },
      { id: "c", media_path: "c.mp3", title: "C" }
    ] }; PL.queueIndex = -1; plRenderQueue();`);

  dom.evaluate(ctx, `plQueueMoveTo("c", 0)`);
  assert.deepStrictEqual(
    player.document.getElementById("playlist-items").children.map((row) => row.getAttribute("data-id")),
    ["c", "a", "b"],
    "the optimistic reorder is visible immediately",
  );
  await dom.flush();

  const banner = player.document.getElementById("queue-banner");
  assert.deepStrictEqual(
    player.document.getElementById("playlist-items").children.map((row) => row.getAttribute("data-id")),
    ["a", "b", "c"],
    "a refused reorder restores the previous order",
  );
  assert.strictEqual(banner.hidden, false, "the failure is shown inline");
  assert(/Could not save the new order/.test(textOf(banner)), "the banner explains the failed write");
  const retry = banner.children.filter((child) => child.tagName === "BUTTON")[0];
  assert(retry, "the failure offers a Retry action");

  failPut = false;
  retry.click();
  await dom.flush();
  assert.deepStrictEqual(
    player.document.getElementById("playlist-items").children.map((row) => row.getAttribute("data-id")),
    ["c", "a", "b"],
    "Retry applies the requested order again",
  );
  assert.strictEqual(banner.hidden, true, "a successful retry clears the banner");
  const put = player.calls.filter((call) => call.method === "PUT").pop();
  assert.strictEqual(put.url, "/api/player/playlists/pl1/reorder", "retry uses the reorder endpoint");
  assert.deepStrictEqual(JSON.parse(put.init.body).item_ids, ["c", "a", "b"],
    "retry posts the requested item order");
}

async function failedRemovalRollsBackAndRetries() {
  let failDelete = true;
  const player = loadPlayer({
    fetch: async (url, init) => {
      const method = init.method || "GET";
      if (String(url).indexOf("/api/player/playlists/pl1/items/b") !== -1 && method === "DELETE") {
        if (failDelete) return Promise.reject(new Error("delete refused"));
        return response({ ok: true });
      }
      if (String(url).indexOf("/api/player/playlists") === 0 && method === "GET") {
        return response([{ id: "pl1", name: "Mix", item_count: 2 }]);
      }
      return response([]);
    },
  });
  const ctx = player.context;
  dom.evaluate(ctx, `PL.playlist = { id: "pl1", name: "Mix", items: [
      { id: "a", media_path: "a.mp3", title: "A" },
      { id: "b", media_path: "b.mp3", title: "B" },
      { id: "c", media_path: "c.mp3", title: "C" }
    ] }; PL.queueIndex = -1; PL.playlists = [{ id: "pl1", name: "Mix" }]; plRenderQueue();`);

  dom.evaluate(ctx, `plQueueRemove("b")`);
  await dom.flush();
  assert.deepStrictEqual(
    player.document.getElementById("playlist-items").children.map((row) => row.getAttribute("data-id")),
    ["a", "b", "c"],
    "a refused removal restores the removed item",
  );
  const banner = player.document.getElementById("queue-banner");
  assert(/Could not remove the item/.test(textOf(banner)), "the failed removal is explained");
  const retry = banner.children.filter((child) => child.tagName === "BUTTON")[0];
  assert(retry, "the failed removal offers Retry");

  failDelete = false;
  retry.click();
  await dom.flush();
  assert.deepStrictEqual(
    player.document.getElementById("playlist-items").children.map((row) => row.getAttribute("data-id")),
    ["a", "c"],
    "Retry removes the item and reloads the playlist",
  );
  assert.strictEqual(banner.hidden, true, "the banner clears after the retried removal");
}

async function closeAndRapidSwitchReleaseMedia() {
  const player = loadPlayer({ fetch: () => new Promise(() => {}) });
  const ctx = player.context;
  const replaced = [];
  const video = player.document.getElementById("video-element");
  video.paused = false;
  video.currentTime = 12;
  video.duration = 100;
  video.volume = 0.5;
  video.pause = function pause() { this.paused = true; };
  video.removeAttribute = function removeAttribute(name) { replaced.push(name); delete this.attributes[name]; };
  video.load = function load() {};
  player.sandbox.URL.revokeObjectURL = (url) => player.calls.push({ method: "revoke", url });

  // Expose the fake media to the VM and close the app.
  vm.runInContext("PL.player = __media; PL.blobUrl = 'blob:old'; PL.current = { path: 'a.mp3', name: 'A' };", Object.assign(ctx, { __media: video }));
  vm.runInContext("plStopPlayback();", ctx);
  assert.strictEqual(video.paused, true, "closing pauses the media element");
  assert(replaced.indexOf("src") !== -1, "closing removes the media source");
  assert(player.calls.some((call) => call.method === "revoke" && call.url === "blob:old"),
    "closing revokes the blob URL");
  assert.strictEqual(dom.evaluate(ctx, "PL.player"), null, "closing clears the player reference");
  assert.strictEqual(dom.evaluate(ctx, "PL.blobUrl"), null, "closing clears the blob reference");

  // Rapid A/B: the next entry stops A synchronously before it becomes current.
  const old = video;
  old.paused = false;
  old.currentTime = 55;
  vm.runInContext("PL.player = __old; PL.blobUrl = 'blob:A'; PL.current = { path: 'a.mp3', name: 'A' };", Object.assign(ctx, { __old: old }));
  vm.runInContext("plPlayEntry({ path: 'b.mp3', name: 'B', kind: 'audio', size: 1 });", ctx);
  assert.strictEqual(old.paused, true, "switching to B stops A first");
  assert.strictEqual(dom.evaluate(ctx, "PL.current.path"), "b.mp3", "B becomes the current entry");
  assert(player.calls.some((call) => call.method === "revoke" && call.url === "blob:A"),
    "the previous blob is revoked on the switch");
}

async function controlsAndErrorStates() {
  const app = loadPlayer({ fetch: async () => response({}) });
  const ctx = app.context;
  const media = {
    paused: true,
    currentTime: 12,
    duration: 100,
    volume: 0.5,
    muted: false,
    play() { this.paused = false; },
    pause() { this.paused = true; },
    removeAttribute() {},
    load() {},
  };
  ctx.__media = media;
  vm.runInContext("PL.player = __media;", ctx);
  vm.runInContext("plTogglePlayPause();", ctx);
  assert.strictEqual(media.paused, false, "Play starts the current media");
  vm.runInContext("plTogglePlayPause();", ctx);
  assert.strictEqual(media.paused, true, "Pause stops the current media");
  vm.runInContext("plToggleMute();", ctx);
  assert.strictEqual(media.muted, true, "Mute toggles the media");
  vm.runInContext("plSetVolume(0);", ctx);
  assert.strictEqual(media.volume, 0, "the volume control reaches zero");
  vm.runInContext("plSetVolume(50);", ctx);
  assert.strictEqual(media.volume, 0.5, "the volume control sets the level");
  assert.strictEqual(media.muted, false, "raising the volume unmutes");

  const container = app.document.getElementById("player-container");
  let fullscreenRequested = 0;
  let fullscreenExited = 0;
  container.requestFullscreen = () => { fullscreenRequested += 1; return Promise.resolve(); };
  app.document.fullscreenElement = null;
  app.document.exitFullscreen = () => { fullscreenExited += 1; return Promise.resolve(); };
  vm.runInContext("plToggleFullscreen();", ctx);
  assert.strictEqual(fullscreenRequested, 1, "Fullscreen requests the player container");
  app.document.fullscreenElement = container;
  vm.runInContext("plToggleFullscreen();", ctx);
  assert.strictEqual(fullscreenExited, 1, "Fullscreen exits when already active");

  vm.runInContext(`
    PL.queue = [
      { media_path: "a.mp3", title: "A", kind: "audio" },
      { media_path: "b.mp3", title: "B", kind: "audio" }
    ];
    PL.queueIndex = 0;
    plPlayEntry = function (entry) { globalThis.__played = entry; };
    plQueueStep(1, false);
  `, ctx);
  assert.strictEqual(ctx.__played.path, "b.mp3", "Next advances to the following queue item");
  assert.strictEqual(dom.evaluate(ctx, "PL.queueIndex"), 1, "Next updates the queue index");

  const list = app.document.getElementById("file-list");
  vm.runInContext("plRenderLibraryError({ status: 401 });", ctx);
  assert(/Sign in to view your Drive media/.test(textOf(list)),
    "a 401 library failure asks the user to sign in");
  vm.runInContext("plRenderLibraryError({ status: 403 });", ctx);
  assert(/do not have permission/.test(textOf(list)),
    "a 403 library failure explains the missing permission");
  app.sandbox.navigator.onLine = false;
  vm.runInContext("plRenderLibraryError({ code: 'offline' });", ctx);
  assert(/You are offline/.test(textOf(list)), "an offline failure has its own state");
}

function sourceContracts() {
  const responsive = fs.readFileSync(path.join(SUITE, "player/player-responsive.css"), "utf8");
  assert(responsive.indexOf("@media (max-width: 420px)") !== -1,
    "the player keeps a 390px-class breakpoint");
  assert(responsive.indexOf(".player-app.library-open .player-sidebar") !== -1,
    "the library becomes a drawer on narrow screens");
  assert(responsive.indexOf(".player-app.queue-open .playlist-panel") !== -1,
    "the queue becomes a drawer on narrow screens");
  const html = fs.readFileSync(path.join(SUITE, "player/player.html"), "utf8");
  ["playerSearch", "queue-now-playing", "queue-banner", "playlist-items", "player-next"]
    .forEach((id) => assert(html.indexOf('id="' + id + '"') !== -1, "markup exposes " + id));
}

async function main() {
  await libraryStates();
  await nowPlayingAndUpNext();
  await failedReorderRollsBackAndRetries();
  await failedRemovalRollsBackAndRetries();
  await closeAndRapidSwitchReleaseMedia();
  await controlsAndErrorStates();
  sourceContracts();
  console.log("issue #3387 offline: PASS (library/error states, controls, now playing/up next, reorder/remove rollback+retry, close/release)");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
