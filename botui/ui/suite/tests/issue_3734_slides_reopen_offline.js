#!/usr/bin/env node
"use strict";

/*
 * #3734 — Slides replaced an edited deck when a read failed during rename or
 * a Drive PPTX reopen.
 *
 * Offline regression:
 *   1. Runs the shipped slides/modules/99_init.js in a vm with a rendered
 *      edited deck and a failing /api/slides/<id> read: the active deck id is
 *      not retargeted, the deck view is not swapped, the status line is the
 *      retryable message and a retry control re-runs the same read.
 *   2. Does the same for a Drive PPTX reopen (download/import fails).
 *   3. Runs the shipped slides/modules/01b_save_close.js: a rename refused
 *      with deck_read_failed keeps the edited title, reports the rename retry
 *      and is not treated as a local-only deck; retry saves it.
 *   4. Pins the server paths that made the replacement possible: a save or
 *      re-open may only treat PRESENTATION_NOT_FOUND as "new"; every other
 *      read error answers deck_read_failed/retryable and writes nothing, and
 *      a rename never creates a deck.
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

function fakeButton(tag) {
  return {
    tagName: String(tag || "button").toUpperCase(),
    type: "",
    className: "",
    textContent: "",
    style: {},
    parentNode: null,
    listeners: {},
    setAttribute(name, value) { this[name] = String(value); },
    addEventListener(name, handler) { this.listeners[name] = handler; },
    click() { if (this.listeners.click) return this.listeners.click(); return undefined; }
  };
}

function statusRegion() {
  return {
    textContent: "",
    hidden: true,
    children: [],
    appendChild(node) {
      this.children.push(node);
      node.parentNode = this;
      return node;
    },
    removeChild(node) {
      const at = this.children.indexOf(node);
      if (at >= 0) this.children.splice(at, 1);
      return node;
    },
    querySelector(selector) {
      if (selector !== ".save-status-retry") return null;
      return this.children.filter(function (child) {
        return child && child.className === "save-status-retry";
      })[0] || null;
    }
  };
}

function makeScope(controls) {
  const title = { value: "Edited deck", setAttribute() {} };
  const status = controls ? statusRegion() : { textContent: "" };
  const view = { dataset: { presentationId: "edited-deck" } };
  return {
    title,
    status,
    view,
    querySelector(selector) {
      if (selector === "#presTitle") return title;
      if (selector === "#saveStatus") return status;
      if (selector === "#slides-tools-status") return status;
      if (selector.indexOf(".sl-view") !== -1) return view;
      return null;
    }
  };
}

function boot(scope, fetchImpl, locationSearch, options) {
  options = options || {};
  const swaps = [];
  const document = {
    readyState: "loading",
    addEventListener() {},
    querySelector() { return scope; }
  };
  if (options.controls) document.createElement = fakeButton;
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

function failureBody(message) {
  return {
    ok: false,
    status: 503,
    json() {
      return Promise.resolve({
        error: message,
        code: "deck_read_failed",
        retryable: true
      });
    }
  };
}

async function a_failed_deck_read_keeps_the_edited_deck() {
  const scope = makeScope();
  const app = boot(scope, function (url) {
    check(url === "/api/slides/failed-deck", "re-open reads the requested deck");
    return Promise.resolve(failureBody("Could not read the presentation."));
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

async function a_failed_deck_read_offers_a_retry_that_re_reads() {
  const scope = makeScope(true);
  const calls = [];
  const app = boot(scope, function (url) {
    calls.push(url);
    if (calls.length === 1) {
      return Promise.resolve(failureBody("Could not read the presentation."));
    }
    return Promise.resolve({
      ok: true,
      status: 200,
      json() {
        return Promise.resolve({
          id: "failed-deck",
          name: "Recovered deck",
          slides: [],
          theme: {}
        });
      }
    });
  }, "", { controls: true });

  app.sandbox.loadDeckById("failed-deck");
  await flush();
  await flush();

  const retry = app.scope.status.children.filter(function (node) {
    return node && node.className === "save-status-retry";
  })[0];
  check(!!retry, "a failed re-open offers a retry control");
  check(retry && retry.textContent === "Try again",
    "the retry control is labelled");
  check(retry && retry.style.minHeight === "44px",
    "the retry control keeps a 44 px touch target");

  retry.click();
  await flush();
  await flush();

  check(calls.length === 2, "the retry re-runs the same deck read");
  check(app.sandbox.__SLIDES_PRESENTATION_ID === "failed-deck",
    "only a successful retry retargets the open deck");
  check(app.scope.title.value === "Recovered deck",
    "the recovered deck title lands after the retry");
}

async function a_failed_drive_reopen_keeps_the_edited_deck() {
  const scope = makeScope(true);
  const calls = [];
  const app = boot(scope, function (url) {
    calls.push(url);
    check(url === "/api/files/download-inline", "Drive reopen downloads the source first");
    return Promise.resolve(failureBody("Could not read the file."));
  }, "?file=deck.pptx&bucket=notes", { controls: true });
  app.sandbox.loadDrivePresentationIntoApp();
  await flush();
  await flush();

  check(app.sandbox.__SLIDES_PRESENTATION_ID === "edited-deck",
    "a failed Drive reopen keeps the edited deck id");
  check(app.scope.status.textContent.indexOf("current deck was not changed") !== -1,
    "a failed Drive reopen reports a retryable error");
  check(app.swaps.length === 0,
    "a failed Drive reopen does not swap the edited deck view");
  const retry = app.scope.status.children.filter(function (node) {
    return node && node.className === "save-status-retry";
  })[0];
  check(!!retry, "a failed Drive reopen offers a retry control");

  retry.click();
  await flush();
  await flush();
  check(calls.length === 2, "the Drive reopen retry re-downloads the source");
  check(app.sandbox.__SLIDES_PRESENTATION_ID === "edited-deck",
    "the Drive retry failure still keeps the edited deck");
}

function renameApp() {
  const title = {
    value: "Edited deck",
    listeners: {},
    addEventListener(name, handler) { this.listeners[name] = handler; },
    getAttribute(name) { return name === "hx-post" ? "/api/slides/save" : null; }
  };
  const status = statusRegion();
  const app = {
    isConnected: true,
    contains(node) { return node === title; },
    querySelector(selector) {
      if (selector === "#presTitle") return title;
      if (selector === "#slides-tools-status") return status;
      if (selector === "#saveStatus") return status;
      return null;
    }
  };
  const listeners = {};
  const document = {
    readyState: "complete",
    querySelector(selector) {
      return selector === '[data-gb-app="slides"]' ? app : null;
    },
    createElement(tag) { return fakeButton(tag); },
    addEventListener(name, handler) { listeners[name] = handler; }
  };
  const state = { mode: "fail", requests: 0 };
  const sandbox = {
    console,
    Promise,
    setTimeout,
    clearTimeout,
    document,
    getSlidesPresentationId() { return "deck1"; },
    gbT(key, fallback) { return fallback || key; },
    fetch: async function (url) {
      if (url === "/api/slides/save") {
        state.requests += 1;
        if (state.mode === "fail") {
          return {
            ok: false,
            status: 503,
            json: async function () {
              return {
                success: false,
                code: "deck_read_failed",
                error: "Could not read the presentation. Your current deck was not changed — try again.",
                retryable: true
              };
            }
          };
        }
        return {
          ok: true,
          status: 200,
          json: async function () {
            return {
              success: true,
              id: "deck1",
              fidelity: "model_only",
              target: { bucket: "gbo", path: "users/user-a/presentations/deck1.json", in_place: true }
            };
          }
        };
      }
      return { ok: true, status: 200, json: async function () { return { success: true }; } };
    }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(readSuite("slides/modules/01b_save_close.js"), sandbox, { filename: "01b_save_close.js" });
  return { sandbox, title, status, listeners, state, close: sandbox.GBSlidesClose };
}

async function a_refused_rename_keeps_the_title_and_offers_a_retry() {
  const app = renameApp();
  check(!!app.close, "the Slides close module exposes its API");

  const body = {
    success: false,
    code: "deck_read_failed",
    error: "Could not read the presentation. Your current deck was not changed — try again.",
    retryable: true
  };
  app.listeners["htmx:beforeRequest"]({
    detail: { path: "/api/slides/save", verb: "POST", elt: app.title }
  });
  app.listeners["htmx:afterRequest"]({
    detail: {
      path: "/api/slides/save",
      successful: false,
      elt: app.title,
      xhr: { status: 503, responseText: JSON.stringify(body) }
    }
  });

  check(app.title.value === "Edited deck",
    "a refused rename keeps the edited title in the field");
  check(app.status.textContent.indexOf("Could not rename the presentation") !== -1,
    "the status names the retryable rename failure");
  check(app.status.textContent.indexOf("no server copy") === -1,
    "a deck read failure is not reported as a local-only deck");
  check(app.close.notPersisted() === false,
    "the edited deck still has a server copy");
  check(app.close.hasUnsaved() === true,
    "the refused rename stays unsaved and blocks a silent close");
  const retry = app.status.children.filter(function (node) {
    return node && node.className === "save-status-retry";
  })[0];
  check(!!retry, "the refused rename offers a retry control");

  app.state.mode = "ok";
  const retried = await app.close.retry();
  check(retried === true, "the retry saves the kept title once the read recovers");
  check(app.state.requests === 1, "the retry posts the rename again");
  check(app.title.value === "Edited deck",
    "the retried rename uses the title the user edited");
  check(app.close.hasUnsaved() === false, "a successful retry clears the unsaved state");
}

function the_server_never_builds_a_blank_deck_for_a_read_failure() {
  const save = readRepo("botserver/crates/botslides/src/handlers/presentations/save.rs");
  check(save.indexOf("load_stored_for_save") !== -1,
    "save/rename loads through the not-found-only helper");
  check(save.indexOf("Err(error) => {") !== -1 && save.indexOf("deck_read_failure(error)") !== -1,
    "save/rename returns the retryable read failure instead of a fresh deck");
  check(save.indexOf(".await\n            .ok()") === -1,
    "the old .ok()/unwrap_or_else blank-deck fallback is gone");
  check(save.indexOf("handle_save_presentation_with_policy") !== -1 &&
    save.indexOf("allow_create") !== -1,
    "rename runs the save policy with creation disabled");
  check(save.indexOf("refusing to rename missing deck") !== -1,
    "a rename of a missing deck is refused instead of creating one");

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
    ["slides-deck-read-retry", "slides-deck-open-from-drive-retry", "slides-deck-rename-retry",
      "slides-retry-action"]
      .forEach(function (key) {
        check(catalog.indexOf(key + " =") !== -1, locale + " defines " + key);
      });
  });
}

(async function run() {
  await a_failed_deck_read_keeps_the_edited_deck();
  await a_failed_deck_read_offers_a_retry_that_re_reads();
  await a_failed_drive_reopen_keeps_the_edited_deck();
  await a_refused_rename_keeps_the_title_and_offers_a_retry();
  the_server_never_builds_a_blank_deck_for_a_read_failure();
  every_locale_has_the_retry_message();
  console.log("PASS issue_3734_slides_reopen_offline (" + passed + " checks)");
})().catch(function (error) {
  console.error("FAIL issue_3734_slides_reopen_offline");
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
