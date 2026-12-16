#!/usr/bin/env node
"use strict";

/* #3708 — Chat attachment and voice inputs are consolidated without hiding
   recording or disclosure. Offline DOM: parses the shipped composer/sheet,
   runs 79_intake_sheet.js and 79b_voice_settings.js against a small DOM and
   checks the six adapters still keep their names and handlers. */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var dom = require("./issue_3843_stream_selection_dom");

var SUITE = path.resolve(__dirname, "..");
var PASS = 0;
var FAIL = 0;

function read(rel) { return fs.readFileSync(path.join(SUITE, rel), "utf8"); }
function test(name, fn) {
  try {
    fn();
    PASS++;
    console.log("PASS " + name);
  } catch (error) {
    FAIL++;
    console.log("FAIL " + name + " — " + (error && error.message));
    if (process.env.GB_TEST_STACK && error && error.stack) console.log(error.stack);
  }
}
function assert(condition, message) {
  if (!condition) throw new Error(message || "assertion failed");
}
function id(document, value) {
  var nodes = document.querySelectorAll("#" + value);
  assert(nodes.length === 1, "#" + value + " must appear once, found " + nodes.length);
  return nodes[0];
}

var html = read("partials/chat.html");
var start = html.indexOf('<form class="input-container chat-composer"');
var end = html.indexOf('<div class="entity-card-tooltip"');
assert(start >= 0 && end > start, "shipped composer and intake sheet are present");
var fragment = html.slice(start, end);

var document = new dom.GDocument();
document.body.innerHTML = fragment;
document.readyState = "complete";
document.hidden = false;
document.visibilityState = "visible";

function Event(type, options) {
  this.type = type;
  this.bubbles = !!(options && options.bubbles);
  this.cancelable = !!(options && options.cancelable);
  this.defaultPrevented = false;
}
function CustomEvent(type, options) {
  Event.call(this, type, options);
  this.detail = (options || {}).detail;
}
function DataTransfer() {
  var list = [];
  this.items = {
    add: function (file) { if (file) list.push(file); },
    list: list,
  };
}
function MemoryStorage() {
  this.data = {};
  this.getItem = function (key) { return this.data[key] === undefined ? null : this.data[key]; };
  this.setItem = function (key, value) { this.data[key] = String(value); };
  this.removeItem = function (key) { delete this.data[key]; };
}
var session = new MemoryStorage();
var windowListeners = {};
function noop() {}
var windowStub = {
  document: document,
  localStorage: session,
  sessionStorage: session,
  navigator: { language: "en", mediaDevices: null },
  addEventListener: function (type, fn) {
    (windowListeners[type] || (windowListeners[type] = [])).push(fn);
  },
  removeEventListener: noop,
  dispatchEvent: function (event) {
    if (!event.preventDefault) event.preventDefault = function () {};
    if (!event.stopPropagation) event.stopPropagation = function () {};
    if (!event.stopImmediatePropagation) event.stopImmediatePropagation = function () {};
    (windowListeners[event.type] || []).slice().forEach(function (fn) { fn.call(windowStub, event); });
    return true;
  },
  matchMedia: function () { return { matches: false, addEventListener: noop, addListener: noop }; },
  setTimeout: function () { return 0; },
  clearTimeout: noop,
  setInterval: function () { return 1; },
  clearInterval: noop,
  getComputedStyle: function () { return { getPropertyValue: function () { return ""; } }; },
  gbT: function (key, fallback) { return fallback; },
  GBToasts: { show: noop },
  Event: Event,
  CustomEvent: CustomEvent,
  DataTransfer: DataTransfer,
};
windowStub.window = windowStub;
windowStub.self = windowStub;
windowStub.globalThis = windowStub;

var context = vm.createContext({
  window: windowStub,
  document: document,
  navigator: windowStub.navigator,
  localStorage: session,
  Event: Event,
  CustomEvent: CustomEvent,
  DataTransfer: DataTransfer,
  console: console,
  setTimeout: windowStub.setTimeout,
  clearTimeout: windowStub.clearTimeout,
  setInterval: windowStub.setInterval,
  clearInterval: windowStub.clearInterval,
  Math: Math,
  Date: Date,
  JSON: JSON,
  Object: Object,
  Array: Array,
  String: String,
  Number: Number,
  Error: Error,
  Promise: Promise,
});

