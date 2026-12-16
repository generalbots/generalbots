#!/usr/bin/env node
"use strict";

/*
 * #4197/#4200 — local blank deck present/export, explicit save destination,
 * device/Drive file browser, source/save-target header and local-only badges.
 *
 * Offline regression (source inspection + small vm runs; no server/browser):
 *   1. A local blank deck presents directly from the current scene without a
 *      presenter/start request or connecting a collaboration room, and save
 *      requests that need a durable deck ask Save and continue / Cancel first.
 *   2. Cancelling the destination saves nothing; confirming posts the captured
 *      scene once and records the returned Drive save target.
 *   3. The export form and handler have a heading/filename/format/progress/
 *      Close, keep the selection on retry and localize every failure reason.
 *   4. The server export route distinguishes unsaved, deleted, unreadable and
 *      unavailable decks instead of returning raw 404/Drive errors.
 *   5. Files / first use expose New, Open from device, Open from Drive, Recent,
 *      search, source/last-opened/location/preview, a file menu delete and
 *      empty/permission/unavailable/read-failure states; drag/drop and
 *      Ctrl/Cmd+O open device files; the local-only object badge only appears
 *      when objects exist and names them outside the slide.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4197_4200_slides_local_deck_offline.js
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

function fakeElement(tag) {
  return {
    tagName: String(tag || "div").toUpperCase(),
    type: "",
    className: "",
    id: "",
    value: "",
    hidden: true,
    textContent: "",
    style: {},
    attrs: {},
    children: [],
    parentNode: null,
    listeners: {},
    setAttribute: function (name, value) {
      this.attrs[name] = String(value);
      if (name === "id") this.id = String(value);
      if (name === "class") this.className = String(value);
    },
    getAttribute: function (name) {
      return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null;
    },
    addEventListener: function (name, handler) { this.listeners[name] = handler; },
    appendChild: function (child) {
      this.children.push(child);
      child.parentNode = this;
      return child;
    },
    removeChild: function (child) {
      const at = this.children.indexOf(child);
      if (at >= 0) this.children.splice(at, 1);
      return child;
    },
    querySelector: function (selector) {
      if (selector === ".save-status-retry") {
        return this.children.filter(function (child) { return child.className === "save-status-retry"; })[0] || null;
      }
      return null;
    }
  };
}

function closeSandbox() {
  const title = fakeElement("input");
  title.id = "presTitle";
  title.value = "Local deck";
  const status = fakeElement("div");
  status.id = "slides-tools-status";
  const app = {
    isConnected: true,
    contains: function (node) { return node === title; },
    querySelector: function (selector) {
      if (selector === "#presTitle") return title;
      if (selector === "#slides-tools-status") return status;
      return null;
    }
  };
  const listeners = {};
  const document = {
    readyState: "complete",
    createElement: function (tag) { return fakeElement(tag); },
    querySelector: function (selector) {
      return selector === '[data-gb-app="slides"]' ? app : null;
    },
    addEventListener: function (name, handler) { listeners[name] = handler; }
  };
  const meta = {
    id: "local-deck-id",
    persisted: false,
    source: { kind: "new" },
    saveTarget: null,
    notice: "",
    localOnlyObjects: []
  };
  let headerUpdates = 0;
  const requests = [];
  let confirmAnswer = false;
  const sandbox = {
    console: console,
    Promise: Promise,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    document: document,
    getSlidesPresentationId: function () { return meta.id; },
    gbT: function (key, fallback) { return fallback || key; },
    gbSlidesDeckMeta: function () { return meta; },
    gbSlidesDeckIsLocal: function () { return meta.persisted === false; },
    gbSlidesUpdateDeckHeader: function () { headerUpdates += 1; },
    gbSlidesCaptureDeckPayload: function (id) {
      return {
        id: id,
        name: title.value,
        slides: [{
          id: "slide-1",
          layout: "blank",
          elements: [{ id: "el-1", element_type: "text", x: 10, y: 20, width: 200, height: 50,
            rotation: 0, content: { text: "Hello" }, style: {}, animations: [], z_index: 0, locked: false }],
          background: { bg_type: "solid", color: "#ffffff" }
        }]
      };
    },
    fetch: async function (url, options) {
      requests.push({ url: url, options: options });
      if (url === "/api/slides/save") {
        return {
          ok: true,
          status: 200,
          json: async function () {
            return {
              success: true,
              id: "local-deck-id",
              fidelity: "model_only",
              target: { bucket: "gbo", path: "users/user-a/presentations/local-deck-id.json", in_place: true }
            };
          }
        };
      }
      return { ok: true, status: 200, json: async function () { return { success: true }; } };
    }
  };
  sandbox.window = sandbox;
  sandbox.GBModal = {
    confirm: function (message, options, onYes, onNo) {
      setTimeout(function () { confirmAnswer ? onYes() : onNo(); }, 0);
    }
  };
  vm.runInNewContext(readSuite("slides/modules/01b_save_close.js"), sandbox,
    { filename: "01b_save_close.js" });
  return {
    sandbox: sandbox,
    meta: meta,
    requests: requests,
    title: title,
    setConfirm: function (value) { confirmAnswer = value; },
    headerUpdates: function () { return headerUpdates; }
  };
}

function presentSandbox() {
  const scope = {
    dataset: {},
    querySelector: function () { return null; }
  };
  const document = {
    readyState: "loading",
    addEventListener: function () {},
    querySelector: function (selector) {
      if (selector === '[id^="window-body-slides"]') return scope;
      return null;
    }
  };
  const requests = [];
  let presented = 0;
  let connected = 0;
  const sandbox = {
    console: console,
    document: document,
    Date: Date,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Promise: Promise,
    setTimeout: function (fn) { fn(); return 0; },
    clearTimeout: function () {},
    crypto: { randomUUID: function () { return "local-deck-id"; } },
    URLSearchParams: URLSearchParams,
    htmx: { process: function () {}, ajax: function () {} },
    location: { search: "", href: "http://localhost:3000/slides" },
    __gbAppParams__: {},
    __SLIDES_PRESENTATION_ID: "local-deck-id",
    gbT: function (key, fallback) { return fallback || key; },
    GBCollab: {
      connect: function () { connected += 1; },
      disconnect: function () {}
    },
    GBSlidesStartPresent: function () { presented += 1; },
    fetch: function (url) { requests.push(url); return Promise.resolve({ ok: true, json: function () { return Promise.resolve({}); } }); }
  };
  sandbox.window = sandbox;
  vm.runInNewContext(readSuite("slides/modules/98_open_guard.js"), sandbox, { filename: "98_open_guard.js" });
  vm.runInNewContext(readSuite("slides/modules/99_init.js"), sandbox, { filename: "99_init.js" });
  return {
    sandbox: sandbox,
    presented: function () { return presented; },
    connected: function () { return connected; },
    requests: requests
  };
}

(async function run() {
  // 1. The local deck presents from the current scene without network or collab.
  const present = presentSandbox();
  present.sandbox.loadNewBlankDeck();
  check(present.sandbox.gbSlidesDeckMeta().persisted === false,
    "a new blank deck is recorded as local-only");
  check(present.connected() === 0,
    "a new local deck does not connect a collaboration room");
  check(present.sandbox.GBSlidesPresent() === true,
    "present starts locally even without a stored deck");
  check(present.presented() === 1, "the local preview command starts the show");
  check(present.requests.filter(function (url) {
    return String(url).indexOf("/api/slides/presenter/start") !== -1;
  }).length === 0, "local preview never calls the stored-deck presenter route");

  // 2. Save-and-continue asks first, cancels silently, and saves once on confirm.
  const close = closeSandbox();
  close.title.value = "Local deck";
  close.setConfirm(false);
  const cancelled = await close.sandbox.GBSlidesClose.ensurePersisted({ purpose: "pptx" });
  check(cancelled && cancelled.cancelled === true && cancelled.ok === false,
    "cancelling the destination returns a cancelled result");
  check(close.requests.length === 0,
    "cancelling the destination never posts a save or creates a Drive file");
  close.setConfirm(true);
  const saved = await close.sandbox.GBSlidesClose.ensurePersisted({ purpose: "pptx" });
  check(saved.ok === true && saved.id === "local-deck-id",
    "Save and continue persists the active deck");
  const saves = close.requests.filter(function (req) { return req.url === "/api/slides/save"; });
  check(saves.length === 1, "Save and continue writes one deck object");
  const body = JSON.parse(saves[0].options.body);
  check(body.id === "local-deck-id" && body.slides && body.slides.length === 1 &&
    body.slides[0].elements[0].content.text === "Hello",
    "the captured current scene is sent to the save endpoint");
  check(close.meta.persisted === true &&
    close.meta.saveTarget.path === "users/user-a/presentations/local-deck-id.json",
    "the header metadata records the actual save target");
  check(close.headerUpdates() > 0, "the document header is refreshed after saving");

  // 3. Source contracts across UI modules.
  const init = readSuite("slides/modules/99_init.js");
  [
    "slidesDeckMeta", "updateSlidesDeckHeader", "slides-deck-source-target",
    "slides-source-device", "slides-source-drive", "slides-target-local",
    "GBSlidesPresent", "gbSlidesOpenFromDevice", "openDevicePresentation",
    "slides-open-loading", "slides-open-invalid", "slides-open-permission",
    "slides-open-cancelled", "gbSlidesCaptureDeckPayload", "data-slides-open-cancel",
    "data-slides-open-retry", "data-slides-open-progress", "gb:slides-deck-open",
    "importFidelityNotice", "read-only, approximated or left out on export",
    "key === 'o'", "key === 'f5'", "dragover", "drop"
  ].forEach(function (needle) {
    check(init.indexOf(needle) !== -1, "99_init carries " + needle);
  });
  const closeSrc = readSuite("slides/modules/01b_save_close.js");
  [
    "ensurePersisted", "confirmSaveDestination", "slides-save-continue-body",
    "Save and continue", "persistDeck", "persistInFlight", "slides-save-offline",
    "slides-save-denied", "slides-save-unavailable", "gbSlidesEnsurePersisted"
  ].forEach(function (needle) {
    check(closeSrc.indexOf(needle) !== -1, "01b_save_close carries " + needle);
  });

  const files = readSuite("slides/modules/04c_sidebar_files.js");
  [
    "data-slides-files-action", "slides-open-device", "slides-open-drive",
    "slides-open-recent", "data-slides-files-search", "data-slides-file-preview",
    "data-slides-file-menu", "data-slides-file-delete", "slides-files-permission",
    "slides-files-unavailable", "slides-files-read-failure", "slides-files-empty",
    "slides-drive-file-meta", "data-slides-drive-open", "deletePresentation",
    "data-slides-start-actions"
  ].forEach(function (needle) {
    check(files.indexOf(needle) !== -1, "04c_sidebar_files carries " + needle);
  });

  const om = readSuite("slides/modules/48_om_canvas.js");
  check(om.indexOf("localObjectList") !== -1 &&
    om.indexOf("localObjectName") !== -1 &&
    om.indexOf("slides-om-local-only-objects") !== -1,
    "the local-only badge names affected objects");
  check(om.indexOf("if (!objects.length)") !== -1 &&
    om.indexOf("parent.appendChild(badge)") !== -1,
    "the local-only badge appears only when objects exist and outside the layer");
  check(om.indexOf("data-om-local-objects") !== -1,
    "the badge identifies the local-only object ids");

  const toolbar = readSuite("slides/modules/08_toolbar.js");
  [
    "gbSlidesExportFailureMessage", "slides-export-unsaved", "slides-export-not-found",
    "slides-export-denied", "slides-export-unavailable", "slides-export-offline",
    "data-slides-export-close", "gbSlidesSetExportProgress",
    "ensurePersisted", "gbSlidesActiveDeckId", "GBSlidesSavePptx",
    "x-gb-pptx-fidelity", "before the browser starts the download"
  ].forEach(function (needle) {
    check(toolbar.indexOf(needle) !== -1, "08_toolbar carries " + needle);
  });
  check(toolbar.indexOf("GBToasts.show(\"Export\", error.message") === -1,
    "export no longer leaks raw HTTP errors through a duplicate toast");

  const form = readRepo("botserver/crates/botslides/src/ui_fragments/toolbar/slide_forms.rs");
  [
    "slides-export-title", "name=\"filename\"", "name=\"format\"",
    "data-slides-export-progress", "data-slides-export-bar", "data-slides-export-close",
    "selected", "data-slides-export-submit"
  ].forEach(function (needle) {
    check(form.indexOf(needle) !== -1, "export form carries " + needle);
  });

  const exportHandler = readRepo("botserver/crates/botslides/src/handlers/export.rs");
  [
    "slides_export_unsaved", "slides_export_not_found", "slides_export_read_failed",
    "slides_export_unavailable", "PRESENTATION_NOT_FOUND", "\"retryable\": true"
  ].forEach(function (needle) {
    check(exportHandler.indexOf(needle) !== -1, "export handler maps " + needle);
  });
  check(exportHandler.indexOf("Json(serde_json::json!({ \"error\": e }))") === -1,
    "the export handler no longer echoes raw read errors as a 404");

  console.log("PASS issue_4197_4200_slides_local_deck_offline (" + passed + " checks)");
})().catch(function (error) {
  console.error("FAIL issue_4197_4200_slides_local_deck_offline");
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
