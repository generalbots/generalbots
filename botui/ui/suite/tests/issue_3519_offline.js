#!/usr/bin/env node
"use strict";

/*
 * #3519 — Video AI: live and recorded footage stay distinct, a review gap is
 * unavailable, a late event cannot attach to another camera, the selected time
 * survives a layout change, streams are released on close, and the assistant
 * only receives connection-state help (never camera/recording details).
 *
 * Run: node botui/ui/suite/tests/issue_3519_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

const NOW = Date.parse("2026-12-14T12:00:00Z");
const ISO = (offsetMs) => new Date(NOW + offsetMs).toISOString();

const cameras = [
  { id: "cam-1", name: "Lobby", status: "online", last_seen: ISO(-1000) },
  { id: "cam-2", name: "Gate", status: "offline", last_seen: ISO(-3600000) },
  { id: "cam-3", name: "Yard", status: "offline", last_seen: ISO(-3600000) },
];
let alerts = [
  { id: "a3", camera_name: "Gate", event_type: "person", severity: "medium", timestamp: ISO(-20 * 60000) },
  { id: "a1", camera_name: "Gate", event_type: "motion", severity: "high", timestamp: ISO(-10 * 60000) },
  { id: "a2", camera_name: "Lobby", event_type: "person", severity: "low", timestamp: ISO(-5000) },
  { id: "a4", camera_name: "Lobby", event_type: "motion", severity: "medium", timestamp: ISO(-2 * 60000) },
];

function node(extra) {
  return Object.assign({
    id: "", innerHTML: "", textContent: "", hidden: false, className: "",
    dataset: {}, listeners: {}, classList: {
      add() {}, remove() {}, contains() { return false; }
    },
    addEventListener(type, handler) {
      (this.listeners[type] = this.listeners[type] || []).push(handler);
    },
    dispatchEvent(event) { (this.listeners[event.type] || []).forEach((fn) => fn(event)); },
    querySelectorAll() { return []; },
    querySelector() { return null; },
    closest() { return null; },
    focus() {}, setAttribute() {}, getAttribute() { return null; },
    removeAttribute() {}, pause() {}, load() {},
  }, extra || {});
}

const elements = {
  camerasGrid: node({ id: "camerasGrid" }),
  alertsList: node({ id: "alertsList" }),
  analyticsList: node({ id: "analyticsList" }),
  videoTimeline: node({ id: "videoTimeline", hidden: true }),
  videoTimelineTrack: node({ id: "videoTimelineTrack" }),
  videoTimelineStatus: node({ id: "videoTimelineStatus" }),
  videoTimelineCamera: node({ id: "videoTimelineCamera" }),
  videoReturnLive: node({ id: "videoReturnLive" }),
  videoAssistant: node({ id: "videoAssistant" }),
};

const media = [
  node({ tagName: "VIDEO", src: "rtsp://cam-1/live", playing: true, pauseCount: 0,
    pause() { this.playing = false; this.pauseCount += 1; },
    removeAttribute(name) { if (name === "src") this.src = ""; } }),
  node({ tagName: "AUDIO", src: "rtsp://cam-1/audio", playing: true, pauseCount: 0,
    pause() { this.playing = false; this.pauseCount += 1; },
    removeAttribute(name) { if (name === "src") this.src = ""; } }),
];

const docListeners = {};
const document = {
  readyState: "complete",
  hidden: false,
  getElementById: (id) => elements[id] || null,
  querySelectorAll: (selector) => (selector.includes("video") || selector.includes("audio") ? media : []),
  querySelector: () => null,
  addEventListener(type, handler) {
    (docListeners[type] = docListeners[type] || []).push(handler);
  },
  dispatchEvent(event) {
    (docListeners[event.type] || []).forEach((handler) => handler(event));
    return true;
  },
};

const winListeners = {};
let assistantConfig = null;
const window = {
  gbT(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  },
  gbFormatDate: (date) => date.toISOString(),
  gbFormatDateTime: (date) => date.toISOString(),
  GBEntityChat: {
    attach(host, config) {
      assistantConfig = config;
      return { update() {} };
    },
  },
  addEventListener(type, handler) {
    (winListeners[type] = winListeners[type] || []).push(handler);
  },
  dispatchEvent(event) {
    (winListeners[event.type] || []).forEach((handler) => handler(event));
  },
};
const timers = [];
const sandbox = {
  window,
  document,
  fetch: async (url) => ({
    ok: true,
    json: async () => ({
      "/api/video/cameras": { cameras },
      "/api/video/alerts": { alerts },
      "/api/video/analytics": { cameras_online: 1, cameras_total: 3, detections_today: 4, storage_used: 0, uptime: 33 },
    })[url],
  }),
  console: { log() {}, error() {}, warn() {} },
  Date: { now: () => NOW, parse: Date.parse, UTC: Date.UTC },
  setInterval: (fn) => { timers.push(fn); return timers.length; },
  clearInterval() {},
  setTimeout: (fn) => { fn(); return 0; },
  clearTimeout() {},
};
// The app constructs Dates for fixtures; use the real constructor with a
// frozen clock so camera freshness is deterministic.
sandbox.Date = class FrozenDate extends Date {
  constructor(...args) { super(...(args.length ? args : [NOW])); }
  static now() { return NOW; }
  static parse(value) { return Date.parse(value); }
  static UTC(...args) { return Date.UTC(...args); }
};
vm.createContext(sandbox);

const videoDir = path.join(ROOT, "botui/ui/suite/video");
vm.runInContext(fs.readFileSync(path.join(videoDir, "modules/20_camera_review.js"), "utf8"), sandbox,
  { filename: "20_camera_review.js" });
vm.runInContext(fs.readFileSync(path.join(videoDir, "video.js"), "utf8"), sandbox,
  { filename: "video.js" });

(async () => {
  await new Promise((resolve) => setImmediate(resolve));
  await new Promise((resolve) => setImmediate(resolve));

  const app = window.__videoApp;
  const review = window.GBVideoReview;
  check(app && review, "the camera review modules register on the page");
  check(app.state.cameras.length === 3 && app.state.alerts.length === 4,
    "the cameras and the {alerts:[]} payload are loaded");

  /* ── live vs recorded vs offline vs stale ─────────────────────────────── */
  check(review.cameraState(cameras[0]) === "live", "a fresh confirmed frame is Live");
  check(review.cameraState({ status: "online", last_seen: ISO(-120000) }) === "stale",
    "an online camera with an old frame is Stale, not Live");
  check(review.cameraState({ status: "offline", last_seen: ISO(-1000) }) === "offline",
    "an offline camera never becomes live from a timestamp");
  check(review.cameraState(cameras[1], true) === "recorded",
    "an offline camera with events opens on Recorded footage");
  check(review.lastConfirmed(cameras[1], window.gbFormatDateTime).includes(cameras[1].last_seen),
    "the last confirmed timestamp is shown");

  /* ── a gap in the recording is unavailable, not live ──────────────────── */
  const gateAlerts = review.timelineAlerts(app.state.alerts, cameras[1]);
  check(JSON.stringify(gateAlerts.map((alert) => alert.id)) === JSON.stringify(["a3", "a1"]),
    "events are matched to the camera by name and sorted oldest first");
  const gap = new Date(Date.parse(gateAlerts[1].timestamp) + 5 * 60000).toISOString();
  check(review.selectedEventIndex(gateAlerts, gap) === -1,
    "a requested time with no recorded event is not presented as playback");
  app.selectCamera("cam-2");
  app.selectEvent("cam-2", gap);
  check(elements.videoTimelineStatus.textContent.includes("unavailable"),
    "the timeline states playback is unavailable for the gap");
  check(!elements.camerasGrid.innerHTML.includes('data-state="live" data-selected="true"'),
    "the reviewed camera is never rendered as live");

  /* ── selecting a camera rejects a late event from another camera ─────── */
  app.selectCamera("cam-2");
  const before = elements.videoTimelineTrack.innerHTML;
  alerts = alerts.concat([{ id: "late", camera_name: "Lobby", event_type: "person",
    severity: "high", timestamp: ISO(-1000) }]);
  app.state.alerts = alerts.slice();
  app.renderTimeline();
  check(elements.videoTimelineTrack.innerHTML === before,
    "a late Lobby event does not appear under the selected Gate camera");
  check(!elements.videoTimelineTrack.innerHTML.includes('data-timestamp="' + ISO(-1000) + '"'),
    "the other camera's late event is not attached to the timeline");
  check(review.cameraIdForAlert({ dataset: { cameraId: "gone", cameraName: "Lobby" } }, app.state.cameras) === "cam-1",
    "an alert resolves its camera by the stable name when the id is stale");

  /* ── returning to live is explicit and keeps the camera open ─────────── */
  app.selectEvent("cam-1", ISO(-2000));
  check(app.state.live === false, "choosing an event leaves live mode");
  elements.videoReturnLive.listeners.click[0]();
  check(app.state.live === true && app.state.selectedTime === null,
    "the visible return-to-live control restores the live edge");
  check(app.state.selectedCamera === "cam-1", "returning to live keeps the selected camera");

  /* ── the selected time survives a layout change ──────────────────────── */
  app.selectEvent("cam-2", gateAlerts[0].timestamp);
  const selected = app.state.selectedTime;
  check(winListeners.resize && winListeners.resize.length === 1, "the layout change handler is wired");
  winListeners.resize[0]();
  check(app.state.selectedTime === selected && app.state.live === false,
    "a resize keeps the reviewed time instead of jumping to live");
  check(elements.videoTimelineTrack.innerHTML.includes('aria-pressed="true"'),
    "the reviewed marker stays selected after the layout change");

  /* ── closing the window releases the stream ──────────────────────────── */
  document.dispatchEvent({ type: "gb-window-close", detail: { id: "other" } });
  check(media.every((item) => item.playing), "another window's close does not stop Video AI media");
  document.dispatchEvent({ type: "gb-window-close", detail: { id: "video" } });
  check(media.every((item) => !item.playing), "closing Video AI pauses every stream");
  check(media.every((item) => item.src === ""), "closing Video AI releases the stream URLs");

  /* ── contextual Chat only offers playback/connection help ────────────── */
  check(assistantConfig && assistantConfig.entity && assistantConfig.entity.id === "video",
    "the assistant is attached to the app, not to a camera");
  const chatText = JSON.stringify(assistantConfig);
  check(!/cam-|Lobby|Gate|rtsp:|timestamp|detection|recording/i.test(chatText),
    "no camera, location, image, recording, link or detection result reaches Chat");
  check(assistantConfig.context === "Live" && /playback controls and connection state/i.test(assistantConfig.question),
    "the assistant offers playback and connection-state help only");

  console.log("issue_3519_offline: " + passed + " checks passed");
})().catch((error) => {
  console.error("FAIL issue_3519_offline", error);
  process.exitCode = 1;
});
