#!/usr/bin/env node
"use strict";

/*
 * #4097 — typing during Save marked unsent changes as saved. Loads the shipped
 * editor/modules/05_editor_save.js and resolves the write after newer typing.
 *
 * No browser, server, database or network.
 * Run: node botui/ui/suite/tests/issue_4097_editor_save_typing_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SOURCE = path.resolve(__dirname, "../editor/modules/05_editor_save.js");

let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function boot() {
  const writes = [];
  const states = [];
  const drafts = { cleared: [], persisted: [] };
  const pending = [];
  const E = {
    buffers: {},
    boot() {},
    activePath() { return "src/alpha.js"; },
    projectId() { return "project-alpha"; },
    showState(message, isError) { states.push({ message, isError: !!isError }); },
    renderTabs() {},
    renderChangedList() {},
    updateBar() {},
    syncDirtyIndicator() {},
    hideConflict() {},
    showConflict() {},
    fileUrl(filePath) { return "/api/vibe/projects/project-alpha/files/content?path=" + encodeURIComponent(filePath); },
    clearDraft(buffer) { drafts.cleared.push(buffer.path); },
    persistDraft(buffer) { drafts.persisted.push(buffer.path); },
    api(url, init) {
      if (init && init.method === "POST") {
        return new Promise((resolve) => {
          pending.push({
            url,
            body: JSON.parse(init.body),
            resolve: () => resolve({ ok: true, status: 200, json: async () => ({ ok: true }) }),
          });
        });
      }
      return Promise.resolve({
        ok: true,
        status: 200,
        json: async () => ({ content: "A" }),
      });
    },
  };
  const document = {
    readyState: "complete",
    getElementById() { return null; },
    addEventListener() {},
  };
  const window = { GBEditorChanges: E, gbT(key, fallback) { return fallback == null ? key : fallback; } };
  const sandbox = { window, document, console, setTimeout, clearTimeout, Promise, String, Object, Array, JSON };
  sandbox.window.document = document;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: SOURCE });
  return { E, writes, states, drafts, pending, window };
}

(async () => {
  const run = boot();
  const buffer = { path: "src/alpha.js", value: "A", saved: "A", server: "A", editRevision: 1 };
  run.E.buffers["src/alpha.js"] = buffer;

  const first = run.E.saveBuffer(buffer, false);
  await new Promise((resolve) => setTimeout(resolve, 10));
  check(run.pending.length === 1, "the first write is in flight");
  check(run.pending[0].body.content === "A", "the write submits the value at save time");

  // The user keeps typing while Save is in flight.
  buffer.value = "AB";
  buffer.editRevision = 2;

  // Ask for another Save while the first is still running.
  const second = run.E.saveBuffer(buffer, false);

  run.pending[0].resolve();
  await first;
  await new Promise((resolve) => setTimeout(resolve, 20));

  check(run.states.some((entry) => /Newer edits remain unsaved/.test(entry.message)),
    "the completed save says newer edits remain unsaved (got " +
    JSON.stringify(run.states.map((s) => s.message)) + ")");
  check(!run.states.some((entry) => entry.message === "Saved."),
    "it does not claim the buffer is fully saved");
  check(run.drafts.cleared.length === 0, "the draft is not cleared while newer edits remain");
  check(run.drafts.persisted.includes("src/alpha.js"), "the newer edits stay in a persisted draft");
  check(buffer.value === "AB", "the newer typing is not replaced");
  check(buffer.saved === "A", "only the submitted value is recorded as saved");

  // The queued Save runs after the first one and writes the newer value.
  await new Promise((resolve) => setTimeout(resolve, 20));
  check(run.pending.length === 2, "exactly one queued write follows (got " + run.pending.length + " writes)");
  check(run.pending[1].body.content === "AB", "the queued write carries the newer value");
  run.pending[1].resolve();
  await second;
  await new Promise((resolve) => setTimeout(resolve, 20));
  check(buffer.saved === "AB", "after the queued write the buffer is saved");

  console.log("issue_4097_editor_save_typing: " + passed + " checks passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
