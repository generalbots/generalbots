#!/usr/bin/env node
"use strict";

/*
 * #4015 — Save to Drive sent Alpha's bytes under Beta's filename after Next.
 * Loads the shipped js/preview-window/99_open.js and holds the Alpha bytes,
 * navigates to Beta, then resolves the read and inspects the write body.
 *
 * No browser, server or database.
 * Run: node botui/ui/suite/tests/issue_4015_preview_save_target_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SOURCE = path.resolve(__dirname, "../js/preview-window/99_open.js");
const ALPHA = Buffer.from("FIRST");

let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

(async () => {
  const writes = [];
  const toasts = [];
  const statuses = [];
  let releaseAlpha = null;

  const state = {
    conversation: "conversation-alpha",
    path: "Alpha.txt",
    generation: 1,
    files: ["Alpha.txt", "Beta.txt"],
    bound: false,
    timer: null,
    polls: 0,
  };

  const N = {
    state,
    byId() { return null; },
    status(message, kind) { statuses.push({ message, kind }); },
    authHeaders(extra) { return Object.assign({}, extra || {}); },
    fetchPreviewFile() {
      return new Promise((resolve) => { releaseAlpha = () => resolve(new Uint8Array(ALPHA)); });
    },
    fileUrl() { return ""; },
    mimeOf() { return "text/plain"; },
    signatureOf() { return "sig"; },
    render() {},
    siblingPaths() { return ["Alpha.txt", "Beta.txt"]; },
    discoverSiblings() {},
    focusAttachment() {},
    focusPreview() {},
    previewOwnsFocus() { return true; },
    setZoom() {},
    recents: null,
    revoke() {},
  };

  const document = {
    __gb_mod_preview_window: N,
    readyState: "complete",
    activeElement: null,
    addEventListener() {},
  };
  const fetch = async function (url, init) {
    if (String(url) === "/api/files/buckets") {
      return { ok: true, status: 200, json: async () => [{ name: "user.gbai" }] };
    }
    if (String(url) === "/api/files/write") {
      writes.push(JSON.parse(init.body));
      return { ok: true, status: 200, json: async () => ({ ok: true }) };
    }
    return { ok: true, status: 200, json: async () => ({}) };
  };
  const window = {
    gbT(key, fallback) { return fallback == null ? key : fallback; },
    GBToasts: { show() { toasts.push(Array.prototype.slice.call(arguments)); } },
    location: { search: "" },
  };
  const sandbox = {
    window, document, fetch, console, setTimeout, clearTimeout,
    Uint8Array, Buffer, Date, JSON, Object, String, Array, Promise,
    btoa: (value) => Buffer.from(value, 'binary').toString('base64'),
    atob: (value) => Buffer.from(value, 'base64').toString('binary'),
  };
  sandbox.window.document = document;
  sandbox.window.fetch = fetch;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: SOURCE });

  check(typeof N.saveToDrive === "function", "saveToDrive is exposed");

  N.saveToDrive();
  await new Promise((resolve) => setTimeout(resolve, 10));

  // The reader moves to Beta before Alpha's bytes arrive.
  state.path = "Beta.txt";
  state.generation = 2;
  releaseAlpha();
  await new Promise((resolve) => setTimeout(resolve, 20));

  check(writes.length === 1, "one write was produced (got " + writes.length + ")");
  check(writes[0].path === "Alpha.txt",
    "Alpha's bytes are written to Alpha.txt, not Beta.txt (got " + (writes[0] && writes[0].path) + ")");
  check(Buffer.from(writes[0].content, "base64").toString("utf8") === "FIRST",
    "the written bytes are Alpha's FIRST content");
  check(!statuses.some((entry) => /Saved to Drive/i.test(entry.message)),
    "the now-Beta viewer does not claim the save in its own status line");
  check(toasts.some((args) => /Saved to Drive/.test(String(args[0])) && String(args[1]).indexOf("Alpha.txt") !== -1),
    "the completion is reported against the original Alpha name");

  console.log("issue_4015_preview_save_target: " + passed + " checks passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
