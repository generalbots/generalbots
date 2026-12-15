#!/usr/bin/env node
"use strict";

/*
 * #3756 — opening a two-slide deck from Files left one thumbnail and
 * "Untitled Presentation" in the title field.
 *
 * Offline regression:
 *   1. Runs the shipped slides/modules/99_init.js + 04_events.js in a vm with
 *      a synthetic two-slide deck. A Files-card open must ask for slide two's
 *      filmstrip, bind the verified title and replace the stale blank rail.
 *   2. Does the same through the htmx afterSwap fallback (the metadata card
 *      posts a view fragment directly when the JS opener was not installed).
 *   3. Opens a synthetic Drive/PPTX import whose stored name is still the
 *      blank placeholder: the file stem supplies the title and both slides
 *      render.
 *   4. Pins the server fragment contract: the inner canvas wrapper has a
 *      unique id and the filmstrip carries the deck identity it rendered.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3756_slides_open_from_files.js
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

function makeNode(tag, attrs) {
  var node = {
    tagName: String(tag || "div").toUpperCase(),
    id: "",
    className: "",
    dataset: {},
    attrs: {},
    children: [],
    parentNode: null,
    value: "",
    textContent: "",
    style: {},
    _listeners: {}
  };
  function classes() { return node.className ? node.className.split(/\s+/) : []; }
  node.classList = {
    add: function (name) {
      var list = classes();
      if (list.indexOf(name) < 0) list.push(name);
      node.className = list.join(" ");
    },
    remove: function (name) {
      node.className = classes().filter(function (part) { return part !== name; }).join(" ");
    },
    contains: function (name) { return classes().indexOf(name) >= 0; },
    toggle: function (name, on) {
      if (on) node.classList.add(name); else node.classList.remove(name);
    }
  };
  node.getAttribute = function (name) {
    if (name === "class") return node.className || null;
    if (name === "id") return node.id || null;
    return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null;
  };
  node.setAttribute = function (name, value) {
    node.attrs[name] = String(value);
    if (name === "id") node.id = String(value);
    if (name === "class") node.className = String(value);
  };
  node.removeAttribute = function (name) { delete node.attrs[name]; };
  node.appendChild = function (child) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = node;
    node.children.push(child);
    return child;
  };
  node.removeChild = function (child) {
    var at = node.children.indexOf(child);
    if (at >= 0) node.children.splice(at, 1);
    if (child.parentNode === node) child.parentNode = null;
    return child;
  };
  node.clear = function () {
    node.children.slice().forEach(function (child) { node.removeChild(child); });
  };
  node.addEventListener = function (name, fn) {
    node._listeners[name] = node._listeners[name] || [];
    node._listeners[name].push(fn);
  };
  node.removeEventListener = function (name, fn) {
    var list = node._listeners[name] || [];
    for (var i = list.length - 1; i >= 0; i--) {
      if (list[i] === fn) list.splice(i, 1);
    }
  };
  node.closest = function (selector) {
    var cursor = node;
    while (cursor) {
      if (matches(cursor, selector)) return cursor;
      cursor = cursor.parentNode;
    }
    return null;
  };
  node.querySelectorAll = function (selector) {
    var out = [];
    node.children.forEach(function (child) {
      if (matches(child, selector)) out.push(child);
      if (child.querySelectorAll) out = out.concat(child.querySelectorAll(selector));
    });
    return out;
  };
  node.querySelector = function (selector) { return node.querySelectorAll(selector)[0] || null; };
  Object.keys(attrs || {}).forEach(function (key) {
    node.setAttribute(key, attrs[key]);
  });
  return node;
}

function simpleMatch(node, part) {
  if (!node || !part) return false;
  if (part.charAt(0) === "#") return node.id === part.slice(1);
  if (part.charAt(0) === ".") return node.classList.contains(part.slice(1));
  if (part.charAt(0) === "[") {
    var attr = /^\[([^=\]]+)(?:([\^$*]?=)["']?([^"'\]]*)["']?)?\]$/.exec(part);
    if (!attr) return false;
    var value = node.getAttribute(attr[1]);
    if (attr[2] === undefined) return value !== null && value !== undefined;
    if (value === null || value === undefined) return false;
    value = String(value);
    if (attr[2] === "^=") return value.indexOf(attr[3]) === 0;
    if (attr[2] === "$=") return value.slice(-attr[3].length) === attr[3];
    if (attr[2] === "*=") return value.indexOf(attr[3]) !== -1;
    return value === attr[3];
  }
  return node.tagName === part.toUpperCase();
}

function matches(node, selector) {
  return String(selector).split(",").some(function (raw) {
    var chain = raw.trim().split(/\s+/);
    var cursor = node;
    for (var i = chain.length - 1; i >= 0; i--) {
      if (!simpleMatch(cursor, chain[i])) return false;
      cursor = cursor.parentNode;
    }
    return true;
  });
}

function makeView(id, name, slideCount) {
  var view = makeNode("div", { "class": "sl-view", id: "slides-view" });
  view.dataset.presentationId = id;
  view.dataset.currentSlide = "0";
  var header = makeNode("div", { "class": "sl-view-header" });
  var heading = makeNode("h2");
  heading.textContent = name;
  header.appendChild(heading);
  view.appendChild(header);
  var meta = makeNode("div", { "class": "sl-view-meta" });
  meta.textContent = slideCount + " slides";
  view.appendChild(meta);
  var canvasHost = makeNode("div", { "class": "sl-canvas-container", id: "slides-canvas-container" });
  var canvas = makeNode("div", { "class": "sl-canvas", id: "slide-canvas" });
  canvasHost.appendChild(canvas);
  view.appendChild(canvasHost);
  return view;
}

function makeThumbs(id, slideCount) {
  var rail = makeNode("div", { "class": "sl-thumb-rail" });
  rail.setAttribute("data-deck-id", id);
  for (var i = 0; i < slideCount; i++) {
    var thumb = makeNode("div", { "class": "sl-thumb" });
    thumb.dataset.slide = String(i);
    thumb.dataset.index = String(i);
    rail.appendChild(thumb);
  }
  return rail;
}

function makeDocument() {
  var listeners = {};
  var body = makeNode("body");
  var app = makeNode("div", { id: "slides-app", "class": "gb-app slides-app" });
  body.appendChild(app);
  var title = makeNode("input", { id: "presTitle" });
  title.value = "Untitled Presentation";
  app.appendChild(title);
  var status = makeNode("div", { id: "slides-tools-status" });
  app.appendChild(status);
  var sidebar = makeNode("div", { id: "sidebar-thumbs" });
  app.appendChild(sidebar);
  var content = makeNode("div", { id: "slides-content" });
  app.appendChild(content);

  var document = {
    readyState: "loading",
    body: body,
    documentElement: makeNode("html"),
    querySelector: function (selector) { return body.querySelector(selector); },
    querySelectorAll: function (selector) { return body.querySelectorAll(selector); },
    getElementById: function (id) { return body.querySelector("#" + id); },
    createElement: function (tag) { return makeNode(tag); },
    createElementNS: function (_ns, tag) { return makeNode(tag); },
    addEventListener: function (name, fn) {
      listeners[name] = listeners[name] || [];
      listeners[name].push(fn);
    },
    removeEventListener: function (name, fn) {
      var list = listeners[name] || [];
      var at = list.indexOf(fn);
      if (at >= 0) list.splice(at, 1);
    },
    dispatch: function (name, event) {
      (listeners[name] || []).slice().forEach(function (fn) { fn(event); });
    }
  };
  document.querySelector("#slides-content"); // non-vacuity: the host exists
  return { document: document, app: app, title: title, status: status, sidebar: sidebar, content: content };
}

function boot(decks, options) {
  options = options || {};
  var dom = makeDocument();
  var calls = [];
  var sandbox = {
    console: console,
    document: dom.document,
    Date: Date,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    RegExp: RegExp,
    Math: Math,
    Number: Number,
    Promise: Promise,
    URLSearchParams: URLSearchParams,
    FormData: function FormData() { this.fields = []; },
    setTimeout: function (fn) { fn(); return 0; },
    clearTimeout: function () {},
    fetch: options.fetch || function () { return Promise.reject(new Error("unexpected fetch")); },
    location: { search: options.search || "" },
    __gbAppParams__: options.appParams || {},
    __SLIDES_PRESENTATION_ID: options.deckId || "blank-deck",
    gbT: function (key, fallback) { return fallback || key; },
    SlideCanvas: { attach: function () {} },
    $$: function (selector, root) { return (root || dom.document).querySelectorAll(selector); },
    addEventListener: function () {},
    crypto: { randomUUID: function () { return "blank-deck"; } }
  };
  sandbox.FormData.prototype.append = function (name, value, filename) {
    this.fields.push({ name: name, value: value, filename: filename });
  };
  sandbox.htmx = {
    process: function () {},
    ajax: function (method, url, config) {
      calls.push({ method: method, url: url, target: config && config.target, values: config && config.values });
      var match = /[?&]id=([^&]+)/.exec(url);
      var id = match ? decodeURIComponent(match[1]) : "";
      var deck = decks[id] || { name: "Untitled Presentation", slides: 1 };
      var target = dom.document.getElementById(config && config.target === "#sidebar-thumbs"
        ? "sidebar-thumbs" : "slides-content");
      if (url.indexOf("/presentation-view") !== -1) {
        target.clear();
        target.appendChild(makeView(id, deck.name, deck.slides));
      } else if (url.indexOf("/slide-thumbnails") !== -1) {
        target.clear();
        target.appendChild(makeThumbs(id, deck.slides));
      }
      dom.document.dispatch("htmx:afterSwap", { detail: { target: target }, target: target });
    }
  };
  sandbox.window = sandbox;
  var context = vm.createContext(sandbox);
  vm.runInContext(readSuite("slides/modules/98_open_guard.js"), context, { filename: "98_open_guard.js" });
  vm.runInContext(readSuite("slides/modules/99_init.js"), context, { filename: "99_init.js" });
  vm.runInContext(readSuite("slides/modules/04_events.js"), context, { filename: "04_events.js" });
  // A blank deck was already on screen before the Files selection.
  dom.content.appendChild(makeView(options.deckId || "blank-deck", "Untitled Presentation", 1));
  dom.sidebar.appendChild(makeThumbs(options.deckId || "blank-deck", 1));
  return { sandbox: sandbox, dom: dom, calls: calls, context: context };
}

function thumbCount(dom) {
  return dom.sidebar.querySelectorAll(".sl-thumb").length;
}

async function a_files_open_binds_two_slides_and_the_file_title() {
  var decks = {
    "two-slide-deck": { name: "Quarterly Review", slides: 2 }
  };
  var app = boot(decks, {
    fetch: function (url) {
      check(url === "/api/slides/two-slide-deck", "the Files card reads the selected deck");
      return Promise.resolve({
        ok: true,
        json: function () {
          return Promise.resolve({
            id: "two-slide-deck",
            name: "Quarterly Review",
            slides: [{ id: "s1" }, { id: "s2" }]
          });
        }
      });
    }
  });
  app.sandbox.loadDeckById("two-slide-deck");
  await flush();
  await flush();

  check(thumbCount(app.dom) === 2, "two thumbnails render for a two-slide deck");
  check(app.dom.title.value === "Quarterly Review", "the title field comes from the verified deck");
  check(app.dom.title.value.indexOf("Untitled") === -1, "no Untitled placeholder remains");
  check(app.sandbox.__SLIDES_PRESENTATION_ID === "two-slide-deck", "saves target the opened deck");
  check(app.calls.some(function (call) {
    return call.url.indexOf("/slide-thumbnails?id=two-slide-deck") !== -1;
  }), "the filmstrip is fetched for the same deck id");
  check(app.calls.some(function (call) {
    return call.url.indexOf("/presentation-view?id=two-slide-deck") !== -1;
  }), "the canvas is fetched for the same deck id");
  var hxVals = app.dom.title.getAttribute("hx-vals");
  check(hxVals.indexOf('"id":"two-slide-deck"') !== -1, "the rename target follows the opened deck");
}

async function the_afterSwap_fallback_heals_a_direct_card_swap() {
  var decks = {
    "file-deck": { name: "File Deck", slides: 2 }
  };
  var app = boot(decks, {
    fetch: function () { return Promise.reject(new Error("no fetch on the direct swap path")); }
  });
  // The metadata card's hx-post swaps only #slides-content; afterSwap must
  // adopt the rendered deck and refresh the rail/title itself. The request is
  // a tracked user selection (#3774), so tag its generation before the swap.
  var requestConfig = {
    path: "/suite/slides/fragments/view",
    headers: {},
    parameters: { id: "file-deck", action: "load" }
  };
  app.dom.document.dispatch("htmx:configRequest", { detail: requestConfig });
  app.dom.document.dispatch("htmx:beforeSwap", {
    detail: { target: app.dom.content, requestConfig: requestConfig, shouldSwap: true },
    target: app.dom.content
  });
  app.dom.content.clear();
  app.dom.content.appendChild(makeView("file-deck", "File Deck", 2));
  app.dom.document.dispatch("htmx:afterSwap", {
    detail: { target: app.dom.content },
    target: app.dom.content
  });
  await flush();

  check(thumbCount(app.dom) === 2, "the fallback refreshes the rail to two thumbnails");
  check(app.dom.title.value === "File Deck", "the fallback binds the rendered heading title");
  check(app.dom.title.value.indexOf("Untitled") === -1, "the fallback removes the Untitled placeholder");
  check(app.sandbox.__SLIDES_PRESENTATION_ID === "file-deck", "the fallback adopts the rendered deck id");
}

async function a_late_blank_response_cannot_replace_the_selected_deck() {
  var decks = {
    "selected-deck": { name: "Selected Deck", slides: 2 }
  };
  var app = boot(decks, {
    fetch: function (url) {
      check(url === "/api/slides/selected-deck", "the late-response test opens the selected deck");
      return Promise.resolve({
        ok: true,
        json: function () {
          return Promise.resolve({
            id: "selected-deck",
            name: "Selected Deck",
            slides: [{ id: "s1" }, { id: "s2" }]
          });
        }
      });
    }
  });
  app.sandbox.__gbSlidesOpenState.deckId = "blank-deck";
  app.sandbox.__gbSlidesOpenState.viewDeckId = "blank-deck";
  app.sandbox.__gbSlidesOpenState.railDeckId = "blank-deck";
  app.sandbox.loadDeckById("selected-deck");
  await flush();
  await flush();

  // The old blank-deck view lands after the selected deck settled.
  app.dom.content.clear();
  app.dom.content.appendChild(makeView("blank-deck", "Untitled Presentation", 1));
  app.dom.document.dispatch("htmx:afterSwap", {
    detail: { target: app.dom.content },
    target: app.dom.content
  });
  await flush();

  var shown = app.dom.content.querySelector(".sl-view");
  check(shown && shown.dataset.presentationId === "selected-deck",
    "a late blank view is replaced by the selected deck");
  check(thumbCount(app.dom) === 2, "the late blank response cannot shrink the rail");
  check(app.dom.title.value === "Selected Deck" && app.dom.title.value.indexOf("Untitled") === -1,
    "the late blank response cannot restore the Untitled title");
}

async function a_drive_import_uses_the_file_title_and_keeps_both_slides() {
  var imported = {
    id: "source-two-slide",
    name: "Untitled Presentation",
    slides: [{ id: "s1" }, { id: "s2" }]
  };
  var app = boot({
    "source-two-slide": { name: "Two Slide Deck", slides: 2 }
  }, {
    search: "?file=Two%20Slide%20Deck.pptx&bucket=notes",
    fetch: function (url) {
      if (url === "/api/files/download-inline") {
        return Promise.resolve({ ok: true, blob: function () { return Promise.resolve({ size: 128 }); } });
      }
      if (url === "/api/slides/import") {
        return Promise.resolve({ ok: true, json: function () { return Promise.resolve(imported); } });
      }
      return Promise.reject(new Error("unexpected fetch " + url));
    }
  });
  app.sandbox.loadDrivePresentationIntoApp();
  await flush();
  await flush();

  check(thumbCount(app.dom) === 2, "the imported two-slide deck renders two thumbnails");
  check(app.dom.title.value === "Two Slide Deck", "the file stem supplies the title");
  check(app.dom.title.value.indexOf("Untitled") === -1, "the import leaves no Untitled placeholder");
  check(app.sandbox.__SLIDES_PRESENTATION_ID === "source-two-slide", "saves target the imported deck");
}

function the_server_fragments_agree_on_the_deck_identity() {
  var sidebars = readRepo("botserver/crates/botslides/src/ui_fragments/sidebars.rs");
  check(sidebars.indexOf('id="slides-content"') === -1,
    "the inner canvas wrapper no longer duplicates the shell host id");
  check(sidebars.split('id="slides-canvas-container"').length - 1 === 2,
    "both presentation fragments use the unique inner wrapper id");
  var bridge = readRepo("botserver/crates/botslides/src/ui_fragments/get_bridge.rs");
  check(bridge.indexOf("data-deck-id=") !== -1,
    "the filmstrip fragment carries the deck id it rendered");
  check(bridge.indexOf("for (index, slide) in pres.slides.iter().enumerate()") !== -1,
    "the filmstrip renders one thumbnail per stored slide");
  var cards = readRepo("botserver/crates/botslides/src/ui_fragments/mod.rs");
  check(cards.indexOf("data-slides-deck-id=") !== -1,
    "Files metadata cards expose the deck id to the opener");
  check(cards.indexOf("click[!window.gbSlidesOpenDeck]") !== -1,
    "the htmx card request is only the no-JS fallback");
  var importer = readRepo("botserver/crates/botslides/src/handlers/import.rs");
  check(importer.indexOf("existing.name == \"Untitled Presentation\"") !== -1,
    "a Drive reopen replaces only the blank title placeholder with the file name");
  check(importer.indexOf("crate::pptx::load_pptx(effective)") !== -1,
    "PPTX files still go through the full package parser");
  var order = readRepo("botserver/crates/botslides/src/pptx/order.rs");
  check(order.indexOf("slide_part_names") !== -1 &&
    order.indexOf("names.retain(|name| archive.by_name(name).is_ok())") !== -1,
    "the PPTX parser keeps every slide in presentation order");
}

(async function run() {
  await a_files_open_binds_two_slides_and_the_file_title();
  await the_afterSwap_fallback_heals_a_direct_card_swap();
  await a_late_blank_response_cannot_replace_the_selected_deck();
  await a_drive_import_uses_the_file_title_and_keeps_both_slides();
  the_server_fragments_agree_on_the_deck_identity();
  console.log("PASS issue_3756_slides_open_from_files (" + passed + " checks)");
})().catch(function (error) {
  console.error("FAIL issue_3756_slides_open_from_files");
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
