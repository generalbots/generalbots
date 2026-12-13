#!/usr/bin/env node
"use strict";

// #3519 — reviewing a recorded event must not present the camera as live, and
// the alert API identifies a camera by name (there is no camera_id field), so
// the timeline has to match on the name it really receives.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const now = Date.now();
const old = new Date(now - 60 * 60 * 1000).toISOString();
const cameras = [
  { id: "cam-1", name: "Lobby", status: "online", last_seen: new Date(now - 1000).toISOString() },
  { id: "cam-2", name: "Gate", status: "offline", last_seen: old },
  { id: "cam-3", name: "Yard", status: "offline", last_seen: old },
];
const alerts = [
  { id: "a1", camera_name: "Gate", event_type: "motion", severity: "high", timestamp: new Date(now - 10 * 60000).toISOString() },
  { id: "a2", camera_name: "Lobby", event_type: "person", severity: "low", timestamp: new Date(now - 5 * 1000).toISOString() },
  { id: "a3", camera_name: "Gate", event_type: "person", severity: "medium", timestamp: new Date(now - 20 * 60000).toISOString() },
  { id: "a4", camera_name: "Lobby", event_type: "motion", severity: "medium", timestamp: new Date(now - 2 * 60000).toISOString() },
];
const responses = {
  "/api/video/cameras": { cameras },
  "/api/video/alerts": { alerts },
  "/api/video/analytics": { cameras_online: 1, cameras_total: 3, detections_today: 4, storage_used: 0, uptime: 33 },
};

function element(id) {
  return {
    id,
    innerHTML: "",
    textContent: "",
    hidden: false,
    dataset: {},
    listeners: {},
    classList: { add() {}, remove() {}, contains() { return false; } },
    addEventListener(type, handler) { (this.listeners[type] = this.listeners[type] || []).push(handler); },
    focus() {},
    querySelectorAll() { return []; },
  };
}

const elements = {
  camerasGrid: element("camerasGrid"),
  alertsList: element("alertsList"),
  analyticsList: element("analyticsList"),
  videoTimeline: element("videoTimeline"),
  videoTimelineTrack: element("videoTimelineTrack"),
  videoTimelineStatus: element("videoTimelineStatus"),
  videoTimelineCamera: element("videoTimelineCamera"),
  videoReturnLive: element("videoReturnLive"),
};
const document = {
  getElementById: (id) => elements[id] || null,
  querySelectorAll: () => [],
  addEventListener() {},
};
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
  addEventListener() {},
};
const sandbox = {
  window,
  document,
  fetch: async (url) => ({ ok: true, json: async () => responses[url] }),
  console: { log() {}, error() {}, warn() {} },
  setInterval: () => 0,
  clearInterval() {},
  setTimeout: (fn) => { fn(); return 0; },
  clearTimeout() {},
};
vm.createContext(sandbox);
const root = path.join(__dirname, "..");
vm.runInContext(fs.readFileSync(path.join(root, "modules", "20_camera_review.js"), "utf8"), sandbox);
vm.runInContext(fs.readFileSync(path.join(root, "video.js"), "utf8"), sandbox);