vm.runInContext(read("chat/modules/79_intake_sheet.js"), context, { filename: "79_intake_sheet.js" });

test("the six adapters still exist once, with their original names and ids", function () {
  var drive = document.createElement("button");
  drive.id = "driveAttachBtn";
  drive.setAttribute("aria-label", "Attach from Drive");
  document.body.appendChild(drive);
  var expected = {
    messageFile: null,
    cameraFileInput: null,
    driveAttachBtn: "Attach from Drive",
    ttsToggle: "Auto-read replies: off",
    voiceBtn: "Voice input — click to speak",
    voiceDuplexBtn: "Continuous voice — speak and listen hands-free",
  };
  Object.keys(expected).forEach(function (value) {
    var node = id(document, value);
    if (expected[value]) assert(node.getAttribute("aria-label") === expected[value], value + " keeps its name");
  });
  assert(id(document, "fileBtn").getAttribute("for") === "messageFile", "Add still targets the same input");
  assert(id(document, "messageFile").hasAttribute("multiple"), "local file input keeps multiple");
  assert(id(document, "cameraFileInput").getAttribute("capture") === "environment", "camera capture kept");
});

test("Add opens one chooser with files, photos, camera and Drive", function () {
  var sheet = id(document, "gbIntakeSheet");
  var rows = sheet.querySelectorAll(".gb-intake-row[data-gb-intake]");
  assert(rows.length === 4, "four Add sources, found " + rows.length);
  assert(sheet.querySelectorAll('[data-gb-intake="file"]').length === 1, "File row");
  assert(sheet.querySelectorAll('[data-gb-intake="photos"]').length === 1, "Photos row");
  assert(sheet.querySelectorAll('[data-gb-intake="camera"]').length === 1, "Camera row");
  assert(sheet.querySelectorAll('[data-gb-intake="drive"]').length === 1, "Drive row");
  assert(sheet.querySelectorAll('[data-gb-intake="voice"]').length === 0, "Voice is no longer an Add source");
  assert(sheet.querySelectorAll(".gb-intake-privacy").length === 1, "Add chooser keeps a privacy note");
  id(document, "fileBtn").focus();
  id(document, "fileBtn").click();
  assert(sheet.hidden === false, "desktop Add opens the chooser");
  document.dispatchEvent({ type: "keydown", key: "Escape", preventDefault: noop });
  assert(sheet.hidden === true, "Escape closes the chooser");
  assert(document.activeElement === id(document, "fileBtn"), "focus returns to Add");
  windowStub.dispatchEvent(new CustomEvent("gb-chat-ready"));
  assert(document.querySelectorAll("#gbIntakePhotosInput").length === 1,
    "re-ready keeps one photos picker instead of cloning inputs");
});

test("Drive and camera reuse their existing adapters, and unavailable states explain", function () {
  var sheet = id(document, "gbIntakeSheet");
  var drive = id(document, "driveAttachBtn");
  var driveClicks = 0;
  drive.addEventListener("click", function () { driveClicks++; });
  id(document, "fileBtn").focus();
  id(document, "fileBtn").click();
  sheet.querySelector('[data-gb-intake="drive"]').click();
  assert(driveClicks === 1, "Drive row clicks the shipped Drive button");
  assert(sheet.hidden === true, "chooser yields to the Drive picker");

  var camera = id(document, "cameraBtn");
  var cameraClicks = 0;
  camera.addEventListener("click", function () { cameraClicks++; });
  id(document, "fileBtn").focus();
  id(document, "fileBtn").click();
  sheet.querySelector('[data-gb-intake="camera"]').click();
  assert(sheet.querySelector("#gbIntakeConsent").hidden === false, "camera disclosure appears before device access");
  assert(cameraClicks === 0, "camera device does not start before consent");
  sheet.querySelector("[data-gb-intake-allow]").click();
  assert(cameraClicks === 1, "Allow starts the shipped camera adapter");
  assert(session.getItem("gb-intake-consent-camera") === "allowed", "camera choice is remembered");

  drive.parentNode.removeChild(drive);
  id(document, "fileBtn").focus();
  id(document, "fileBtn").focus();
  id(document, "fileBtn").click();
  sheet.querySelector('[data-gb-intake="drive"]').click();
  assert(sheet.hidden === false, "chooser stays open when Drive is unavailable");
  assert(/Drive is not available/.test(id(document, "gbIntakeStatus").textContent), "unavailable Drive is explained");
  document.dispatchEvent({ type: "keydown", key: "Escape", preventDefault: noop });
});

