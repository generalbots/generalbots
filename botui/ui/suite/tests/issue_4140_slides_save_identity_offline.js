#!/usr/bin/env node
"use strict";

/*
 * #4140 — a new Slides deck was acknowledged as saved while it stayed local,
 * and closing the editor discarded it with no confirmation.
 *
 * Offline regression:
 *   1. A save success must name the durable object identity; with it the close
 *      hook flushes and closes without a prompt.
 *   2. A refused save (503 slides_save_unavailable) and a legacy 200 model-only
 *      receipt without an identity are both "not saved": the close hook keeps
 *      the deck open, shows an explicit retry and never reports success. An
 *      identity-less `target` (`bucket`/`path` both empty) is the same case for
 *      the shared receipt, which must not paint "Saved" either.
 *   3. Retrying after the storage comes back saves the title, clears the local
 *      state and lets the next close succeed.
 *   4. Pins the server contract: no success without an object and a typed,
 *      retryable refusal when Drive persistence is unavailable.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4140_slides_save_identity_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
const MODULE = path.join(SUITE, "slides", "modules", "01b_save_close.js");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function readRepo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function wait(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms); });
}

function element(id) {
  return {
    id: id,
    type: "",
    className: "",
    style: {},
    value: id === "presTitle" ? "Quarterly Review" : "",
    hidden: true,
    textContent: "",
    children: [],
    listeners: {},
    isConnected: true,
    addEventListener: function (name, handler) { this.listeners[name] = handler; },
    appendChild: function (node) { this.children.push(node); },
    getAttribute: function (name) {
      return name === "hx-post" ? "/api/slides/save" : null;
    }
  };
}

const title = element("presTitle");
const status = element("slides-tools-status");
const app = {
  isConnected: true,
  contains: function (node) { return node === title; },
  querySelector: function (selector) {
    if (selector === "#presTitle") return title;
    if (selector === "#slides-tools-status") return status;
    return null;
  }
};
const documentListeners = {};
const document = {
  readyState: "complete",
  querySelector: function (selector) {
    return selector === '[data-gb-app="slides"]' ? app : null;
  },
  createElement: function () { return element(""); },
  addEventListener: function (name, handler) { documentListeners[name] = handler; }
};

const responses = {
  durable: {
    success: true,
    id: "deck1",
    fidelity: "model_only",
    target: { bucket: "gbo", path: "users/user-a/presentations/deck1.json", in_place: true },
    message: "Saved to users/user-a/presentations/deck1.json"
  },
  legacy: {
    success: true,
    id: "deck1",
    fidelity: "model_only",
    message: "Presentation saved successfully"
  },
  // A serialised default `SaveTargetInfo`: the object is present but carries no
  // bucket or path, so it names no durable deck identity.
  emptyTarget: {
    success: true,
    id: "deck1",
    fidelity: "model_only",
    target: { bucket: "", path: "", in_place: false },
    message: "Presentation saved successfully"
  }
};
const requests = [];
let mode = "durable";

const sandbox = {
  console: console,
  Promise: Promise,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  document: document,
  getSlidesPresentationId: function () { return "deck1"; },
  gbT: function (key, fallback) { return fallback == null ? key : fallback; },
  fetch: async function (url, options) {
    requests.push({ url: url, method: (options && options.method) || "GET" });
    if (url === "/api/slides/save") {
      await wait(5);
      if (mode === "refuse") {
        return {
          ok: false,
          status: 503,
          json: async function () {
            return { success: false, code: "slides_save_unavailable", retryable: true };
          }
        };
      }
      const body = mode === "legacy" ? responses.legacy : responses.durable;
      return { ok: true, status: 200, json: async function () { return body; } };
    }
    await wait(5);
    return { ok: true, status: 200, json: async function () { return { success: true }; } };
  },
  confirm: function () { throw new Error("native confirm must not run"); }
};
sandbox.window = sandbox;

vm.runInNewContext(fs.readFileSync(MODULE, "utf8"), sandbox, { filename: "01b_save_close.js" });

// The shared receipt vocabulary must agree with the close hook: a Slides
// model-only save without an object is a failure, not a green "Saved" notice.
const outcomeSandbox = { window: {} };
vm.runInNewContext(
  fs.readFileSync(path.join(SUITE, "js", "office-save-outcome.js"), "utf8"),
  outcomeSandbox,
  { filename: "office-save-outcome.js" }
);
const outcome = outcomeSandbox.window.GBOfficeOutcome;

/* Render the real shared notice for one response body so the test asserts the
 * receipt's own title/body instead of grepping the module source. */
