#!/usr/bin/env node
"use strict";

/*
 * #4036 — a late segment save erased newer typing or reopened the previous
 * draft. Loads the shipped translation/modules/05_actions.js against a
 * synthetic GBTranslation state and holds editSegment replies.
 *
 * No browser, server, database or network.
 * Run: node botui/ui/suite/tests/issue_4036_translation_stale_save_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SOURCE = path.resolve(__dirname, "../translation/modules/05_actions.js");

let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function boot() {
  const calls = { renderSegments: 0, clear: [], status: [] };
  const pending = [];
  const state = {
    draft: { id: "draft-1", segments: [{ id: "seg-1", target: "old" }] },
    activeDraftId: "draft-1",
    loadSequence: 1,
    saveSequence: 0,
    latestSaveBySegment: {},
    segmentRevisions: { "seg-1": 1 },
    dirtySegments: { "seg-1": "new typing" },
    dirtyDraftId: "draft-1",
    busy: false,
    drafts: [],
    versions: [],
  };
  const api = {
    editSegment() {
      return new Promise((resolve) => {
        pending.push({ resolve });
      });
    },
    getDraft(id) {
      return Promise.resolve({ draft: { id, segments: [{ id: "seg-1", target: "server" }] } });
    },
    versions() {
      return Promise.resolve({ versions: [] });
    },
  };
  const render = {
    segments() { calls.renderSegments += 1; },
    draftMeta() {},
    versions() {},
    drafts() {},
  };
  const A = {
    state,
    api,
    render,
    dirty: { resetFor() {}, clear(segmentId) { calls.clear.push(segmentId); } },
    t(key) { return key; },
    setStatus(message, kind) { calls.status.push({ message, kind }); },
  };
  const document = {
    getElementById() { return null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
  };
  const window = { GBTranslation: A };
  const sandbox = { window, document, console, setTimeout, clearTimeout, Promise, String, Object, Array };
  sandbox.window.document = document;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: SOURCE });
  return { A, calls, pending, state };
}

(async () => {
  // A late reply for the same segment must not erase typing that happened after
  // the request started.
  let run = boot();
  run.A.actions.saveSegment("seg-1", { language: "pt-BR", text: "old" });
  check(run.pending.length === 1, "editSegment is in flight");

  run.state.segmentRevisions["seg-1"] = 2; // the user kept typing
  run.state.dirtySegments["seg-1"] = "new typing";
  run.pending[0].resolve({ draft: { id: "draft-1", segments: [{ id: "seg-1", target: "old" }] } });
  await new Promise((resolve) => setTimeout(resolve, 20));

  check(run.calls.renderSegments === 0, "the stale reply does not re-render the segments");
  check(run.calls.clear.length === 0, "the newer typing is still marked dirty");
  check(run.state.dirtySegments["seg-1"] === "new typing", "the newer text survives the late save");
  check(!run.calls.status.some((entry) => entry.message === "translation-notice-saved"),
    "the late reply does not announce the segment as saved");

  // A reply for the previous draft must not replace the current draft.
  run = boot();
  run.A.actions.saveSegment("seg-1", { language: "pt-BR", text: "old" });
  check(run.pending.length === 1, "editSegment is in flight on draft-1");

  const opened = run.A.actions.openDraft("draft-2");
  await opened;
  await new Promise((resolve) => setTimeout(resolve, 10));
  check(run.state.draft.id === "draft-2", "draft-2 is the open draft");
  check(run.state.activeDraftId === "draft-2", "draft-2 is the active draft id");

  run.pending[0].resolve({ draft: { id: "draft-1", segments: [{ id: "seg-1", target: "old" }] } });
  await new Promise((resolve) => setTimeout(resolve, 20));

  check(run.state.draft.id === "draft-2", "the late draft-1 reply does not reopen draft-1");
  check(!run.calls.status.some((entry) => entry.message === "translation-notice-saved"),
    "the late draft-1 reply does not announce a save on draft-2");

  console.log("issue_4036_translation_stale_save: " + passed + " checks passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
