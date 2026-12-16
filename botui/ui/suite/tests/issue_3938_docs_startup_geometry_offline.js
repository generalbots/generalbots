#!/usr/bin/env node
"use strict";

/*
 * #3938 — Docs startup reserved the ribbon and the page only after the window
 * was already visible: the toolbar layout arrived with the JS-injected editor
 * styles, overflow decisions were measured against an unstyled/hidden host,
 * and the loaded .docs-pages wrapper added 24px on top of the page margin.
 *
 * The startup sheet now reserves two fixed toolbar rows (78px desktop, 104px
 * compact) and one page origin; the geometry module marks that reservation,
 * creates the page before data arrives, and the toolbar is measured inside the
 * window-manager's pre-paint reveal event, never against a zero-width host.
 *
 * Runs the shipped fragment/CSS/modules over tests/lib/mini_dom.js.
 * No server, browser, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3938_docs_startup_geometry_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const DOCS = path.join(SUITE, "docs");
const MODULES = path.join(DOCS, "modules");
const REVEAL = "gb:window-first-frame";

let passed = 0;
let failed = 0;
const failures = [];

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  failures.push(label + (detail === undefined ? "" : " :: " + JSON.stringify(detail)));
  console.log("FAIL: " + label + (detail === undefined ? "" : " :: " + JSON.stringify(detail)));
}
function equal(actual, expected, label) {
  check(actual === expected, label, { actual: actual, expected: expected });
}
function read(file) { return fs.readFileSync(file, "utf8"); }
function moduleSrc(name) { return read(path.join(MODULES, name)); }
function count(text, pattern) { return (text.match(pattern) || []).length; }

/* ----- mini DOM fixture: one owning window with the Docs fragment ----- */

function setWidth(el, width) {
  el.clientWidth = width;
  el._rect = { width: width };
}

function buildWindow(options) {
  const opts = options || {};
  const document = createDocument();
  const body = document.createElement("div");
  body.id = "window-body-docs";
  body.className = "window-body-glass";
  body.setAttribute("data-gb-window-style", opts.ready ? "ready" : "loading");
  if (opts.ready) body.classList.add("gb-window-ready");

  const content = document.createElement("div");
  content.className = "gb-window-content";
  const app = document.createElement("div");
  app.id = "docs-app";
  app.className = "gb-app docs-app";
  app.innerHTML =
    '<div class="docs-toolbar">' +
    '<div class="docs-toolbar-row docs-toolbar-row-main">' +
    '<button id="earlyBtn" type="button">B</button></div>' +
    '<div class="docs-toolbar-row docs-toolbar-row-format"></div>' +
    "</div>" +
    '<div class="docs-main"><div class="docs-content" id="docs-content"></div></div>';
  content.appendChild(app);
  body.appendChild(content);
  document.body.appendChild(body);
  setWidth(content, opts.width === undefined ? 900 : opts.width);
  return { document: document, body: body, content: content, app: app };
}