var fake = {
  recording: false,
  duplex: false,
  started: 0,
  start: function () {
    this.recording = true;
    this.started += 1;
    windowStub.dispatchEvent(new CustomEvent("gb-voice-state", { detail: { phase: "listening" } }));
  },
  stop: function () {
    this.recording = false;
    windowStub.dispatchEvent(new CustomEvent("gb-voice-state", { detail: { phase: "idle" } }));
  },
  setDuplex: function (value) {
    this.duplex = !!value;
    windowStub.dispatchEvent(new CustomEvent("gb-voice-duplex", { detail: { enabled: this.duplex } }));
  },
  isRecording: function () { return this.recording; },
  isDuplex: function () { return this.duplex; },
};
windowStub.GBVoice = fake;
vm.runInContext(read("chat/modules/79b_voice_settings.js"), context, { filename: "79b_voice_settings.js" });

test("Voice asks for one consent, then keeps recording visible with text, timer and Stop", function () {
  session.removeItem("gb-intake-consent-mic");
  id(document, "voiceBtn").focus();
  id(document, "voiceBtn").click();
  assert(fake.started === 0, "dictation does not start before consent");
  assert(id(document, "gbVoiceSettings").hidden === false, "Voice opens its labeled settings sheet");
  assert(id(document, "gbVoiceConsent").hidden === false, "microphone disclosure is visible");
  assert(/microphone/i.test(id(document, "gbVoiceConsentDetail").textContent), "disclosure explains microphone use");

  id(document, "gbVoiceSettings").querySelector("[data-gb-voice-allow]").click();
  assert(fake.started === 1, "Allow starts the existing dictation adapter");
  assert(session.getItem("gb-intake-consent-mic") === "allowed", "microphone choice is remembered");
  assert(id(document, "gbVoiceRecording").hidden === false, "recording strip stays visible inside the open sheet");
  assert(id(document, "gbVoiceRecording").parentNode.id === "gbVoiceSettingsRecording",
    "the same recording strip moves into the voice sheet");
  assert(id(document, "gbVoiceRecordingLabel").textContent === "Recording", "recording state is named");
  assert(id(document, "gbVoiceRecordingTimer").getAttribute("aria-hidden") === "true", "timer is not announced each second");
  assert(id(document, "gbVoiceRecordingLive").getAttribute("aria-live") === "polite", "one polite live region");
  assert(/started/i.test(id(document, "gbVoiceRecordingLive").textContent), "start is announced once");
  assert(id(document, "gbVoiceRecordingStop").textContent.trim() === "Stop", "visible Stop control");

  id(document, "gbVoiceRecordingStop").click();
  assert(fake.recording === false, "Stop ends the one-shot recording");
  assert(id(document, "gbVoiceRecording").hidden === true, "strip hides after stop");
  assert(/stopped/i.test(id(document, "gbVoiceRecordingLive").textContent), "stop is announced once");
});

