"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const appPath = path.join(__dirname, "..", "jukebox");
const html = fs.readFileSync(path.join(appPath, "jukebox.html"), "utf8");
const first = "/fixtures/first.wav";
const second = "/fixtures/second.wav";
const third = "/fixtures/upcoming.wav";

function response(status, body, blob) {
  return { ok: status >= 200 && status < 300, status, json: async () => body, blob: async () => blob };
}

function boot(store, user, ready) {
  const document = createDocument();
  document.body.innerHTML = html;
  const audio = document.getElementById("jukeboxAudio");
  const loaded = new Map();
  const net = { generates: 0, expired: new Set(), audio: [], playback: [], job: null };
  let objectUrlNumber = 0;
  let poll;
  Object.assign(audio, {
    paused: true, ended: false, currentTime: 0, duration: 60, src: "", currentSrc: "",
    load() { this.currentSrc = this.getAttribute("src") || this.src; },
    async play() {
      this.paused = false;
      this.ended = false;
      net.playback.push(loaded.get(this.currentSrc));
      this.dispatchEvent({ type: "play" });
      this.dispatchEvent({ type: "playing" });
    },
    pause() { this.paused = true; this.dispatchEvent({ type: "pause" }); },
    removeAttribute(name) { if (name === "src") this.src = ""; }
  });

  const storage = { getItem: (key) => store.get(key), setItem: (key, value) => store.set(key, value) };
  const context = vm.createContext({
    document, localStorage: storage, sessionStorage: { getItem: () => null },
    URL: {
      createObjectURL(blob) {
        const url = "blob:recording-" + ++objectUrlNumber;
        loaded.set(url, blob.path);
        return url;
      },
      revokeObjectURL(url) { loaded.delete(url); }
    },
    gbT: (key, fallback, params = {}) => fallback.replace(/\{(\w+)\}/g, (_, name) => params[name] ?? ""),
    GBAppLifecycle: { begin() {}, interval(_app, handler) { poll = handler; } },
    __GB_SESSION__: { user_id: user, organization_id: "fixture-org" },
    addEventListener() {}, removeEventListener() {},
    async fetch(url) {
      if (url === "/api/jukebox/health") return response(200, { ready });
      if (url === "/api/jukebox/generate") {
        net.generates += 1;
        assert(ready, "replaying must never call the generation endpoint");
        return response(200, { job_id: "fixture", status: "queued" });
      }
      if (url === "/api/jukebox/jobs/fixture") return response(200, net.job);
      const source = new URL(url, "https://fixture.invalid").searchParams.get("path");
      net.audio.push(source);
      return net.expired.has(source) ? response(410, {}) : response(200, {}, { path: source });
    }
  });
  context.window = context;
  for (const source of ["modules/01_helpers.js", "modules/02_station.js", "modules/03_assistant.js",
    "modules/04_replay.js", "modules/04_playback.js", "modules/05_library.js", "jukebox.js"]) {
    vm.runInContext(fs.readFileSync(path.join(appPath, source), "utf8"), context, { filename: source });
  }

  return {
    audio, net, poll: () => poll(),
    id: (id) => document.getElementById(id),
    view: (view) => document.querySelector('[data-jukebox-view="' + view + '"]').click(),
    rows: () => document.querySelectorAll("#jukeboxLibraryList li"),
    action: (row, name) => row.querySelector('[data-library-action="' + name + '"]'),
    end() { audio.ended = true; audio.paused = true; audio.dispatchEvent({ type: "ended" }); }
  };
}

async function settle() {
  await new Promise((resolve) => setImmediate(resolve));
}

async function main() {
  const store = new Map();
  const app = boot(store, "fixture-listener", true);
  await settle();
  app.id("jukeboxPlay").click();
  await settle();
  app.net.job = { status: "succeeded", tracks: [first, second, third].map((audio_path) => ({
    audio_path, title: "Same title", duration: 60
  })) };
  app.poll();
  await settle();
  app.view("recent");
  assert.equal(app.rows().length, 1, "queued recordings have not been played");
  app.id("jukeboxPlay").click();
  app.id("jukeboxPlay").click();
  await settle();
  assert.equal(app.rows().length, 1, "resuming a recording is not a second play");

  app.end();
  await settle();
  assert.equal(app.rows().length, 2);
  assert.notEqual(app.rows()[0].textContent, app.rows()[1].textContent, "duplicate titles have different identities");
  app.action(app.rows()[1], "favorite").click();
  assert.equal(app.action(app.rows()[1], "favorite").getAttribute("aria-pressed"), "true");
  const queue = app.id("jukeboxQueueCount").textContent;
  const generations = app.net.generates;
  app.action(app.rows()[1], "replay").click();
  await settle();
  assert.equal(app.net.audio.at(-1), first);
  assert.equal(app.net.playback.at(-1), first);
  assert.equal(app.net.generates, generations);
  app.end();
  await settle();
  assert.equal(app.net.playback.at(-1), first, "ending a replay does not start another track");
  app.id("jukeboxReturnStation").click();
  await settle();
  assert.equal(app.net.playback.at(-1), second);
  assert.equal(app.id("jukeboxQueueCount").textContent, queue);

  const reopened = boot(store, "fixture-listener", false);
  await settle();
  reopened.view("recent");
  reopened.id("jukeboxClearHistory").click();
  assert.equal(reopened.rows().length, 0);
  reopened.view("favorites");
  assert.equal(reopened.rows().length, 1, "clearing history preserves favorites");
  reopened.action(reopened.rows()[0], "favorite").click();
  assert.equal(reopened.rows().length, 0);
  reopened.id("jukeboxUndoFavorite").click();
  assert.equal(reopened.rows().length, 1);
  reopened.action(reopened.rows()[0], "replay").click();
  await settle();
  assert.deepEqual(reopened.net.audio, [first]);
  assert.deepEqual(reopened.net.playback, [first]);
  assert.equal(reopened.net.generates, 0);
  reopened.net.expired.add(first);
  reopened.action(reopened.rows()[0], "replay").click();
  await settle();
  assert.match(reopened.rows()[0].textContent, /Expired or removed/);
  assert.equal(reopened.audio.paused, true);

  const otherUser = boot(store, "another-listener", false);
  otherUser.view("favorites");
  assert.equal(otherUser.rows().length, 0, "references are scoped to the current user");
}

main().catch((error) => { console.error(error); process.exitCode = 1; });