function makeContext(document) {
  const state = { calls: [], articles: [] };
  const sandbox = {
    console: console,
    Promise: Promise,
    Date: Date,
    Math: Math,
    JSON: JSON,
    String: String,
    Object: Object,
    Array: Array,
    RegExp: RegExp,
    Number: Number,
    parseFloat: parseFloat,
    isFinite: isFinite,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    document: document,
    addEventListener: function () {},
    dispatchEvent: function () {},
    getComputedStyle: function () {
      return { getPropertyValue: function (name) { return name === "--docs-page-origin" ? "24px" : ""; } };
    },
    gbLogError: function () {},
    docsT: function (key, fallback) { return fallback == null ? key : fallback; },
    GBToolbarOverflow: {
      init: function (options) { state.calls.push(options); }
    },
    /* The shipped ensureDocArticle lives in 03_editor.js; the startup
       module only needs the page element it returns. */
    ensureDocArticle: function () {
      const host = document.getElementById("docs-content");
      let article = host.querySelector("article");
      if (!article) {
        article = document.createElement("article");
        article.className = "docs-doc-view";
        article.id = "doc-content";
        article.setAttribute("contenteditable", "true");
        host.appendChild(article);
        state.articles.push(article);
      }
      return article;
    }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  state.sandbox = sandbox;
  return state;
}

function loadModule(name, state) {
  vm.runInContext(moduleSrc(name), state.sandbox, { filename: name });
}

function bootDocs(ui) {
  const state = makeContext(ui.document);
  loadModule("18_toolbar_overflow.js", state);
  loadModule("18b_reserve_geometry.js", state);
  return state;
}

function reveal(ui) {
  ui.document.dispatchEvent({
    type: REVEAL,
    detail: { windowId: "docs", appId: "docs" }
  });
}

/* 1. The reservation exists before the reveal; the toolbar is measured inside
 * the reveal dispatch, with the actual host width and the page origin fixed. */
function testReserveBeforeReveal() {
  const ui = buildWindow({ width: 900 });
  const state = bootDocs(ui);
  const app = ui.app;

  equal(state.calls.length, 0, "nothing is measured while the style gate is loading");
  equal(app.getAttribute("data-docs-startup"), "reserved", "the app marks its startup reservation");
  equal(app.getAttribute("data-docs-ribbon-rows"), "2", "the reserved ribbon has two rows");
  equal(app.getAttribute("data-docs-page-origin"), "24", "the page origin is reserved at 24px");
  equal(app.getAttribute("data-docs-measure"), "deferred", "a loading host is not the final size");

  equal(state.articles.length, 1, "the page that owns the origin exists before the reveal");
  const article = state.articles[0];
  equal(article.getAttribute("contenteditable"), "true", "the reserved page is editable");
  equal(article.getAttribute("id"), "doc-content", "the reserved page carries the editor id");

  let clicked = false;
  ui.document.getElementById("earlyBtn").addEventListener("click", function () { clicked = true; });
  ui.document.getElementById("earlyBtn").click();
  check(clicked, "an early click reaches its command before the document data");

  article.focus();
  let keyed = false;
  article.addEventListener("keydown", function (event) {
    keyed = true;
    check(!event.defaultPrevented, "the early keystroke is not cancelled for startup decoration");
  });
  article.dispatchEvent({
    type: "keydown",
    key: "A",
    preventDefault: function () { this.defaultPrevented = true; },
    stopPropagation: function () {}
  });
  check(keyed, "the early keystroke reaches the reserved page");
  equal(ui.document.activeElement, article, "startup keeps the input focus");

  ui.body.classList.add("gb-window-ready");
  reveal(ui);

  equal(state.calls.length, 1, "overflow is placed synchronously inside the reveal event");
  check(state.calls[0] && state.calls[0].moreKey === "docs-overflow-more",
    "the shared overflow module receives the Docs adapter keys", state.calls[0]);
  equal(app.getAttribute("data-docs-measure"), "ready", "the measured host is final");
  equal(ui.document.activeElement, article, "the reveal does not steal focus");
  equal(app.getAttribute("data-docs-page-origin"), "24", "the reveal does not move the page origin");
}

/* 2. A hidden zero-width host is never measured as the final size; the same
 * reservation finishes as soon as the host gets a width. */
function testHiddenHostDeferred() {
  const ui = buildWindow({ width: 0, ready: true });
  const state = bootDocs(ui);
  reveal(ui);

  equal(state.calls.length, 0, "a zero-width host places no overflow items");
  equal(ui.app.getAttribute("data-docs-measure"), "deferred", "the deferred state is visible to recovery");

  setWidth(ui.content, 900);
  equal(state.sandbox.docsReserveStartupGeometry(), true, "the reserved geometry completes once a width exists");
  equal(state.calls.length, 1, "the real host width drives the overflow decision");
  equal(ui.app.getAttribute("data-docs-measure"), "ready", "the recovered host is measured");
}

/* 3. A loaded document wraps the page in .docs-pages: the ribbon row count and
 * the page origin must not change, so the page cannot shift after reveal. */
function testPageDoesNotShift() {
  const ui = buildWindow({ width: 900, ready: true });
  const state = bootDocs(ui);
  reveal(ui);
  const origin = ui.app.getAttribute("data-docs-page-origin");
  const rows = ui.app.getAttribute("data-docs-ribbon-rows");

  const host = ui.document.getElementById("docs-content");
  const pages = ui.document.createElement("div");
  pages.className = "docs-pages";
  const loaded = ui.document.createElement("article");
  loaded.className = "docs-doc-view";
  loaded.setAttribute("contenteditable", "true");
  loaded.setAttribute("data-doc-id", "doc-2");
  pages.appendChild(loaded);
  host.innerHTML = "";
  host.appendChild(pages);

  state.sandbox.docsReserveStartupGeometry();

  equal(ui.app.getAttribute("data-docs-page-origin"), origin, "document data keeps the page origin");
  equal(ui.app.getAttribute("data-docs-ribbon-rows"), rows, "document data keeps the ribbon row count");
  equal(ui.app.getAttribute("data-docs-measure"), "ready", "the loaded page keeps the measured host");
}

/* 4. The shipped fragment loads the reservation before the toolbar markup and
 * before any script, and keeps the startup geometry script beside its adapter. */
function testFragmentContract() {
  const html = read(path.join(DOCS, "docs.html"));
  const cssAt = html.indexOf("/suite/docs/docs-startup.css");
  const appAt = html.indexOf('id="docs-app"');
  const firstScript = html.indexOf("<script");
  const adapterAt = html.indexOf("/suite/docs/modules/18_toolbar_overflow.js");
  const geometryAt = html.indexOf("/suite/docs/modules/18b_reserve_geometry.js");

  check(cssAt !== -1, "the fragment links the startup geometry sheet");
  check(cssAt < appAt, "the startup sheet is requested before the toolbar markup");
  check(cssAt < firstScript, "the startup sheet is requested before the first script");
  check(geometryAt > adapterAt, "reservation loads after the overflow adapter");
  equal(count(html, /class="docs-toolbar-row /g), 2, "the shipped toolbar declares exactly two rows");
  check(!/https?:\/\//.test(html), "the fragment loads no external asset");
}

/* 5. The sheet itself reserves the geometry; the JS never invents a size. */
function testStylesheetContract() {
  const css = read(path.join(DOCS, "docs-startup.css")).replace(/\/\*[\s\S]*?\*\//g, "");
  const numbers = (pattern) => Array.from(css.matchAll(pattern)).map((match) => Number(match[1]));
  const ribbons = numbers(/--docs-ribbon-block:\s*(\d+)px/g);
  const mains = numbers(/\.docs-toolbar-row-main[^{]*\{[^}]*block-size:\s*(\d+)px/g);
  const formats = numbers(/\.docs-toolbar-row-format[^{]*\{[^}]*block-size:\s*(\d+)px/g);

  check(/#docs-app\.docs-app\s*\{[^}]*--docs-ribbon-block:\s*78px/.test(css),
    "the desktop ribbon reserves 78px");
  check(/#docs-app\.docs-app\s*\{[^}]*--docs-page-origin:\s*24px/.test(css),
    "the sheet declares the page origin");
  check(/#docs-app\.docs-app \.docs-toolbar\s*\{[^}]*flex-direction:\s*column/.test(css),
    "the ribbon is a column from the first layout");
  check(/#docs-app\.docs-app \.docs-toolbar-row-main\s*\{[^}]*block-size:\s*38px/.test(css),
    "the main row has a fixed block size");
  check(/#docs-app\.docs-app \.docs-toolbar-row-format\s*\{[^}]*block-size:\s*40px/.test(css),
    "the format row has a fixed block size");
  check(css.indexOf("--docs-ribbon-block: 104px") !== -1, "the compact ribbon reserves 104px");
  check(/#docs-app\.docs-app \.docs-pages\s*\{\s*padding-block:\s*0;/.test(css),
    "the loaded page wrapper adds no offset over the article margin");
  check(/#docs-app\.docs-app \.docs-toolbar-row > \.toolbar-overflow-btn\s*\{[^}]*visibility:\s*hidden/s.test(css),
    "the row chevron reserves its slot instead of appearing after the reveal");
  check(!/#[0-9a-f]{3,8}\b|rgba?\(/i.test(css), "the startup sheet adds no ad-hoc colour");

  equal(ribbons.length, 3, "the sheet reserves a desktop ribbon and both compact breakpoints");
  equal(mains.length, 3, "every ribbon declares a main row height");
  equal(formats.length, 3, "every ribbon declares a format row height");
  equal(mains[0] + formats[0], ribbons[0], "the desktop ribbon is exactly its two rows", {
    ribbon: ribbons[0], main: mains[0], format: formats[0]
  });
  for (let index = 1; index < ribbons.length; index += 1) {
    equal(mains[index] + formats[index], ribbons[index], "compact ribbon " + index + " is exactly its two rows", {
      ribbon: ribbons[index], main: mains[index], format: formats[index]
    });
    equal(ribbons[index], 104, "compact ribbon " + index + " reserves 104px");
  }
}

/* 6. The modules own the ordering: no bootstrap timer measures first, and the
 * reveal listener is the one that places the overflow. */
function testModuleContract() {
  const adapter = moduleSrc("18_toolbar_overflow.js");
  const geometry = moduleSrc("18b_reserve_geometry.js");

  ["docsInitToolbarOverflow", "docsToolbarOverflowReady", "hostWidth", "stylesReady", REVEAL].forEach(function (token) {
    check(adapter.indexOf(token) !== -1, "the overflow adapter covers " + token);
  });
  check(!/setTimeout\(init, 300\)/.test(adapter), "no unguarded bootstrap timer measures the toolbar");
  ["docsReserveStartupGeometry", "data-docs-ribbon-rows", "data-docs-page-origin",
    "data-docs-measure", "ensureDocArticle", REVEAL].forEach(function (token) {
    check(geometry.indexOf(token) !== -1, "the geometry module covers " + token);
  });
  check(geometry.indexOf("hostWidth(app) <= 0") !== -1,
    "the geometry module rejects a zero-width host");
}

function main() {
  testReserveBeforeReveal();
  testHiddenHostDeferred();
  testPageDoesNotShift();
  testFragmentContract();
  testStylesheetContract();
  testModuleContract();
  console.log("issue_3938_docs_startup_geometry_offline: " + passed + " passed, " + failed + " failed");
  if (failed) console.log(failures.join("\n"));
  process.exit(failed === 0 ? 0 : 1);
}

main();
