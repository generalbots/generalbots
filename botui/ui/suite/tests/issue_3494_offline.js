#!/usr/bin/env node
"use strict";

/*
 * #3494 — Explorer: move with destination/count/conflict preview, spring-open,
 * descendant rejection, partial-failure reporting, undo of successful moves
 * only, and a Drive-scoped Chat handoff. Offline contract checks over the
 * committed source plus the pure descendant guard in a VM.
 *
 * Run: node botui/ui/suite/tests/issue_3494_offline.js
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
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const html = read("botui/ui/suite/drive/drive.html");
const move = read("botui/ui/suite/drive/modules/13_move.js");
const assist = read("botui/ui/suite/drive/ask-assistant.js");
const css = read("botui/ui/suite/drive/drive.css");

/* ── Tree, breadcrumb and list carry drag + Move to picker ────────────── */
check(move.includes('row.setAttribute("draggable", "true")') &&
  move.includes('application/x-gb-drive-paths'),
  "file rows are draggable with a typed payload");
check(move.includes('data-type="folder"][data-path') && move.includes("move-drop-target"),
  "folders are drop targets");
check(move.includes("DriveMove.springTimer = setTimeout") &&
  move.includes("loadFiles(folder.dataset.path"),
  "hovering a folder springs it open");
check(move.includes("function openMovePicker(paths)") && move.includes("moveFolderOptions()"),
  "an equivalent Move to picker is available without dragging");
check(move.indexOf("moveFolderOptions()") !== -1 &&
  move.includes("function moveSelectedPaths()"), "the picker works on the current selection");

/* ── Destination, item count and conflicts before committing ──────────── */
check(move.includes("drive-move-selected") || move.includes('"{count} item(s) selected"'),
  "the picker states how many items will move");
check(move.includes("drive-move-destination") && move.includes("Destination folder"),
  "the picker names the destination");
check(move.includes("function moveConflictNames") && move.includes("move-destination-preview") ||
  move.includes("drive-move-preview"),
  "the destination preview is built before the write");
check(move.includes("stage.conflicts.length") && move.includes("move-conflicts"),
  "name conflicts are reported before committing");
check(move.includes("Conflicts could not be checked"), "an unknown conflict check is explicit");
check(move.includes("destPaths") && move.includes("same-folder"),
  "an unchanged destination is refused");

/* ── Descendant rejection and cancel-mid-hover ────────────────────────── */
check(move.includes("function moveCheckDescendants") && move.includes("drive-move-descendant"),
  "moving a folder into its own descendant is rejected");
check(move.includes("dragleave") && move.includes('folder.dataset.moveOver = ""'),
  "leaving a hovered folder clears the drop and spring timer");
check(move.includes("event.dataTransfer.types.includes") && move.includes("event.preventDefault()"),
  "only a real drive-paths drag starts the spring-open");

/* ── Mixed permissions, partial failures and undo ─────────────────────── */
check(move.includes("drive-move-partial") && move.includes("Moved {moved} item(s); {failed} failed."),
  "a partial failure is reported with both counts");
check(move.includes("DriveMove.history.push({ at: Date.now(), moves: results.moved })"),
  "only successful moves enter the undo history");
check(move.includes("function undoLastMove") && move.includes("drive-move-undo"),
  "a short operation history offers undo");
check(move.includes("DriveMove.history.length > 20") &&
  move.includes("DriveMove.history.shift()"),
  "the history stays short");
check(move.includes("drive-move-undo-partial") && move.includes("drive-move-undone"),
  "undo reports partial failures separately from success");
check(!/localStorage|sessionStorage/.test(move) && move.includes("var DriveMove = {"),
  "the history lives in the module and survives list refreshes without stale storage");

/* ── Contextual Chat: approved item names only, no URLs or bodies ─────── */
check(html.includes("/suite/js/entity-chat-app.js") && html.includes("/suite/css/entity-chat-app.css"),
  "Drive uses the shared Assistant/Chat style");
check(assist.includes("window.GBAppAssist.mount") && assist.includes('app: "drive"'),
  "the handoff is mounted for the Drive selection");
check(assist.includes("function selectedNames()") &&
  assist.includes('.split("/").filter(Boolean).pop()'),
  "only the last path segment (the display name) is attached");
check(assist.includes("How should I organize this selection?"),
  "the requested organizer question is offered");
check(!/getSignedUrl|signed|https?:\/\/|body:|file\.content/i.test(assist),
  "storage URLs and raw file bodies never leave the app");
check(assist.includes("function recheck()") && assist.includes("return names.every"),
  "the selected files are rechecked against the live listing");
check(!/sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(/.test(assist),
  "the handoff never sends automatically");
check(assist.includes("optIn: false"), "sharing the selection stays opt-in");

/* ── Assistant style and keyboard/touch alternatives ──────────────────── */
check(!/(^|[^.\w$])alert\s*\(/.test(move + assist), "no blocking browser alert is used");
check(move.includes("onclick=") || move.includes('button.addEventListener("click"'),
  "Move to is a real button as well as a drag target");
check(html.includes('id="drive-ask-assistant"') && html.includes("aria-label=\"Ask assistant\""),
  "the assistant trigger is a named control");
check(/@media/.test(css) || html.includes("@media"),
  "the file list has narrow-window rules");

/* Runtime proof of the descendant guard. */
const sandbox = {
  window: {},
  document: { querySelector: function (selector) { return null; } },
  CSS: { escape: function (value) { return String(value); } },
  MutationObserver: function () { return { observe: function () {} }; },
  setTimeout: function () { return 1; },
  clearTimeout: function () {},
};
sandbox.window.gbT = function (key, fallback) { return fallback || key; };
vm.createContext(sandbox);
vm.runInContext(move, sandbox);
const folders = { "/a": true, "/a/b": true };
sandbox.document.querySelector = function (selector) {
  const match = /data-path="([^"]+)"/.exec(selector);
  const candidate = match ? match[1] : "";
  return folders[candidate] ? { dataset: { type: "folder" } } : null;
};
check(sandbox.moveCheckDescendants(["/a"], "/a/b") === "/a",
  "a folder cannot move into its own descendant");
check(sandbox.moveCheckDescendants(["/a"], "/other") === null,
  "a sibling destination is allowed");
check(sandbox.moveCheckDescendants(["/a/b"], "/a") === null,
  "a child may move up into its parent");

console.log("issue_3494_offline: " + passed + " checks passed");
