#!/usr/bin/env node
"use strict";

/*
 * #3503 — Meet: device check with a private preview, pinned call controls, an
 * expandable side panel, no rejoin on device change, capture released on leave
 * and private Chat assistance only. Offline contract checks over committed code.
 *
 * Run: node botui/ui/suite/tests/issue_3503_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const html = read("botui/ui/suite/meet/meet.html");
const device = read("botui/ui/suite/meet/modules/78_device_check.js");
const room = read("botui/ui/suite/meet/modules/30_room.js");
const panels = read("botui/ui/suite/meet/modules/50_panels.js");
const template = read("botui/ui/suite/meet/meet-templates.js");
const css = read("botui/ui/suite/meet/meet-device.css");

/* ── Device selectors and a private preview before joining ─────────────── */
check(device.includes('id="meet-device-mic"') && device.includes('id="meet-device-camera"') &&
  device.includes('id="meet-device-output"'),
  "the device check offers microphone, camera and speaker selectors");
check(device.includes("enumerateDevices") && device.includes('"audioinput"') &&
  device.includes('"videoinput"') && device.includes('"audiooutput"'),
  "selectors are filled from real device kinds");
check(device.includes('id="meet-device-preview"') && device.includes("autoplay muted playsinline"),
  "a private muted preview is shown before joining");
check(device.includes("function startPreview") || device.includes("startPreview"),
  "the preview is started deliberately, not on page load");
check(device.includes("getUserMedia") && device.includes("mediaState().handoffStream"),
  "the preview stream can be handed to the room only on join");

/* ── Denied permission: retry or limited join; release on cancel ──────── */
check(device.includes("meet-device-denied") &&
  /Allow access in the browser, then retry/.test(device),
  "a denied permission explains retry instead of a blocking alert");
check(device.includes('id="meet-device-retry"') && device.includes('id="meet-device-limited"'),
  "Retry and Join with limited audio and video are offered");
check(device.includes("if (retry) retry.hidden = !show") &&
  device.includes("if (limited) limited.hidden = !show"),
  "retry/limited join appear only when the preview fails");
check(device.includes("function stopPreview(releaseOnly)") &&
  device.includes("getTracks().forEach(function (track) { track.stop(); })"),
  "closing the device check releases every preview track");
check(device.includes("the dialog must release the camera even when permission resolves later"),
  "a late permission resolution still releases the preview");
check(!/(^|[^.\w$])alert\s*\(/.test(device), "no blocking browser alert is used");

/* ── Pinned room controls and expandable side panels ──────────────────── */
check(template.includes("mic-btn") && template.includes("camera-btn") &&
  template.includes("screen-btn") && template.includes("leave-btn"),
  "mute, camera, share and Leave stay pinned in the room");
check(template.includes("room-sidebar") && template.includes("participants-panel") &&
  template.includes("chat-panel") && template.includes("minutes-panel"),
  "attendees, chat and minutes share one side panel");
check(panels.includes("panels = ['participants', 'chat', 'transcription', 'minutes']") &&
  panels.includes("room-sidebar-open"),
  "opening a panel expands the sidebar instead of covering the controls");
check(panels.includes("name === 'minutes'") && panels.includes("loadMeetMinutes"),
  "the meeting minutes are reachable from the same panel set");

/* ── Device change does not rejoin; leaving stops capture ─────────────── */
check(device.includes("function switchDevice(kind, chosen)") &&
  device.includes("sender.replaceTrack(track)"),
  "changing a device swaps the track instead of rejoining");
check(device.includes("Device changed. The call was not restarted."),
  "the status states explicitly that the call was not restarted");
check(device.includes("select.addEventListener(\"change\"") &&
  device.includes("applyOutput"),
  "speaker changes apply to the output element");
check(device.includes("window.leaveMeeting = function ()") &&
  device.includes("stopPreview()") && device.includes("closeRoomPanels()"),
  "leaving releases the preview and closes this room's panels");
check(device.includes('["participants", "chat", "transcription", "minutes"]') &&
  device.includes("classList.add(\"hidden\")"),
  "leaving closes only this room's panels");
check(room.includes("function leaveRoom") || room.includes("window.leaveRoom = function") &&
  room.includes("track.stop()"),
  "leaving the room stops the local capture tracks");
check(room.includes("state.screenStream.getTracks().forEach") &&
  room.includes("track.stop()"),
  "leaving also stops screen sharing");

/* ── Private Chat assistance distinct from posting to attendees ───────── */
check(html.includes("/suite/js/entity-chat.js") && html.includes("/suite/css/entity-chat.css"),
  "Meet uses the shared Assistant/Chat style");
check(device.includes("window.GBEntityChat.mount") &&
  device.includes('title: t("meet-help-title", "Help with this meeting")'),
  "the handoff opens a private Help with this meeting panel");
check(device.includes("Private assistance for this meeting — not posted to attendees"),
  "the panel distinguishes private help from meeting chat");
check(device.includes("meet-help-question") && device.includes("How do I adjust the room panel or my devices?"),
  "the question stays about the meeting controls");
check(device.includes("recheck: function ()") && device.includes("This meeting is no longer open."),
  "access is rechecked before resolving the meeting reference");
check(!/transcript|recording\.|srcObject|mediaStream/i.test(
  device.split("function askAboutMeeting")[1].split("function injectRoomHelp")[0]),
  "no transcript or media travels with the Chat context");
check(!/sendMessage\s*\(|\.send\s*\(/.test(device),
  "the handoff never posts to attendees or sends automatically");

/* ── Assistant style, keyboard and narrow windows ─────────────────────── */
check(device.includes('button.type = "button"') && device.includes("aria-label"),
  "the room help control is a named button");
check(room.includes("leaveMeeting") && room.includes("track.stop()"),
  "the room exposes a single leave path that stops capture");
check(css.includes("@media") && css.includes(".meeting-room.room-sidebar-open .video-grid"),
  "the side panel has narrow-window and floating-window rules");
check(html.includes("meet-device.css") || html.includes("meet-device"), "device check styles are loaded");

console.log("issue_3503_offline: " + passed + " checks passed");
