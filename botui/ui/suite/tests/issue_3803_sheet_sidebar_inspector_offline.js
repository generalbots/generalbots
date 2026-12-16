#!/usr/bin/env node
"use strict";

/*
 * #3803 — a sidebar tool used to replace #sheet-content with its fragment, so
 * the grid disappeared; a slower earlier response could then overwrite the
 * panel picked last. This offline regression drives the shipped inspector
 * markup, loader and CSS with deferred fragment replies: the grid node stays
 * mounted, out-of-order outcomes lose to the latest pick, and close/workbook
 * switch/dismissal discard late replies in their own window.
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3803_sheet_sidebar_inspector_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const SHEET_HTML_REL = "botui/ui/suite/sheet/sheet.html";
const LOADER_REL = "botui/ui/suite/sheet/sheet-inline/01_sidebar_panel.js";
const SIDEBAR_REL = "botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js";
const CSS_REL = "botui/ui/suite/sheet/css/19_panel_inspector.css";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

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
  for (let i = 0; i < (rounds || 40); i += 1) promise = promise.then(function () {});
  return promise;
}

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise(function (done, fail) {
    resolve = done;
    reject = fail;
  });
  return { promise: promise, resolve: resolve, reject: reject };
}

const DRAWER = (function () {
  const html = read(SHEET_HTML_REL);
  const match = /<aside\b[^>]*id="sheet-panel-drawer"[\s\S]*?<\/aside>/i.exec(html);
  assert(match, "sheet.html must ship the panel drawer");
  return match[0];
})();

function wrapperHtml() {
  return (
    '<div class="sheet-main">' +
    '<div class="sheet-content" id="sheet-content"><div class="vg-scroll" data-grid="1">A1</div></div>' +
    DRAWER +
    "</div>"
  );
}

function makeWindow(doc, name, id) {
  const body = doc.createElement("div");
  body.id = "window-body-" + name;
  body.dataset.windowId = name;
  body.innerHTML = wrapperHtml();
  doc.body.appendChild(body);

  const content = body.querySelector("#sheet-content");
  const drawer = body.querySelector("#sheet-panel-drawer");
  const marker = content.querySelector("[data-grid]");
  const button = doc.createElement("button");
  button.className = "sidebar-panel-btn";
  button.textContent = "Named Ranges";
  body.appendChild(button);

  const sheet = {
    id: id || "book-1",
    name: "QA",
    worksheets: [{ name: "Sheet1", data: { A1: { v: "keep me" } } }],
  };
  const inst = {
    windowId: name,
    body: body,
    sheetId: sheet.id,
    loadedSheet: sheet,
    worksheetIndex: 0,
    grid: { cells: new Map(), requestSeq: 0, render: function () {} },
  };
  return {
    body: body,
    content: content,
    drawer: drawer,
    marker: marker,
    button: button,
    sheet: sheet,
    inst: inst,
  };
}

function boot() {
  const doc = createDocument();
  const first = makeWindow(doc, "sheet-1", "book-1");
  const second = makeWindow(doc, "sheet-2", "book-2");
  const instances = {};
  instances[first.inst.windowId] = first.inst;
  instances[second.inst.windowId] = second.inst;

  const calls = [];
  const pending = {};
  let activeInstance = first.inst;

  class AbortController {
    constructor() {
      this.signal = { aborted: false, listeners: [] };
    }
    abort() {
      this.signal.aborted = true;
      this.signal.listeners.forEach(function (listener) {
        listener({ type: "abort" });
      });
    }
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
    CustomEvent: function (type, init) { this.type = type; this.detail = init && init.detail; },
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    getGBAccessToken: function () { return ""; },
    gbT: function (key, fallback) { return fallback === undefined ? key : fallback; },
    sheetNotify: function () {},
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.SheetDefaults = {
    getSheetInstance: function (windowId) { return instances[windowId] || null; },
    getActiveSheetInstance: function () { return activeInstance; },
    setActiveSheetInstance: function (inst) { activeInstance = inst; },
  };
  sandbox.fetch = function (url, init) {
    const panel = String(url).split("/").pop();
    calls.push({ url: url, init: init || {}, panel: panel });
    const wait = deferred();
    (pending[panel] || (pending[panel] = [])).push(wait);
    return wait.promise;
  };

  vm.createContext(sandbox);
  vm.runInContext(read(SIDEBAR_REL), sandbox, { filename: "01_sidebar_a.js" });
  vm.runInContext(read(LOADER_REL), sandbox, { filename: "01_sidebar_panel.js" });

  function open(win, panel) {
    activeInstance = win.inst;
    doc.activeElement = win.button;
    sandbox.event = { target: win.button };
    sandbox.openSheetPanel(panel);
  }

  function reply(panel, html, ok, status) {
    const queue = pending[panel] || [];
    assert(queue.length > 0, "no pending request for " + panel);
    queue.shift().resolve({
      ok: ok !== false,
      status: status || 200,
      text: function () { return Promise.resolve(html || ""); },
    });
  }

  function fail(panel, message, status) {
    reply(panel, message || "offline", false, status || 503);
  }

  function reject(panel, message) {
    const queue = pending[panel] || [];
    assert(queue.length > 0, "no pending request for " + panel);
    queue.shift().reject(new Error(message || "offline"));
  }

  return {
    doc: doc,
    sandbox: sandbox,
    first: first,
    second: second,
    calls: calls,
    open: open,
    reply: reply,
    fail: fail,
    reject: reject,
    fragments: function (panel) {
      return calls.filter(function (call) { return call.panel === panel; });
    },
    close: function (win) {
      activeInstance = win.inst;
      doc.activeElement = win.button;
      sandbox.event = { target: win.button };
      sandbox.closeSheetPanel();
    },
  };
}

function body(win) {
  return win.drawer.querySelector("#sheet-panel-drawer-body");
}

function title(win) {
  return win.drawer.querySelector("#sheet-panel-drawer-title");
}

function assertGrid(win) {
  assert.strictEqual(win.content.querySelector("[data-grid]"), win.marker, "the live grid node was replaced");
  assert(/A1/.test(win.content.textContent), "the grid content was cleared");
}

function assertOpen(win, label) {
  assert.strictEqual(win.drawer.hasAttribute("hidden"), false, "the inspector stayed hidden");
  assert.strictEqual(win.drawer.getAttribute("aria-hidden"), "false", "the inspector is not exposed");
  if (label) assert.strictEqual(title(win).textContent, label, "wrong selected tool in the inspector title");
}

function assertClosed(win) {
  assert.strictEqual(win.drawer.hasAttribute("hidden"), true, "the dismissed inspector is still open");
  assert.strictEqual(win.drawer.getAttribute("aria-hidden"), "true", "the dismissed inspector is still exposed");
  assert.strictEqual(body(win).textContent.trim(), "", "a late response reopened the dismissed inspector");
}

(async function main() {
  await step("sheet.html ships the inspector beside the grid, not in it", function () {
    const html = read(SHEET_HTML_REL);
    const contentAt = html.indexOf('id="sheet-content"');
    const drawerAt = html.indexOf('id="sheet-panel-drawer"');
    assert(contentAt !== -1 && drawerAt > contentAt, "the drawer must be a sibling after #sheet-content");
    assert(/id="sheet-panel-drawer"[\s\S]*?data-sheet-panel-close="1"/.test(html), "the drawer has no close control");
    assert(html.indexOf("/suite/sheet/css/19_panel_inspector.css") !== -1, "the inspector stylesheet is not linked");
    assert(html.indexOf("01_sidebar_panel.js") !== -1, "the inspector loader is not loaded");
    assert(/SheetPanelDrawer\.open/.test(read(SIDEBAR_REL)), "openSheetPanel no longer delegates to the inspector");
  });
  await step("all locales carry the inspector back label", function () {
    LOCALES.forEach(function (lang) {
      const text = read("botlib/locales/" + lang + "/ui-apps-runtime.ftl");
      assert(/^sheet-panel-back\s*=\s*\S/m.test(text), lang + " is missing sheet-panel-back");
    });
  });

  const env = boot();
  const first = env.first;
  const second = env.second;
  await step("opening a tool shows loading in the drawer and keeps the grid", async function () {
    env.open(first, "named-ranges");
    assertGrid(first);
    assertOpen(first, "Named Ranges");
    assert.strictEqual(body(first).getAttribute("aria-busy"), "true", "loading state is not announced as busy");
    assert(/Loading/.test(body(first).textContent), "loading text is missing");
    assert.strictEqual(env.fragments("named-ranges").length, 1, "the drawer did not request the tool once");
    assert.strictEqual(env.fragments("named-ranges")[0].init.method, "POST", "the fragment request is not a POST");

    env.reply("named-ranges", '<div class="ss-panel" id="named-ranges-panel">Ranges</div>');
    await settle();
    assertGrid(first);
    assertOpen(first, "Named Ranges");
    assert(/Ranges/.test(body(first).textContent), "the fragment did not mount in the drawer");
    assert.strictEqual(body(first).getAttribute("aria-busy"), null, "loading state was not cleared");
  });
  await step("a slow earlier success cannot overwrite the last tool chosen", async function () {
    env.open(first, "named-ranges");
    env.open(first, "charts");
    assertGrid(first);
    assertOpen(first, "Charts");
    assert.strictEqual(env.fragments("charts").length, 1, "Charts was not requested");

    env.reply("charts", '<div class="ss-panel" id="charts-panel">Charts newest</div>');
    await settle();
    assert(/Charts newest/.test(body(first).textContent), "the newest panel did not mount");

    env.reply("named-ranges", '<div class="ss-panel" id="named-ranges-panel">Ranges stale</div>');
    await settle();
    assert(/Charts newest/.test(body(first).textContent), "a stale earlier success overwrote the latest panel");
    assert(!/Ranges stale/.test(body(first).textContent), "the stale fragment leaked into the inspector");
    assertOpen(first, "Charts");
    assertGrid(first);
  });
  await step("an older failure cannot replace the latest pick; Retry re-requests it", async function () {
    env.open(first, "named-ranges");
    env.open(first, "charts");
    env.fail("charts", "HTTP 503", 503);
    await settle();
    assertOpen(first, "Charts");
    assert(/Error loading panel/.test(body(first).textContent), "the latest failure is not explained");
    assert(/HTTP 503/.test(body(first).textContent), "the failure reason is missing");
    const retry = body(first).querySelector("[data-sheet-panel-retry]");
    assert(retry, "the failed panel has no Retry action");
    assert.strictEqual(retry.getAttribute("data-sheet-panel-retry"), "charts", "Retry targets the wrong tool");

    env.reply("named-ranges", '<div class="ss-panel" id="named-ranges-panel">Ranges stale</div>');
    await settle();
    assert(!/Ranges stale/.test(body(first).textContent), "an older success replaced the latest failure");

    const before = env.fragments("charts").length;
    retry.click();
    await settle();
    assert.strictEqual(env.fragments("charts").length, before + 1, "Retry did not send one new request");
    env.reply("charts", '<div class="ss-panel" id="charts-panel">Charts retried</div>');
    await settle();
    assert(/Charts retried/.test(body(first).textContent), "Retry did not mount the panel");
    assertGrid(first);
  });
  await step("closing while a request is pending discards the late response", async function () {
    env.open(first, "validations");
    assertGrid(first);
    env.close(first);
    assertClosed(first);
    assertGrid(first);

    env.reply("validations", '<div class="ss-panel" id="validations-panel">Too late</div>');
    await settle();
    assertClosed(first);
    assertGrid(first);
  });
  await step("a network rejection after close cannot reopen the inspector", async function () {
    env.open(first, "protection");
    env.close(first);
    env.reject("protection", "offline");
    await settle();
    assertClosed(first);
    assertGrid(first);
  });
  await step("switching workbook mid-request discards the old workbook's panel", async function () {
    env.open(first, "array-formulas");
    first.inst.sheetId = "book-2";
    first.inst.loadedSheet = { id: "book-2", name: "Other", worksheets: [{ name: "Sheet1", data: {} }] };
    env.sandbox.SheetPanelDrawer.invalidateForTarget("book-2");
    assertClosed(first);
    env.reply("array-formulas", '<div class="ss-panel" id="array-formulas-panel">Old book</div>');
    await settle();
    assertClosed(first);
    assert(!/Old book/.test(body(first).textContent), "the old workbook's panel mounted after the switch");
    assertGrid(first);
  });

  await step("two workbook windows keep independent inspectors", async function () {
    first.inst.sheetId = "book-1";
    first.inst.loadedSheet = first.sheet;
    env.open(first, "external-links");
    env.open(second, "charts");
    assertOpen(first, "External Links");
    assertOpen(second, "Charts");
    assertGrid(first);
    assertGrid(second);

    env.reply("charts", '<div class="ss-panel" id="charts-panel">Second window charts</div>');
    await settle();
    assert(/Second window charts/.test(body(second).textContent), "the second window did not mount its panel");
    assert(/Loading/.test(body(first).textContent), "the first window was changed by the second window's reply");

    env.reply("external-links", '<div class="ss-panel" id="external-links-panel">First window links</div>');
    await settle();
    assert(/First window links/.test(body(first).textContent), "the first window did not mount its own panel");
    assert(/Second window charts/.test(body(second).textContent), "the second window was overwritten");
    assertGrid(first);
    assertGrid(second);
  });

  await step("empty workbook state stays inside the inspector and offers a way back", async function () {
    first.inst.loadedSheet = null;
    first.inst.sheetId = "current";
    env.sandbox.__LOADED_SHEET = null;
    env.sandbox.__SHEET_INITIAL_ID = null;
    const before = env.calls.length;
    env.open(first, "conditional-formats");
    assert.strictEqual(env.calls.length, before, "an empty workbook still requested a fragment");
    assertGrid(first);
    assertOpen(first, "Conditional Formatting");
    assert(/Load a spreadsheet first/.test(body(first).textContent), "the empty state is missing its explanation");
    const back = body(first).querySelector("[data-sheet-panel-close]");
    assert(back, "the empty state has no way back to the grid");
    back.click();
    assertClosed(first);
    assertGrid(first);
  });

  await step("Esc closes the inspector without touching the grid", async function () {
    first.inst.loadedSheet = first.sheet;
    first.inst.sheetId = first.sheet.id;
    env.sandbox.__LOADED_SHEET = first.sheet;
    env.sandbox.__SHEET_INITIAL_ID = first.sheet.id;
    env.open(first, "named-ranges");
    env.reply("named-ranges", '<div class="ss-panel" id="named-ranges-panel">Ranges</div>');
    await settle();
    assertOpen(first, "Named Ranges");
    first.body.dispatchEvent({ type: "keydown", key: "Escape", target: first.button, preventDefault: function () {}, stopPropagation: function () {} });
    assertClosed(first);
    assertGrid(first);
  });

  await step("the shipped stylesheet docks beside the grid and becomes a mobile sheet", function () {
    const css = read(CSS_REL);
    assert(/\.sheet-main\s*>\s*\.sheet-inspector[\s\S]*?flex:\s*0 0/.test(css), "the wide inspector does not dock beside the grid");
    assert(/\.sheet-inspector\[hidden\]\s*\{\s*display:\s*none/.test(css), "the closed inspector is not removed from layout");
    assert(/@media\s*\(max-width:\s*760px\)[\s\S]*?\.sheet-main\s*>\s*\.sheet-inspector[\s\S]*?position:\s*absolute/.test(css),
      "phones do not get a dismissible inspector sheet");
    assert(/max-block-size:\s*70dvh/.test(css), "the phone inspector has no height cap");
    assert(/min-block-size:\s*44px/.test(css) && /min-inline-size:\s*44px/.test(css),
      "the inspector actions are not 44px targets");
  });

  console.log("\n" + passed + " passed, " + failures.length + " failed");
  if (failures.length) {
    console.error("Failures: " + failures.join(" | "));
    process.exit(1);
  }
})();