(async () => {
  await new Promise((resolve) => setImmediate(resolve));
  await new Promise((resolve) => setImmediate(resolve));

  const app = window.__videoApp;
  const review = window.GBVideoReview;
  assert.ok(app && review, "both modules register on the page");
  assert.equal(app.state.cameras.length, 3, "camera list payload is read");
  assert.equal(app.state.alerts.length, 4, "the {alerts:[]} payload is read");

  // A frozen frame is never live; an offline camera with events is recorded.
  assert.equal(review.cameraState(cameras[0]), "live", "a fresh confirmed frame is live");
  assert.equal(review.cameraState({ status: "online", last_seen: old }), "stale", "an online camera with an old frame is stale");
  assert.equal(review.cameraState({ status: "offline", last_seen: new Date().toISOString() }), "offline",
    "an offline camera never becomes live from a timestamp");
  assert.equal(review.cameraState(cameras[1], true), "recorded", "events make an offline camera reviewable");

  const gate = review.timelineAlerts(app.state.alerts, cameras[1]).map((alert) => alert.id);
  assert.deepEqual(gate, ["a3", "a1"], "alerts match the camera name and sort oldest first");
  assert.deepEqual(review.timelineAlerts(app.state.alerts, cameras[2]), [], "another camera has no events");

  const a1 = alerts.find((alert) => alert.id === "a1");
  const a3 = alerts.find((alert) => alert.id === "a3");
  const gateAlerts = review.timelineAlerts(app.state.alerts, cameras[1]);
  assert.equal(review.selectedEventIndex(gateAlerts, a1.timestamp), 1, "the chosen event is found");
  assert.equal(review.selectedEventIndex(gateAlerts, new Date(new Date(a1.timestamp).getTime() + 40000).toISOString()), -1,
    "a time with no nearby event is not presented as playback");
  assert.equal(review.cameraIdForAlert({ dataset: { cameraId: "", cameraName: "Gate" } }, app.state.cameras), "cam-2",
    "an alert resolves its camera by name");
  assert.equal(review.cameraIdForAlert({ dataset: { cameraId: "gone", cameraName: "Lobby" } }, app.state.cameras), "cam-1",
    "an unknown id falls back to the name");

  // Opening a camera shows the live edge, not a recorded review.
  app.selectCamera("cam-1");
  assert.equal(app.state.live, true, "opening a camera keeps the live edge");
  assert.equal(app.state.selectedTime, null, "opening a camera selects no event");
  if (!elements.camerasGrid.innerHTML.includes(
    'camera-card camera-live data-id="cam-1" data-state="live" data-selected="true"')) {
    console.log(elements.camerasGrid.innerHTML.slice(0, 900));
  }
  assert.ok(elements.camerasGrid.innerHTML.includes(
    'camera-card camera-live data-id="cam-1" data-state="live" data-selected="true"'),
  "the selected live card is marked");
  assert.ok(elements.videoTimelineStatus.textContent.includes("live edge"), "the timeline says it is at the live edge");

  // Choosing an event is a recording review: the card must say Recorded.
  app.selectEvent("cam-1", a1.timestamp);
  assert.equal(app.state.live, false, "choosing an event leaves the live edge");
  assert.ok(elements.camerasGrid.innerHTML.includes(
    'camera-card camera-recorded data-id="cam-1" data-state="recorded" data-selected="true"'),
  "a reviewed live camera is shown as recorded");
  assert.ok(elements.camerasGrid.innerHTML.includes("Selected event at"), "the card names the reviewed event");
  assert.ok(elements.videoTimelineStatus.textContent.includes("Selected event at"), "the status names the event");
  assert.ok(!elements.videoTimelineStatus.textContent.includes("{time}"), "the time parameter is interpolated");
  assert.ok(elements.videoTimelineTrack.innerHTML.includes('aria-pressed="true"'), "the reviewed marker is pressed");
  assert.ok(elements.videoTimelineTrack.innerHTML.includes(" selected"), "the reviewed marker is styled selected");

  // Returning to live clears the review but keeps the camera open.
  app.returnToLive();
  assert.equal(app.state.selectedCamera, "cam-1", "return to live keeps the camera open");
  assert.equal(app.state.selectedTime, null, "return to live clears the event");
  assert.ok(elements.camerasGrid.innerHTML.includes(
    'camera-card camera-live data-id="cam-1" data-state="live" data-selected="true"'),
  "the card is live again");

  // An offline camera with events opens on its recorded timeline.
  app.selectCamera("cam-2");
  assert.ok(elements.camerasGrid.innerHTML.includes(
    'camera-card camera-recorded data-id="cam-2" data-state="recorded"'),
  "an offline camera with events is recorded");
  assert.ok(elements.videoTimelineStatus.textContent.includes("recorded events"), "the timeline says it shows recordings");

  // A camera with no events is honestly empty, not "playback unavailable".
  app.selectCamera("cam-3");
  assert.ok(elements.videoTimelineStatus.textContent.includes("No events recorded"), "an empty timeline is not playback");
  assert.ok(elements.videoTimelineTrack.innerHTML.includes("video-timeline-empty"), "the empty track is rendered");

  const renderedAlerts = elements.alertsList.innerHTML;
  assert.ok(renderedAlerts.includes('data-camera-name="Gate"'), "alerts carry the camera name for selection");
  assert.ok(renderedAlerts.includes("person"), "the backend event_type is displayed");

  assert.equal(a3.timestamp < a1.timestamp, true, "the fixture keeps the ordering meaningful");
  console.log("3519 camera review: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
