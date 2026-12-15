#!/usr/bin/env node
"use strict";
/*
 * #4016 — Recent previews across source lists, without sharing/writing files.
 * Run: node botui/ui/suite/tests/issue_4016_preview_recents_offline.js
 * Offline only: synthetic files and tiny DOM, no browser/server/cargo.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const {
  ROOT, makeEnv, load, pathsJoin, flush,
} = require("./preview-window-fixture");

const SUITE = path.join(ROOT, "botui", "ui", "suite");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = ["preview-recent-toggle", "preview-recent-clear", "preview-recent-close",
  "preview-recent-empty", "preview-recent-remove", "preview-recent-open",
  "preview-recent-remove-label", "preview-recent-source-chat", "preview-recent-source-drive",
  "preview-recent-updated", "preview-recent-missing", "preview-recent-just-now",
  "preview-recent-minutes", "preview-recent-hours", "preview-recent-days",
  "preview-recent-unavailable", "preview-recent-removed", "preview-recent-history-cleared"];
let passed = 0;
function check(cond, label) { assert.ok(cond, label); passed += 1; }
function repoRead(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function appText(locale) { return repoRead("botlib/locales/" + locale + "/apps.ftl"); }
function fire(el, type, extra) {
  const ev = Object.assign({ type, target: el, preventDefault() {}, stopPropagation() {} }, extra || {});
  el.dispatchEvent(ev);
  return ev;
}
function clickPanel(panel, target) {
  fire(panel, "click", { target });
}
function openButtons(env) {
  return env.byId.gbPreviewRecentList.querySelectorAll("[data-recent-open]");
}
function fail404(env) {
  const waiting = env.pending.splice(0);
  waiting.forEach((entry) => entry.resolve({
    ok: false, status: 404,
    arrayBuffer: () => Promise.resolve(new ArrayBuffer(0)),
    text: () => Promise.resolve(""),
    json: () => Promise.resolve({}),
  }));
}
async function settle(env) {
  await failOrResolve(env);
  await flush(20);
}
async function failOrResolve(env, bytes) {
  const waiting = env.pending.splice(0);
  if (!waiting.length) return;
  const { respond } = require("./preview-window-fixture");
  waiting.forEach((entry) => respond(entry, bytes));
  await flush(20);
}
async function openFile(env, conversation, path, files, bytes) {
  env.context.GBPreview.open(conversation, path, files || null);
  await failOrResolve(env, bytes);
  await flush(20);
}

async function main() {
  // Wiring, localization and style contracts.
  LOCALES.forEach((locale) => {
    const ftl = appText(locale);
    KEYS.forEach((key) => check(new RegExp("^" + key + " = .+", "m").test(ftl), locale + " missing " + key));
  });
  const html = repoRead("botui/ui/suite/partials/preview.html");
  check(html.indexOf("04_recent.js") !== -1 && html.indexOf("04_recent.js") < html.indexOf("99_open.js"),
    "preview.html loads recents before the window controller");
  check(html.indexOf('id="gbPreviewRecentPanel"') !== -1 && html.indexOf('id="gbPreviewRecentToggle"') !== -1,
    "preview.html has the dismissible recents panel");
  const css = repoRead("botui/ui/suite/css/preview-window.css");
  check(css.indexOf(".gb-preview-recent") !== -1 && css.indexOf("min-block-size: 44px") !== -1,
    "recents use 44px touch targets");
  check(css.indexOf("var(--id-accent)") !== -1 && css.indexOf("var(--id-line)") !== -1 &&
    css.indexOf("@media (max-width: 600px)") !== -1 && css.indexOf("minmax(0, 1fr)") !== -1,
    "recents use identity tokens and a narrow non-scrolling layout");
  const registry = repoRead("botserver/src/apps/registry/entries_extra.rs");
  check(/app_internal\(AppSpec \{[\s\S]*?id: "preview"/.test(registry),
    "Preview stays internal and outside the launcher");

  // A -> B -> A yields A, B; same basename from different origins stays distinct.
  const env = makeEnv({ conversation: "conv-a", path: "output/report.png" });
  env.addGroup("conv-a", ["output/a1.png", "output/report.png"]);
  env.addGroup("conv-b", ["docs/report.png"]);
  const fetchUrls = [];
  const originalFetch = env.context.fetch;
  env.context.fetch = function (url) { fetchUrls.push(String(url)); return originalFetch(url); };
  const { N } = load(env);
  await failOrResolve(env);
  await flush(20);
  check(N.recents.entries().length === 1 && N.recents.entries()[0].origin === "chat:conv-a",
    "a successful render records the first reference");
  await openFile(env, "conv-b", "docs/report.png", ["docs/report.png"]);
  let entries = N.recents.entries();
  check(entries.length === 2 && entries[0].origin === "chat:conv-b" && entries[1].origin === "chat:conv-a",
    "B becomes most recent while A remains");
  await openFile(env, "conv-a", "output/report.png", ["output/a1.png", "output/report.png"]);
  entries = N.recents.entries();
  check(entries.length === 2 && entries[0].origin === "chat:conv-a" && entries[1].origin === "chat:conv-b",
    "A -> B -> A yields A, B without duplicate entries");
  check(entries[0].name === "report.png" && entries[1].name === "report.png" &&
    entries[0].fileId !== entries[1].fileId,
    "equal basenames stay distinct by origin and stable identity");
  const listText = env.byId.gbPreviewRecentList.textContent;
  check(listText.indexOf("conv-a") !== -1 && listText.indexOf("conv-b") !== -1 &&
    listText.indexOf("output") !== -1 && listText.indexOf("docs") !== -1,
    "list shows source and location hints for equal basenames");

  // Failed loads and background refreshes never add or reorder entries.
  const orderBefore = N.recents.entries().map((e) => e.fileId).join("|");
  env.context.GBPreview.open("conv-a", "output/missing.png", ["output/missing.png"]);
  fail404(env);
  await flush(20);
  check(N.recents.entries().map((e) => e.fileId).join("|") === orderBefore,
    "a failed load never adds or reorders entries");
  env.pending.splice(0);
  const poll = env.intervals[env.intervals.length - 1];
  if (typeof poll === "function") poll();
  await failOrResolve(env);
  await flush(20);
  check(N.recents.entries().map((e) => e.fileId).join("|") === orderBefore,
    "a background refresh never adds or reorders entries");

  // Updated version and missing version are explained.
  await openFile(env, "conv-a", "output/report.png", ["output/a1.png", "output/report.png"], [9, 9, 9, 9]);
  entries = N.recents.entries();
  check(entries[0].updated === true && env.byId.gbPreviewRecentList.textContent.indexOf("Updated version") !== -1,
    "reopening a changed file explains the updated version");
  await openFile(env, "conv-b", "docs/report.png", ["docs/report.png"]);
  env.context.GBPreview.open("conv-b", "docs/report.png", ["docs/report.png"]);
  fail404(env);
  await flush(20);
  const missing = N.recents.entries().find((e) => e.origin === "chat:conv-b");
  check(missing && missing.available === false && env.byId.gbPreviewRecentList.textContent.indexOf("Missing") !== -1,
    "reopening a removed file marks it missing");
  check(env.byId.gbPreviewStatus.textContent.indexOf("no longer available") !== -1,
    "missing reopen explains availability to the user");

  // Return preserves original sibling list, zoom, fit and scroll; no write/share calls.
  await openFile(env, "conv-a", "output/report.png", ["output/a1.png", "output/report.png"]);
  env.context.GBPreview.setZoom(1.5, false);
  env.byId.gbPreviewBody.scrollTop = 88;
  await openFile(env, "conv-b", "docs/report.png", ["docs/report.png"]);
  const buttons = openButtons(env);
  const rowA = env.byId.gbPreviewRecentList.querySelector('[data-recent-origin="chat:conv-a"]');
  check(rowA && rowA.querySelector("[data-recent-open]"), "recent row exposes a return action");
  const openA = rowA.querySelector("[data-recent-open]");
  env.byId.gbPreviewRecentPanel.hidden = false;
  clickPanel(env.byId.gbPreviewRecentPanel, openA);
  await failOrResolve(env);
  await flush(20);
  check(N.state.path === "output/report.png" && N.state.index === 1 &&
    pathsJoin(N.state.files) === "output/a1.png|output/report.png",
    "return reopens the exact item with its original sibling list");
  check(Math.abs(N.state.zoom - 1.5) < 0.001 && N.state.fit === false &&
    env.byId.gbPreviewBody.scrollTop === 88,
    "return restores zoom, fit and scroll");
  check(fetchUrls.every((url) => url.indexOf("/api/agent/vm/file?") === 0),
    "recents only reuse preview reads; they never call share or write APIs");

  // Bounded list, remove and clear without deleting files or fetching.
  for (let i = 0; i < 9; i += 1) {
    await openFile(env, "conv-a", "output/p" + i + ".png", ["output/p" + i + ".png"]);
  }
  check(N.recents.entries().length === 8, "recent history is bounded");
  const beforeRemove = env.pending.length;
  const removeBtn = env.byId.gbPreviewRecentList.querySelector("[data-recent-remove]");
  clickPanel(env.byId.gbPreviewRecentPanel, removeBtn);
  check(N.recents.entries().length === 7 && env.pending.length === beforeRemove,
    "Remove drops only the reference and sends no request");
  const clear = env.byId.gbPreviewRecentClear;
  fire(clear, "click");
  check(N.recents.entries().length === 0 && env.pending.length === beforeRemove,
    "Clear history removes references without deleting files");
  check(env.byId.gbPreviewRecentList.textContent.indexOf("No recent previews yet.") !== -1,
    "empty recents panel has a concise empty state");
  check(env.messages.children.length > 0, "host files remain after clearing history");

  // Scope isolation: another account/workspace sees its own empty list, then old scope returns.
  check(N.recents.scopeKey().indexOf("user-a") === -1, "storage key does not expose raw account id");
  await openFile(env, "conv-a", "output/report.png", ["output/report.png"]);
  const oldKey = N.recents.scopeKey();
  const saved = env.context.localStorage.getItem(oldKey);
  check(saved && saved.indexOf("report.png") !== -1, "references persist in scoped storage");
  env.context.__GB_SESSION__ = { user_id: "user-b", workspace_id: "workspace-b" };
  env.emit("gb:session:ready", {});
  check(N.recents.entries().length === 0 && N.recents.scopeKey() !== oldKey,
    "switching account/workspace isolates the recent list");
  env.context.__GB_SESSION__ = { user_id: "user-a", workspace_id: "workspace-a" };
  env.emit("gb:session:ready", {});
  check(N.recents.entries().length >= 1 && N.recents.scopeKey() === oldKey,
    "returning to the original scope restores only its entries");

  // Dismissible panel, keyboard navigation and focus restoration.
  await openFile(env, "conv-b", "docs/report.png", ["docs/report.png"]);
  const toggle = env.byId.gbPreviewRecentToggle;
  const panel = env.byId.gbPreviewRecentPanel;
  fire(toggle, "click");
  check(panel.hidden === false && toggle.getAttribute("aria-expanded") === "true",
    "toggle opens the dismissible recents panel");
  const focusables = openButtons(env);
  check(env.document.activeElement === focusables[0], "opening the panel focuses the first recent item");
  const list = env.byId.gbPreviewRecentList;
  env.document.activeElement = focusables[0];
  fire(list, "keydown", { key: "ArrowDown" });
  check(env.document.activeElement === focusables[1], "ArrowDown moves to the next recent item");
  fire(list, "keydown", { key: "ArrowUp" });
  check(env.document.activeElement === focusables[0], "ArrowUp moves back to the previous recent item");
  fire(list, "keydown", { key: "End" });
  check(env.document.activeElement === focusables[focusables.length - 1], "End reaches the last recent item");
  fire(list, "keydown", { key: "Home" });
  check(env.document.activeElement === focusables[0], "Home returns to the first recent item");
  env.document.activeElement = focusables[0];
  const closedBefore = env.wm.closed.length;
  env.emit("keydown", { key: "Escape", preventDefault() {} });
  check(panel.hidden === true && toggle.getAttribute("aria-expanded") === "false",
    "Escape dismisses the panel first");
  check(env.wm.closed.length === closedBefore, "Escape on the panel does not close the preview window");
  check(env.document.activeElement === toggle, "closing the panel restores focus to its trigger");

  console.log(passed + " passed, 0 failed");
}
main().catch((err) => { console.error("FAIL:", err && err.stack ? err.stack : err); process.exit(1); });
