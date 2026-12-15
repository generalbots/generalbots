#!/usr/bin/env node
"use strict";

/*
 * #3802 — the five Advanced Actions cards used to do nothing: the panel was
 * inserted with innerHTML and HTMX never initialized the new subtree, so the
 * hx-post cards had no listener and gave no feedback.
 *
 * This offline regression reads the shipped fragment, registry and CSS, then
 * clicks the five cards in a tiny DOM:
 *   - healthy: each click sends exactly one scoped toolbar request and fills
 *     the dialog host;
 *   - five panel refreshes: one click still produces one request (no duplicate
 *     dispatcher);
 *   - failed load: each card leaves an announced reason and a Retry control,
 *     and Retry sends the request again;
 *   - two workbook windows: each opens its own dialog host;
 *   - an unmapped card shows an explicit unavailable reason, never silence.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3802_sheet_advanced_actions_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODALS_REL = "botserver/crates/botsheet/src/ui_fragments/modals.rs";
const REGISTRY_REL = "botui/ui/suite/sheet/js/modules-sheet-advanced/00_registry.js";
const PANELS_REL = "botui/ui/suite/sheet/js/modules-sheet-advanced/22_panels.js";
const LOADER_REL = "botui/ui/suite/sheet/sheet-inline/01_sidebar_panel.js";
const CSS_REL = "botui/ui/suite/sheet/css/00_base.css";

const CARDS = ["find-replace", "print-preview", "conditional-format", "data-validation", "chart"];
const ALL_ACTIONS = CARDS.concat(["ai"]);
const SHEET = { id: "sheet-3802", name: "QA", worksheets: [{ name: "Sheet1", data: {} }] };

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

function advancedFragment() {
  const source = read(MODALS_REL);
  const at = source.indexOf("pub async fn handle_advanced_ranges_panel");
  assert(at >= 0, "the advanced-ranges handler must exist");
  return source.slice(at);
}

function panelHtml(actions) {
  return (
    '<div class="ss-panel ss-advanced-actions" id="advanced-ranges-panel" data-sheet-id="current">' +
    "<h3>Advanced Actions</h3>" +
    '<p class="ss-action-status" data-sheet-action-status role="status" aria-live="polite" aria-atomic="true"></p>' +
    '<div class="ss-action-grid">' +
    actions
      .map(function (action) {
        return (
          '<button type="button" class="ss-action-btn ss-action-card" data-sheet-action="' + action +
          '" data-sheet-action-label="' + action + '"><strong>' + action + "</strong></button>"
        );
      })
      .join("") +
    "</div></div>"
  );
}

function makeWindow(doc, name) {
  const body = doc.createElement("div");
  body.id = "window-body-" + name;
  body.dataset.windowId = name;
  doc.body.appendChild(body);
  const content = doc.createElement("div");
  content.id = "sheet-content";
  body.appendChild(content);
  const modal = doc.createElement("div");
  modal.id = "sheet-modal-container";
  body.appendChild(modal);
  // #3803 inspector: the sidebar loader writes fragments into this body, never
  // into #sheet-content, so the card dispatcher has to be installed here too.
  const drawer = doc.createElement("aside");
  drawer.id = "sheet-panel-drawer";
  drawer.setAttribute("hidden", "hidden");
  drawer.innerHTML =
    '<h2 id="sheet-panel-drawer-title"></h2>' +
    '<button type="button" data-sheet-panel-close="1">Back</button>' +
    '<div id="sheet-panel-drawer-body" role="region"></div>';
  body.appendChild(drawer);
  return { body: body, content: content, modal: modal, drawer: drawer };
}

function boot() {
  const doc = createDocument();
  const win = makeWindow(doc, "sheet-1");
  const second = makeWindow(doc, "sheet-2");
  const calls = [];
  let failNext = false;
  let nextStatus = 200;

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
      return { loadedSheet: SHEET, worksheetIndex: 0, body: win.body };
    },
  };
  sandbox.fetch = function (url, init) {
    calls.push({ url: url, init: init || {}, body: JSON.parse((init && init.body) || "{}") });
    if (String(url).indexOf("/fragments/advanced-ranges") !== -1) {
      return Promise.resolve({
        ok: true,
        status: 200,
        text: function () { return Promise.resolve(panelHtml(ALL_ACTIONS)); },
      });
    }
    const callNumber = calls.length;
    if (failNext) {
      failNext = false;
      return Promise.reject(new Error("offline"));
    }
    if (nextStatus !== 200) {
      const status = nextStatus;
      nextStatus = 200;
      return Promise.resolve({
        ok: false,
        status: status,
        text: function () { return Promise.resolve(""); },
      });
    }
    return Promise.resolve({
      ok: true,
      status: 200,
      text: function () {
        return Promise.resolve('<div class="ss-test-dialog"><input value="' + callNumber + '"></div>');
      },
    });
  };

  vm.createContext(sandbox);
  // sheet.html loads the inline inspector loader before the advanced-actions
  // registry; the loader must resolve mount() at response time, not at parse.
  vm.runInContext(read(LOADER_REL), sandbox, { filename: path.basename(LOADER_REL) });
  vm.runInContext(read(REGISTRY_REL), sandbox, { filename: path.basename(REGISTRY_REL) });
  vm.runInContext(read(PANELS_REL), sandbox, { filename: path.basename(PANELS_REL) });

  function mount(target, actions) {
    sandbox.SheetAdvancedPanel.mount(target.content, panelHtml(actions || ALL_ACTIONS));
  }

  function card(action, target) {
    const scope = target || win;
    const found = scope.content.querySelectorAll('[data-sheet-action="' + action + '"]');
    assert(found.length > 0, action + " card not mounted");
    return found[0];
  }

  function status(target) {
    const scope = target || win;
    const box = scope.content.querySelector("[data-sheet-action-status]");
    assert(box, "status region missing");
    return box;
  }

  function drawerBody(target) {
    const box = (target || win).drawer.querySelector("#sheet-panel-drawer-body");
    assert(box, "the inspector body is missing");
    return box;
  }

  function drawerCard(action, target) {
    const found = drawerBody(target).querySelectorAll('[data-sheet-action="' + action + '"]');
    assert.strictEqual(found.length, 1, "expected one " + action + " card in the inspector, found " + found.length);
    return found[0];
  }

  return {
    doc: doc,
    sandbox: sandbox,
    win: win,
    second: second,
    calls: calls,
    mount: mount,
    card: card,
    status: status,
    drawerBody: drawerBody,
    drawerCard: drawerCard,
    failNext: function () { failNext = true; },
    httpStatus: function (status) { nextStatus = status; },
  };
}

function dispatch(env, action, target) {
  env.card(action, target).click();
}

(async function main() {
  await step("server cards are JS-dispatched actions, not uninitialized HTMX", function () {
    const fragment = advancedFragment();
    const registry = read(REGISTRY_REL);
    const panels = read(PANELS_REL);
    const css = read(CSS_REL);

    CARDS.forEach(function (action) {
      assert(fragment.indexOf('data-sheet-action="' + action + '"') !== -1,
        action + " card is missing from the advanced fragment");
      assert(registry.indexOf('"' + action + '": "/suite/sheet/modals/' + action + '"') !== -1,
        action + " has no scoped endpoint");
    });
    assert(fragment.indexOf("data-sheet-action-status") !== -1, "status region missing");
    assert(/role="status"/.test(fragment), "status region must be a status");
    assert(/aria-live="polite"/.test(fragment), "status region must be announced");
    assert(fragment.indexOf('class="ss-action-grid"') !== -1, "named action grid missing");
    assert(fragment.indexOf("hx-post=") === -1, "cards must not register a second HTMX dispatcher");
    assert(/\.ss-action-grid[\s\S]*grid-template-columns/.test(css), "responsive grid layout missing");
    assert(panels.indexOf("SheetAdvancedPanel.mount(host, html)") !== -1,
      "the panel refresher must mount through the shared helper");
  });

  const env = boot();
  env.mount(env.win);

  for (const action of CARDS) {
    await step("card " + action + " sends one scoped request", async function () {
      const before = env.calls.length;
      dispatch(env, action);
      await settle();
      assert.strictEqual(env.calls.length, before + 1, action + " did not send exactly one request");
      const call = env.calls[env.calls.length - 1];
      assert.strictEqual(call.url, "/suite/sheet/modals/" + action, "wrong endpoint for " + action);
      assert.strictEqual(call.init.method, "POST", action + " must POST");
      assert.strictEqual(call.body.id, SHEET.id, action + " must send the live sheet id");
      assert.strictEqual(call.body.worksheet_index, 0, action + " must send the live worksheet");
      assert(env.win.modal.innerHTML.indexOf("ss-test-dialog") !== -1,
        action + " opened no dialog");
      assert.strictEqual(env.status().textContent.trim(), "", action + " left a stale reason");
    });
  }

  await step("five panel refreshes keep one click = one request", async function () {
    for (let i = 0; i < 5; i += 1) env.mount(env.win);
    const before = env.calls.length;
    dispatch(env, "find-replace");
    await settle();
    assert.strictEqual(env.calls.length, before + 1, "a refresh registered a duplicate dispatcher");
  });

  for (const action of CARDS) {
    await step("card " + action + " explains a failed load", async function () {
      env.mount(env.win);
      env.failNext();
      const before = env.calls.length;
      dispatch(env, action);
      await settle();
      assert.strictEqual(env.calls.length, before + 1, action + " retried silently");
      const status = env.status();
      assert(status.textContent.trim().length > 0, action + " failed without a visible reason");
      assert(/offline/.test(status.textContent), action + " reason does not name the failure");
      assert(status.querySelector('[data-sheet-action="' + action + '"]'),
        action + " has no Retry control");
    });
  }

  await step("Retry sends the same request and clears the reason", async function () {
    env.mount(env.win);
    env.win.modal.innerHTML = '<div id="unchanged"></div>';
    env.failNext();
    dispatch(env, "chart");
    await settle();
    const status = env.status();
    assert(status.textContent.indexOf("offline") !== -1, "failure reason missing");
    assert(env.win.modal.innerHTML.indexOf("unchanged") !== -1,
      "a failed load replaced the open dialog");
    const retry = status.querySelector('[data-sheet-action="chart"]');
    assert(retry, "Retry control missing");
    const before = env.calls.length;
    retry.click();
    await settle();
    assert.strictEqual(env.calls.length, before + 1, "Retry did not send exactly one request");
    assert.strictEqual(env.calls[env.calls.length - 1].url, "/suite/sheet/modals/chart",
      "Retry changed the action");
    assert(env.win.modal.innerHTML.indexOf("ss-test-dialog") !== -1, "Retry opened no dialog");
    assert.strictEqual(status.textContent.trim(), "", "Retry left the failure reason visible");
  });

  await step("an HTTP error is also explained, not silent", async function () {
    env.mount(env.win);
    env.httpStatus(503);
    dispatch(env, "print-preview");
    await settle();
    const status = env.status();
    assert(/HTTP 503/.test(status.textContent), "HTTP failure reason missing");
    assert(status.querySelector('[data-sheet-action="print-preview"]'), "HTTP failure has no Retry");
  });

  await step("two workbook windows open their own dialog host", async function () {
    env.mount(env.win);
    env.mount(env.second);
    env.win.modal.innerHTML = "";
    env.second.modal.innerHTML = "";
    const before = env.calls.length;
    dispatch(env, "data-validation", env.second);
    await settle();
    assert.strictEqual(env.calls.length, before + 1, "second window sent no request");
    assert(env.second.modal.innerHTML.indexOf("ss-test-dialog") !== -1,
      "second window did not open its own dialog");
    assert.strictEqual(env.win.modal.innerHTML, "", "second window wrote into the first window");
  });

  await step("an unmapped card shows an explicit unavailable reason", async function () {
    env.mount(env.win);
    const panel = env.win.content.querySelector(".ss-advanced-actions");
    const button = env.doc.createElement("button");
    button.setAttribute("data-sheet-action", "not-available");
    button.setAttribute("data-sheet-action-label", "Unavailable tool");
    button.textContent = "Unavailable tool";
    panel.querySelector(".ss-action-grid").appendChild(button);
    const before = env.calls.length;
    button.click();
    await settle();
    assert.strictEqual(env.calls.length, before, "an unavailable card sent a request");
    const status = env.status();
    assert(/Not available/.test(status.textContent), "unavailable card gave no reason");
    assert(/Unavailable tool/.test(status.textContent), "unavailable reason omits the card name");
  });

  await step("the #3803 inspector loads the advanced panel through mount()", async function () {
    assert(read(LOADER_REL).indexOf("panel.mount(body, html)") !== -1,
      "the inspector loader must mount fragments through SheetAdvancedPanel");
    const gridBefore = env.win.content.innerHTML;
    env.sandbox.SheetPanelDrawer.open("advanced-ranges", env.win.body);
    await settle();
    const body = env.drawerBody();
    assert(body.querySelector(".ss-advanced-actions"), "the advanced panel did not mount in the inspector");
    assert.strictEqual(body.__ssAdvancedActionsBound, true,
      "#sheet-panel-drawer-body has no delegated card dispatcher");
    assert.strictEqual(env.win.content.innerHTML, gridBefore, "the inspector replaced the grid content");
    ALL_ACTIONS.forEach(function (action) {
      assert.strictEqual(body.querySelectorAll('[data-sheet-action="' + action + '"]').length, 1,
        action + " card is missing from the inspector");
    });
  });

  for (const action of ALL_ACTIONS) {
    await step("inspector card " + action + " opens its modal exactly once", async function () {
      env.win.modal.innerHTML = "";
      const before = env.calls.filter(function (call) {
        return call.url === "/suite/sheet/modals/" + action;
      }).length;
      env.drawerCard(action).click();
      await settle();
      const after = env.calls.filter(function (call) {
        return call.url === "/suite/sheet/modals/" + action;
      }).length;
      assert.strictEqual(after, before + 1, action + " did not send exactly one modal request");
      const call = env.calls[env.calls.length - 1];
      assert.strictEqual(call.init.method, "POST", action + " must POST");
      assert.strictEqual(call.body.id, SHEET.id, action + " must send the live sheet id");
      assert.strictEqual(env.win.modal.querySelectorAll(".ss-test-dialog").length, 1,
        action + " did not open exactly one modal");
    });
  }

  await step("a second click while the card is busy sends no request", async function () {
    const before = env.calls.length;
    const card = env.drawerCard("chart");
    card.click();
    card.click();
    await settle();
    assert.strictEqual(env.calls.length, before + 1, "a double click sent two requests");
  });

  await step("re-mounting the inspector panel keeps one dispatcher", async function () {
    for (let i = 0; i < 3; i += 1) {
      env.sandbox.SheetPanelDrawer.open("advanced-ranges", env.win.body);
      await settle();
    }
    assert.strictEqual(env.drawerBody().__ssAdvancedActionsBound, true, "the dispatcher was lost on remount");
    assert.strictEqual(env.drawerBody()._listeners.click.length, 1,
      "a remount installed a second delegated listener");
    env.win.modal.innerHTML = "";
    const before = env.calls.length;
    env.drawerCard("chart").click();
    await settle();
    assert.strictEqual(env.calls.length, before + 1, "a remount registered a duplicate dispatcher");
  });

  await step("closing the inspector releases the card dispatcher", async function () {
    env.sandbox.SheetPanelDrawer.close(env.win.body);
    await settle();
    const body = env.drawerBody();
    assert.strictEqual(body.__ssAdvancedActionsBound, false, "the dispatcher survived close");
    assert.strictEqual(body.textContent.trim(), "", "the closed inspector kept its panel");
    body.innerHTML = panelHtml(ALL_ACTIONS);
    const before = env.calls.length;
    body.querySelector('[data-sheet-action="find-replace"]').click();
    await settle();
    assert.strictEqual(env.calls.length, before, "a click still dispatched after close");
  });

  await step("reopening the inspector binds the dispatcher again exactly once", async function () {
    env.sandbox.SheetPanelDrawer.open("advanced-ranges", env.win.body);
    await settle();
    assert.strictEqual(env.drawerBody().__ssAdvancedActionsBound, true, "reopen did not restore the dispatcher");
    assert.strictEqual(env.drawerBody()._listeners.click.length, 1,
      "reopen left more than one delegated listener");
    env.win.modal.innerHTML = "";
    const before = env.calls.length;
    env.drawerCard("ai").click();
    await settle();
    assert.strictEqual(env.calls.length, before + 1, "reopen produced a duplicate or missing request");
    assert.strictEqual(env.win.modal.querySelectorAll(".ss-test-dialog").length, 1,
      "reopen did not open exactly one modal");
  });

  console.log("\n" + passed + " passed, " + failures.length + " failed");
  if (failures.length) {
    console.error("Failures: " + failures.join(" | "));
    process.exit(1);
  }
})();