function fakeNode(tag) {
  const node = {
    nodeType: 1,
    tagName: String(tag || "div").toUpperCase(),
    children: [],
    attributes: {},
    className: "",
    textContent: "",
    hidden: false,
    style: {},
    isConnected: true,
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
    setAttribute: function (name, value) { this.attributes[name] = String(value); },
    getAttribute: function (name) {
      return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
    },
    removeAttribute: function (name) { delete this.attributes[name]; },
    addEventListener: function () {},
    querySelector: function () { return null; }
  };
  Object.defineProperty(node, "firstChild", {
    get: function () { return this.children.length ? this.children[0] : null; }
  });
  return node;
}

function receiptFor(body, app) {
  const host = fakeNode("div");
  const page = {
    head: fakeNode("head"),
    body: fakeNode("body"),
    getElementById: function () { return null; },
    querySelectorAll: function () { return []; },
    createElement: function (tag) { return fakeNode(tag); },
    addEventListener: function () {}
  };
  const box = { console: console, document: page };
  box.window = box;
  vm.runInNewContext(
    fs.readFileSync(path.join(SUITE, "js", "office-save-outcome.js"), "utf8"),
    box,
    { filename: "office-save-outcome.js" }
  );
  vm.runInNewContext(
    fs.readFileSync(path.join(SUITE, "js", "office-save-notice.js"), "utf8"),
    box,
    { filename: "office-save-notice.js" }
  );
  box.GBOfficeSaveNotice.show(body, { app: app, host: host });
  const head = host.children[0];
  const title = head && head.children[0];
  const region = host.children[1];
  return {
    title: title ? String(title.textContent) : "",
    lines: region ? region.children.map(function (line) { return String(line.textContent); }).join("\n") : ""
  };
}

const close = sandbox.GBSlidesClose;
check(!!close, "the Slides close module exposes its API");
check(typeof app.gbBeforeClose === "function", "the slides app gets an async gbBeforeClose hook");
check(typeof close.retry === "function", "the close module exposes a retry for a refused save");
check(outcome.normalize(responses.durable, { app: "slides" }).ok === true,
  "a Slides model-only save with a target is a real save");
const legacyOutcome = outcome.normalize(responses.legacy, { app: "slides" });
check(legacyOutcome.ok === false,
  "a Slides model-only receipt without a target renders as not saved");
check(legacyOutcome.reason === "not_persisted",
  "the local-only receipt carries the not_persisted reason");
check(outcome.normalize(responses.legacy, { app: "docs" }).ok === true,
  "Docs keeps its server-side model-only copy as a save");
const emptySlides = outcome.normalize(responses.emptyTarget, { app: "slides" });
check(emptySlides.ok === false,
  "a Slides model-only response whose target has no bucket/path is not a save");
check(emptySlides.reason === "not_persisted",
  "the identity-less target carries the not_persisted reason");
check(outcome.normalize(responses.emptyTarget, { app: "docs" }).ok === true,
  "Docs keeps its model-only copy as a save when the target has no identity");
check(outcome.normalize(responses.emptyTarget, { app: "sheet" }).ok === true,
  "Sheet keeps its model-only copy as a save when the target has no identity");
const noticeSource = readRepo("botui/ui/suite/js/office-save-notice.js");
check(noticeSource.indexOf("slides-save-not-persisted") !== -1,
  "the shared receipt renders the not-saved text instead of a legacy success message");

// #4140 — the receipt itself, not just the normalised outcome, must not say
// "Saved" for a 200 that names no deck object.
const legacyReceipt = receiptFor(responses.legacy, "slides");
check(legacyReceipt.title !== "Saved",
  "the shared receipt does not title a targetless 200 as Saved; got " + JSON.stringify(legacyReceipt.title));
check(legacyReceipt.title === "Save failed",
  "the shared receipt titles a targetless 200 as Save failed");
check(legacyReceipt.lines.indexOf("Not saved") !== -1,
  "the shared receipt body says the presentation was not saved");
const emptyReceipt = receiptFor(responses.emptyTarget, "slides");
check(emptyReceipt.title !== "Saved",
  "the shared receipt does not title an identity-less target 200 as Saved; got " + JSON.stringify(emptyReceipt.title));
check(emptyReceipt.lines.indexOf("Not saved") !== -1,
  "the shared receipt body says an identity-less target was not saved");
check(receiptFor(responses.emptyTarget, "docs").title === "Saved",
  "Docs keeps its green Saved receipt for a model-only copy without a target");
check(receiptFor(responses.emptyTarget, "sheet").title === "Saved",
  "Sheet keeps its green Saved receipt for a model-only copy without a target");

const prompts = [];
let promptAnswer = false;
sandbox.GBModal = {
  saveAndClose: async function (flush, describe, discard) {
    if (await flush(false)) return true;
    prompts.push(describe());
    if (!promptAnswer) return false;
    discard();
    return true;
  }
};

function saveRequests() {
  return requests.filter(function (request) { return request.url === "/api/slides/save"; });
}