test("continuous voice and read-aloud live in the labeled voice settings", function () {
  var list = id(document, "gbVoiceSettingsList");
  assert(id(document, "ttsToggle").parentNode === list, "read-aloud is in voice settings");
  assert(id(document, "voiceDuplexBtn").parentNode === list, "continuous voice is in voice settings");
  assert(id(document, "ttsToggle").getAttribute("aria-label") === "Auto-read replies: off", "read-aloud name kept");
  assert(id(document, "voiceDuplexBtn").getAttribute("aria-label") === "Continuous voice — speak and listen hands-free",
    "continuous voice name kept");
  var privacy = id(document, "gbVoiceSettings").querySelector(".gb-voice-settings-privacy");
  assert(privacy && /nothing is sent/i.test(privacy.textContent), "voice privacy disclosure stays visible");

  session.removeItem("gb-intake-consent-mic");
  id(document, "voiceDuplexBtn").click();
  assert(fake.duplex === false, "continuous voice does not start before consent");
  id(document, "gbVoiceSettings").querySelector("[data-gb-voice-allow]").click();
  assert(fake.duplex === true, "Allow starts continuous voice");
  assert(id(document, "gbVoiceRecordingLabel").textContent === "Live voice", "live state is visibly distinct");
  id(document, "gbVoiceRecordingStop").click();
  assert(fake.duplex === false, "Stop ends live voice");

  id(document, "voiceBtn").focus();
  id(document, "voiceBtn").click();
  document.dispatchEvent({ type: "keydown", key: "Escape", preventDefault: noop });
  assert(id(document, "gbVoiceSettings").hidden === true, "Escape closes voice settings");
  assert(id(document, "gbVoiceRecording").parentNode.id === "chatForm",
    "the recording strip returns to the composer when the sheet closes");
  assert(document.activeElement === id(document, "voiceBtn"), "focus returns to Voice");
});

test("dictation and camera stage an attachment instead of sending it", function () {
  var voice = read("chat/modules/76_voice.js");
  assert(!/window\.sendMessage\s*\(\s*""\s*\)/.test(voice), "voice no longer sends on completion");
  assert(/dispatchEvent\(new Event\("change"/.test(voice), "voice announces the staged attachment");
  assert(/chat-voice-attached/.test(voice), "voice tells the person to review and Send");
  assert(/getElapsedMs/.test(voice), "voice exposes elapsed recording time");

  var camera = read("chat/modules/77_camera.js");
  assert(!/window\.sendMessage\s*\(\s*""\s*\)/.test(camera), "camera no longer sends on capture");
  assert(/dispatchEvent\(new Event\("change"/.test(camera), "camera stages the photo");
  assert(/chat-camera-attached/.test(camera), "camera tells the person to review and Send");
});

test("backgrounding releases devices, stops recording and keeps drafts", function () {
  var voice = read("chat/modules/76_voice.js");
  assert(/addEventListener\("visibilitychange"/.test(voice), "voice watches visibility");
  assert(/addEventListener\("pagehide"/.test(voice), "voice releases on page hide");
  assert(/stopForPrivacy/.test(voice) && /stop\(true\)/.test(voice), "privacy stop discards an unfinished take");
  assert(/setDuplex\(false\)/.test(voice), "privacy stop ends live voice");
  assert(/getTracks\(\)\.forEach/.test(voice) && /track\.stop\(\)/.test(voice), "microphone tracks are stopped");
  var camera = read("chat/modules/77_camera.js");
  assert(/addEventListener\("visibilitychange"/.test(camera), "camera watches visibility");
  assert(/getTracks\(\)\.forEach/.test(camera) && /track\.stop\(\)/.test(camera), "camera tracks are stopped");
});

test("touch targets stay at least 44px and the sheets use identity tokens", function () {
  var css = read("chat/chat-media-inputs.css");
  ["gb-voice-recording", "gb-voice-recording-stop", "gb-voice-settings-row",
    "gb-voice-settings-consent-actions button"].forEach(function (name) {
    assert(css.indexOf(name) >= 0, name + " is styled");
  });
  assert(/min-height:\s*44px/.test(css), "44px floor is declared");
  assert(/min-width:\s*44px/.test(css), "44px Stop width is declared");
  assert(/var\(--id-/.test(css), "identity tokens are used");
  assert(/\.gb-voice-settings\[hidden\]\s*\{\s*display:\s*none/.test(css), "hidden sheet is removed from layout");
  var base = read("chat/chat-composer.css");
  assert(/\.gb-intake-row[\s\S]*?min-height:\s*52px/.test(base), "Add rows keep a 52px target");
  assert(/\.gb-intake-consent-actions button,[\s\S]*?\.gb-intake-cancel[\s\S]*?min-height:\s*44px/.test(base),
    "consent and cancel stay at 44px");
});

console.log("\n" + "=".repeat(68));
console.log("CHAT MEDIA INPUTS #3708 — OFFLINE RESULT");
console.log("=".repeat(68));
console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
console.log("=".repeat(68));
process.exitCode = FAIL > 0 ? 1 : 0;
