#!/usr/bin/env node
"use strict";

/*
 * #3734 — Slides replaced an edited deck when a read failed during rename or
 * a Drive PPTX reopen.
 *
 * Offline regression:
 *   1. Runs the shipped slides/modules/99_init.js in a vm with a rendered
 *      edited deck and a failing /api/slides/<id> read: the active deck id is
 *      not retargeted, the deck view is not swapped and the status line is the
 *      retryable message.
 *   2. Does the same for a Drive PPTX reopen (download/import fails).
 *   3. Pins the server paths that made the replacement possible: a save or
 *      re-open may only treat PRESENTATION_NOT_FOUND as "new"; every other
 *      read error answers deck_read_failed/retryable and writes nothing.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3734_slides_reopen_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function readRepo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function makeScope() {
  const title = { value: "Edited deck", setAttribute() {}, };
  const status = { textContent: "" };
  const view = { dataset: { presentationId: "edited-deck" } };
  const scope = {
    title,
    status,
    view,
    querySelector(selector) {
      if (selector === "#presTitle") return title;
      if (selector === "#saveStatus") return status;
      if (selector.indexOf(".sl-view") !== -1) return view;
      return null;
    }
  };
  return scope;
}

function boot(scope, fetchImpl, locationSearch) {
  const swaps = [];
  const document = {
    readyState: "loading",
    addEventListener() {},
    querySelector() { return scope; }
  };
  const sandbox = {
    console,
    document,
    Date,
    JSON,
    Object,
    Array,
    String,
    RegExp,
    Math,
    Number,
    Promise,
    URLSearchParams,
    setTimeout(fn) { fn(); return 0; },
    clearTimeout() {},
    fetch: fetchImpl,
    htmx: { ajax(url, options) { swaps.push({ url: url, options: options }); } },
    addEventListener() {},
    location: { search: locationSearch || "" },
    __gbAppParams__: {},
    __SLIDES_PRESENTATION_ID: "edited-deck",
    gbT(key, fallback) { return fallback || key; }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(readSuite("slides/modules/98_open_guard.js"), sandbox, { filename: "98_open_guard.js" });
  vm.runInContext(readSuite("slides/modules/99_init.js"), sandbox, { filename: "99_init.js" });
  return { sandbox, scope, swaps };
}

async function a_failed_deck_read_keeps_the_edited_deck() {
  const scope = makeScope();
  const app = boot(scope, function (url) {
    check(url === "/api/slides/failed-deck", "re-open reads the requested deck");
    return Promise.resolve({
      ok: false,
      status: 503,
      json() {
        return Promise.resolve({
          error: "Could not read the presentation.",
          code: "deck_read_failed",
          retryable: true
        });
      }
    });
  });
  app.sandbox.loadDeckById("failed-deck");
  await flush();
  await flush();

  check(app.sandbox.__SLIDES_PRESENTATION_ID === "edited-deck",
    "a failed read must not retarget saves at the unread deck");
  check(app.scope.title.value === "Edited deck",
    "the title of the edited deck is kept");
  check(app.scope.status.textContent.indexOf("current deck was not changed") !== -1,
    "the status line is the retryable message");
  check(app.swaps.length === 0,
    "the rendered edited deck is not replaced by an error/blank fragment");
}

async function a_failed_drive_reopen_keeps_the_edited_deck() {
  const scope = makeScope();
  const app = boot(scope, function (url) {
    check(url === "/api/files/download-inline", "Drive reopen downloads the source first");
    return Promise.resolve({
      ok: false,
      status: 503,
      json() {
        return Promise.resolve({
          error: "Could not read the file.",
          code: "deck_read_failed",
          retryable: true
        });
      }
    });
  }, "?file=deck.pptx&bucket=notes");
  app.sandbox.loadDrivePresentationIntoApp();
  await flush();
  await flush();

  check(app.sandbox.__SLIDES_PRESENTATION_ID === "edited-deck",
    "a failed Drive reopen keeps the edited deck id");
  check(app.scope.status.textContent.indexOf("current deck was not changed") !== -1,
    "a failed Drive reopen reports a retryable error");
  check(app.swaps.length === 0,
    "a failed Drive reopen does not swap the edited deck view");
}

function the_server_never_builds_a_blank_deck_for_a_read_failure() {
  const save = readRepo("botserver/crates/botslides/src/handlers/presentations/save.rs");
  check(save.indexOf("load_stored_for_save") !== -1,
    "save/rename loads through the not-found-only helper");
  check(save.indexOf("Err(error) => {") !== -1 && save.indexOf("deck_read_failure(error)") !== -1,
    "save/rename returns the retryable read failure instead of a fresh deck");
  check(save.indexOf(".await\n            .ok()") === -1,
    "the old .ok()/unwrap_or_else blank-deck fallback is gone");

  const reopen = readRepo("botserver/crates/botslides/src/handlers/import.rs");
  check(reopen.indexOf("Err(error) if error == PRESENTATION_NOT_FOUND => {}") !== -1,
    "a Drive reopen only creates when the stable id is genuinely new");
  check(reopen.indexOf("refusing to replace deck {id}: read failed") !== -1,
    "a Drive reopen refuses to rebuild an unread deck");
  check(reopen.indexOf("deck_read_failure(error)") !== -1,
    "a Drive reopen answers the retryable read failure");

  const presentations = readRepo("botserver/crates/botslides/src/handlers/presentations.rs");
  check(presentations.indexOf('"code": "deck_read_failed"') !== -1,
    "the shared error names the machine code deck_read_failed");
  check(presentations.indexOf('"retryable": true') !== -1,
    "the shared error is marked retryable");
  check(presentations.indexOf("if error == PRESENTATION_NOT_FOUND") !== -1,
    "only a real not-found is a 404");

  const storage = readRepo("botserver/crates/botslides/src/storage.rs");
  check(storage.indexOf("pub const PRESENTATION_NOT_FOUND") !== -1,
    "the not-found sentinel is shared, not a loose string at each call site");
}

function every_locale_has_the_retry_message() {
  const locales = fs.readdirSync(path.join(ROOT, "botlib/locales"))
    .filter(function (name) { return fs.statSync(path.join(ROOT, "botlib/locales", name)).isDirectory(); });
  locales.forEach(function (locale) {
    const catalog = fs.readFileSync(
      path.join(ROOT, "botlib/locales", locale, "ui-apps-runtime.ftl"), "utf8");
    ["slides-deck-read-retry", "slides-deck-open-from-drive-retry", "slides-deck-rename-retry"]
      .forEach(function (key) {
        check(catalog.indexOf(key + " =") !== -1, locale + " defines " + key);
      });
  });
}

(async function run() {
  await a_failed_deck_read_keeps_the_edited_deck();
  await a_failed_drive_reopen_keeps_the_edited_deck();
  the_server_never_builds_a_blank_deck_for_a_read_failure();
  every_locale_has_the_retry_message();
  console.log("PASS issue_3734_slides_reopen_offline (" + passed + " checks)");
})().catch(function (error) {
  console.error("FAIL issue_3734_slides_reopen_offline");
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