(async function run() {
  // 1. A save that names its object is a real save: flush, then close.
  title.value = "Quarterly Review";
  title.listeners.input();
  const savedClose = await app.gbBeforeClose();
  check(savedClose === true, "a save with a durable identity closes without a prompt");
  check(prompts.length === 0, "a durable save never asks to discard");
  check(saveRequests().length === 1, "the title is flushed through /api/slides/save");
  check(close.hasUnsaved() === false, "a durable save clears the unsaved state");
  check(close.notPersisted() === false, "a durable save is not local-only");

  // 2. A refused save keeps the deck open and shows a retry, not a receipt.
  mode = "refuse";
  title.value = "Refused deck";
  title.listeners.input();
  const keptOpen = await app.gbBeforeClose();
  check(keptOpen === false, "a refused save keeps the editor open");
  check(prompts.length === 1, "the close hook asks before discarding an unsaved deck");
  check(close.notPersisted() === true, "the refused save is marked not persisted");
  check(close.hasUnsaved() === true, "the refused save stays unsaved");
  check(status.hidden === false, "the status region is visible after a refusal");
  check(status.textContent.indexOf("Not saved") !== -1,
    "the status says the presentation was not saved");
  const retryButton = status.children[status.children.length - 1];
  check(!!retryButton && retryButton.className === "save-status-retry",
    "the status offers a retry action");
  check(!!retryButton && retryButton.style.minHeight === "44px",
    "the retry action keeps a 44 px touch target");
  check(saveRequests().length === 2, "the refusal reached the save endpoint");

  // 3. Retry after storage recovers: saves again, clears the state and closes.
  mode = "durable";
  const retried = await close.retry();
  check(retried === true, "retry succeeds once the server can persist the deck");
  check(saveRequests().length === 3, "retry posts the title again");
  check(close.notPersisted() === false, "a successful retry clears not-persisted");
  check(close.hasUnsaved() === false, "a successful retry clears the unsaved state");
  check(status.hidden === true, "the retry status is cleared after success");
  const afterRetry = await app.gbBeforeClose();
  check(afterRetry === true, "the retried deck closes without another prompt");
  check(prompts.length === 1, "the successful retry does not ask to discard");

  // 4. A legacy 200 without an identity is not a save receipt either.
  mode = "legacy";
  title.listeners.input();
  documentListeners["htmx:beforeSend"]({
    detail: { path: "/api/slides/save", verb: "POST", elt: title }
  });
  documentListeners["htmx:afterRequest"]({
    detail: {
      path: "/api/slides/save",
      successful: true,
      elt: title,
      xhr: { responseText: JSON.stringify(responses.legacy) }
    }
  });
  check(close.notPersisted() === true,
    "a 200 model-only receipt without a target is not treated as saved");
  check(status.textContent.indexOf("Not saved") !== -1,
    "the legacy local-only receipt renders the not-saved status");

  mode = "durable";
  const retriedLegacy = await close.retry();
  check(retriedLegacy === true, "the legacy refusal is retryable");
  check(close.notPersisted() === false, "the retry clears the legacy local-only state");

  // 5. The server contract behind the receipt.
  const save = readRepo("botserver/crates/botslides/src/handlers/presentations/save.rs");
  check(save.indexOf('"code": "slides_save_unavailable"') !== -1,
    "a save without Drive answers the typed slides_save_unavailable code");
  check(save.indexOf('"retryable": true') !== -1, "the refusal is retryable");
  check(save.indexOf("model_identity") !== -1, "the save records the deck object identity");
  check(save.indexOf("Presentation saved successfully") === -1,
    "the unconditional success message is gone");
  check(save.indexOf("PresentationSaveResponse::model_saved") !== -1,
    "a model-only save reports model_saved with its identity");
  const report = readRepo("botserver/crates/botslides/src/types/save_report.rs");
  check(report.indexOf("pub fn model_saved") !== -1,
    "the save response can carry the deck object as its target");
  check(report.indexOf("pub fn model_only") === -1,
    "the target-less model_only success constructor is gone");

  const locales = fs.readdirSync(path.join(ROOT, "botlib/locales"))
    .filter(function (name) {
      return fs.statSync(path.join(ROOT, "botlib/locales", name)).isDirectory();
    });
  locales.forEach(function (locale) {
    const catalog = fs.readFileSync(
      path.join(ROOT, "botlib/locales", locale, "ui-apps-runtime.ftl"), "utf8");
    check(catalog.indexOf("slides-save-not-persisted =") !== -1,
      locale + " defines the not-saved status key");
  });

  console.log("PASS issue_4140_slides_save_identity_offline (" + passed + " checks)");
})().catch(function (error) {
  console.error("FAIL issue_4140_slides_save_identity_offline");
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
