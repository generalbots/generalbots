#!/usr/bin/env node
"use strict";

/*
 * #3803 — live UAT of the #3802 fix: the six Advanced Actions cards were dead
 * in the sidebar inspector. SheetAdvancedPanel.mount() installs the delegated
 * card dispatcher, but the inspector loader wrote its fragment straight into
 * #sheet-panel-drawer-body and never called mount, so every card click was a
 * no-op. This offline regression drives the shipped loader and registry with
 * the real Advanced Actions markup and asserts:
 *   - opening advanced-ranges in the drawer installs the dispatcher once;
 *   - each of the six cards opens exactly one modal with one POST;
 *   - repeated mounts keep one dispatcher (no duplicate requests);
 *   - closing releases the dispatcher, reopening installs it once again.
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3803_sheet_advanced_inspector_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const LOADER_REL = "botui/ui/suite/sheet/sheet-inline/01_sidebar_panel.js";
const REGISTRY_REL = "botui/ui/suite/sheet/js/modules-sheet-advanced/00_registry.js";
const MODALS_REL = "botserver/crates/botsheet/src/ui_fragments/modals.rs";
const ACTIONS = [
  "conditional-format", "data-validation", "chart",
  "print-preview", "ai", "find-replace",
];
const SHEET = { id: "sheet-3803-adv", name: "QA", worksheets: [{ name: "Sheet1", data: {} }] };

let passed = 0;
const failures = [];

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + label);
    return;
  }
  failures.push(label + (detail ? " — " + detail : ""));
  console.error("FAIL " + label + (detail ? " — " + detail : ""));
}

async function step(label, fn) {
  try {
    await fn();
    check(true, label);
  } catch (error) {
    check(false, label, error && (error.message || String(error)));
  }
}

function settle(rounds) {
  let promise = Promise.resolve();
  for (let i = 0; i < (rounds || 24); i += 1) promise = promise.then(function () {});
  return promise;
}

function panelHtml() {
  return (
    '<div class="ss-panel ss-advanced-actions" id="advanced-ranges-panel" data-sheet-id="current">' +
    "<h3>Advanced Actions</h3>" +
    '<p class="ss-action-status" data-sheet-action-status role="status" aria-live="polite" aria-atomic="true"></p>' +
    '<div class="ss-action-grid">' +
    ACTIONS.map(function (action) {
      return (
        '<button type="button" class="ss-action-btn ss-action-card" data-sheet-action="' + action +
        '" data-sheet-action-label="' + action + '"><strong>' + action + "</strong></button>"
      );
    }).join("") +
    "</div></div>"
  );
}

function boot() {
  const doc = createDocument();
  const body = doc.createElement("div");
  body.id = "window-body-sheet-1";
  body.dataset.windowId = "sheet-1";
  body.innerHTML =
    '<div class="sheet-main">' +
    '<div class="sheet-content" id="sheet-content"><div class="vg-scroll" data-grid="1">A1</div></div>' +
    '<div id="sheet-modal-container"></div>' +
    '<aside class="sheet-inspector" id="sheet-panel-drawer" hidden aria-hidden="true">' +
    '<h2 id="sheet-panel-drawer-title"></h2>' +
    '<button type="button" data-sheet-panel-close="1">Back</button>' +
    '<div id="sheet-panel-drawer-body" role="region"></div>' +
    "</aside></div>";
  doc.body.appendChild(body);

  const calls = [];
  class AbortController {
    constructor() { this.signal = { aborted: false }; }
    abort() { this.signal.aborted = true; }
  }

  const sandbox = {
    console: console,
    JSON: JSON,
    Promise: Promise,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Boolean: Boolean,
    Error: Error,
    RegExp: RegExp,
    Map: Map,
    Set: Set,
    Date: Date,
    Math: Math,
    document: doc,
    AbortController: AbortController,
    __LOADED_SHEET: SHEET,
    __SHEET_INITIAL_ID: SHEET.id,
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    getGBAccessToken: function () { return ""; },
    gbT: function (key, fallback) { return fallback === undefined ? key : fallback; },
    sheetNotify: function () {},
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.SheetDefaults = {
    getActiveSheetInstance: function () {
      return { loadedSheet: SHEET, worksheetIndex: 0, body: body };
    },
  };
  sandbox.fetch = function (url, init) {
    calls.push({ url: url, init: init || {}, body: JSON.parse((init && init.body) || "{}") });
    const fragment = String(url).indexOf("/fragments/") !== -1;
    const html = fragment
      ? panelHtml()
      : '<div class="ss-test-modal" data-request="' + calls.length + '"></div>';
    return Promise.resolve({
      ok: true,
      status: 200,
      text: function () { return Promise.resolve(html); },
    });
  };

  vm.createContext(sandbox);
  // The page ships the inline loader before the advanced-actions registry; the
  // loader must pick the helper up at call time, then bind on the drawer body.
  vm.runInContext(read(LOADER_REL), sandbox, { filename: path.basename(LOADER_REL) });
  vm.runInContext(read(REGISTRY_REL), sandbox, { filename: path.basename(REGISTRY_REL) });

  function drawerBody() {
    return body.querySelector("#sheet-panel-drawer-body");
  }

  function open() {
    sandbox.SheetPanelDrawer.open("advanced-ranges", body);
  }

  function card(action) {
    const found = drawerBody().querySelectorAll('[data-sheet-action="' + action + '"]');
    assert(found.length === 1, "expected one " + action + " card, found " + found.length);
    return found[0];
  }

  function modalCalls(action) {
    return calls.filter(function (call) {
      return call.url === "/suite/sheet/modals/" + action;
    });
  }

  return {
    doc: doc,
    body: body,
    sandbox: sandbox,
    calls: calls,
    drawer: body.querySelector("#sheet-panel-drawer"),
    content: body.querySelector("#sheet-content"),
    modal: body.querySelector("#sheet-modal-container"),
    title: body.querySelector("#sheet-panel-drawer-title"),
    drawerBody: drawerBody,
    open: open,
    card: card,
    modalCalls: modalCalls,
    close: function () { sandbox.SheetPanelDrawer.close(body); },
  };
}

(async function main() {
  await step("the shipped fragment still exposes the six JS-dispatched cards", function () {
    const source = read(MODALS_REL);
    const at = source.indexOf("pub async fn handle_advanced_ranges_panel");
    assert(at >= 0, "the advanced-ranges handler must exist");
    const fragment = source.slice(at);
    ACTIONS.forEach(function (action) {
      assert(fragment.indexOf('data-sheet-action="' + action + '"') !== -1,
        action + " card is missing from the shipped fragment");
    });
    assert(fragment.indexOf("hx-post=") === -1, "cards must not register a second HTMX dispatcher");
    assert(read(LOADER_REL).indexOf("panel.mount(body, html)") !== -1,
      "the inspector loader must mount fragments through SheetAdvancedPanel");
  });

  const env = boot();
  const gridBefore = env.content.innerHTML;

  await step("opening advanced-ranges in the inspector installs one dispatcher", async function () {
    env.open();
    await settle();
    assert.strictEqual(env.drawer.hasAttribute("hidden"), false, "the inspector stayed hidden");
    assert(/Advanced Actions/.test(env.drawerBody().textContent), "the advanced panel did not mount in the drawer");
    assert.strictEqual(env.drawerBody().__ssAdvancedActionsBound, true,
      "#sheet-panel-drawer-body has no delegated card dispatcher");
    assert.strictEqual(env.content.innerHTML, gridBefore, "the inspector wrote into the grid");
    ACTIONS.forEach(function (action) {
      assert(env.drawerBody().querySelectorAll('[data-sheet-action="' + action + '"]').length === 1,
        action + " card is missing from the inspector");
    });
  });

  for (const action of ACTIONS) {
    await step("inspector card " + action + " opens one modal with one POST", async function () {
      env.modal.innerHTML = "";
      const before = env.modalCalls(action).length;
      env.card(action).click();
      await settle();
      assert.strictEqual(env.modalCalls(action).length, before + 1,
        action + " did not send exactly one scoped request");
      const call = env.calls[env.calls.length - 1];
      assert.strictEqual(call.init.method, "POST", action + " must POST");
      assert.strictEqual(call.body.id, SHEET.id, action + " must send the live sheet id");
      assert.strictEqual(call.body.worksheet_index, 0, action + " must send the live worksheet");
      assert.strictEqual(env.modal.querySelectorAll(".ss-test-modal").length, 1,
        action + " did not open exactly one modal");
    });
  }

  await step("three inspector remounts keep one click = one request", async function () {
    for (let i = 0; i < 3; i += 1) {
      env.open();
      await settle();
    }
    assert.strictEqual(env.drawerBody().__ssAdvancedActionsBound, true, "a remount lost the dispatcher");
    env.modal.innerHTML = "";
    const before = env.modalCalls("chart").length;
    env.card("chart").click();
    await settle();
    assert.strictEqual(env.modalCalls("chart").length, before + 1,
      "a remount registered a duplicate dispatcher");
  });

  await step("closing the inspector releases the dispatcher", async function () {
    env.close();
    await settle();
    assert.strictEqual(env.drawer.hasAttribute("hidden"), true, "the inspector did not close");
    assert.strictEqual(env.drawerBody().__ssAdvancedActionsBound, false,
      "the dispatcher survived close");
    env.drawerBody().innerHTML = panelHtml();
    const before = env.calls.length;
    env.card("find-replace").click();
    await settle();
    assert.strictEqual(env.calls.length, before, "a click still dispatched after close");
  });

  await step("reopening the inspector binds exactly once again", async function () {
    env.open();
    await settle();
    assert.strictEqual(env.drawerBody().__ssAdvancedActionsBound, true,
      "reopen did not restore the dispatcher");
    env.modal.innerHTML = "";
    const before = env.modalCalls("ai").length;
    env.card("ai").click();
    await settle();
    assert.strictEqual(env.modalCalls("ai").length, before + 1,
      "reopen produced a duplicate or missing request");
    assert.strictEqual(env.modal.querySelectorAll(".ss-test-modal").length, 1,
      "reopen did not open exactly one modal");
    assert.strictEqual(env.content.innerHTML, gridBefore, "the reopened inspector wrote into the grid");
  });

  console.log("\n" + passed + " passed, " + failures.length + " failed");
  if (failures.length) {
    console.error("Failures: " + failures.join(" | "));
    process.exit(1);
  }
})();
