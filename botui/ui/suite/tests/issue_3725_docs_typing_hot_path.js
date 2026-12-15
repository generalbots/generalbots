"use strict";

// #3725 — Docs performance hot path.
//
// Typing in a large document must not stringify the article or force a layout
// measurement on every key. This test runs the shipped 01_state.js, 02_save.js
// and 03_editor.js in a Node vm and counts:
//
//   * article.innerHTML gets   (whole-article serialization)
//   * article.scrollHeight gets (forced page measurement)
//
// The contract: 0 reads during the typing burst, exactly one of each at flush.
// It also replays a beforeinput/input pair to prove the caret stays where the
// pre-edit selection put it.

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var MODULES = path.resolve(__dirname, "..", "docs", "modules");
var failures = [];
function check(condition, message) {
  console.log((condition ? "PASS" : "FAIL") + ": " + message);
  if (!condition) failures.push(message);
}
function readModule(name) {
  return fs.readFileSync(path.join(MODULES, name), "utf8");
}
function between(source, startMarker, endMarker, label) {
  var start = source.indexOf(startMarker);
  check(start !== -1, label + ": found start marker <" + startMarker + ">");
  if (start === -1) return "";
  var end = source.indexOf(endMarker, start + startMarker.length);
  check(end !== -1, label + ": found end marker <" + endMarker + ">");
  if (end === -1) return "";
  return source.slice(start, end);
}
function wait(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms); });
}
function fallbackTranslate(key, fallback, params) {
  var text = String(fallback == null ? key : fallback);
  if (!params) return text;
  return text.replace(/\{\s*\$?(\w+)\s*\}/g, function (match, name) {
    return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match;
  });
}

function makeArticle(html) {
  var currentHtml = String(html == null ? "" : html);
  var currentText = currentHtml.replace(/<[^>]*>/g, "");
  var listeners = {};
  var reads = { html: 0, scroll: 0, box: 0 };
  var article = {
    dataset: { docId: "doc-3725", pageH: "1123" },
    isConnected: true,
    ownerDocument: null,
    addEventListener: function (type, fn) {
      if (!listeners[type]) listeners[type] = [];
      listeners[type].push(fn);
    },
    dispatch: function (type, event) {
      var list = listeners[type] || [];
      for (var i = 0; i < list.length; i += 1) list[i](event || {});
    },
    closest: function () { return null; },
    contains: function () { return true; },
    focus: function () {},
    getAttribute: function () { return null; },
    setAttribute: function () {},
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    get scrollHeight() { reads.scroll += 1; return 2100; },
    get offsetWidth() { reads.box += 1; return 816; },
    get clientWidth() { return 900; },
    getBoundingClientRect: function () {
      reads.box += 1;
      return { top: 0, left: 0, width: 816, height: 1056 };
    },
    get textContent() { return currentText; },
    set textContent(value) { currentText = String(value == null ? "" : value); }
  };
  Object.defineProperty(article, "innerHTML", {
    get: function () { reads.html += 1; return currentHtml; },
    set: function (value) {
      currentHtml = String(value == null ? "" : value);
      currentText = currentHtml.replace(/<[^>]*>/g, "");
    }
  });
  return {
    article: article,
    reads: reads,
    setHtml: function (value) {
      // The browser updates textContent itself; only the serialized body changes
      // here so the benchmark measures the handler, not the test's own parsing.
      currentHtml = String(value == null ? "" : value);
    },
    setText: function (value) { currentText = String(value == null ? "" : value); }
  };
}

function createApp(options) {
  var config = options || {};
  var made = makeArticle(config.html);
  var article = made.article;
  var pageCount = { textContent: "" };
  var requests = [];
  var edits = [];
  var typing = [];
  var layout = { ticks: 0 };
  var selection = config.selection || { start: 0, end: 0 };
  var documentStub = {
    hidden: false,
    addEventListener: function () {},
    getElementById: function (id) {
      return id === "pageCount" ? pageCount : null;
    },
    querySelector: function (selector) {
      return selector === "article[contenteditable]" ? article : null;
    },
    querySelectorAll: function () { return []; },
    createElement: function () { return makeArticle("").article; }
  };
  var sandbox = {
    console: console,
    Date: Date,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    RegExp: RegExp,
    Math: Math,
    Number: Number,
    Promise: Promise,
    Map: Map,
    Blob: Blob,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    document: documentStub,
    docsT: fallbackTranslate,
    gbLogError: function () {},
    addEventListener: function () {},
    getSelection: function () { return { rangeCount: 0 }; },
    fetch: function (url, init) {
      var body = null;
      try { body = JSON.parse(init && init.body ? init.body : "null"); } catch (error) { body = null; }
      requests.push({ url: url, body: body });
      return Promise.resolve({
        ok: true,
        status: 200,
        json: function () { return Promise.resolve({ success: true, id: "doc-3725" }); }
      });
    }
  };
  sandbox.window = sandbox;
  var context = vm.createContext(sandbox);
  ["01_state.js", "02_save.js", "03_editor.js"].forEach(function (name) {
    vm.runInContext(readModule(name), context, { filename: name });
  });
  sandbox.SAVE_DEBOUNCE_MS = 15;
  sandbox.DOCS_MEASURE_DEBOUNCE_MS = 10;
  sandbox.getSelectionCharacterOffsets = function () { return selection; };
  sandbox.docsMeasurePageLayout = function () { layout.ticks += 1; };
  if (config.collab) {
    sandbox.GBCollab = {
      isConnected: function () { return true; },
      debouncedTypingStart: function (position) { typing.push(position); },
      sendEdit: function (payload) { edits.push(payload); },
      sendTypingStop: function () {},
      sendSelection: function () {},
      sendCursor: function () {}
    };
  }
  article.ownerDocument = { defaultView: sandbox };
  sandbox.attachEditorHandlers({ querySelector: function () { return article; } });
  // attachEditorHandlers measures once for the initial document; count only the
  // keystrokes from here.
  made.reads.html = 0;
  made.reads.scroll = 0;
  made.reads.box = 0;
  return {
    sandbox: sandbox,
    article: article,
    reads: made.reads,
    setHtml: made.setHtml,
    setText: made.setText,
    pageCount: pageCount,
    requests: requests,
    edits: edits,
    typing: typing,
    layout: layout
  };
}

function inputBurst(app, count, htmlFor) {
  for (var i = 1; i <= count; i += 1) {
    app.setHtml(htmlFor(i));
    app.article.dispatch("input", { inputType: "insertText" });
  }
}

async function runtimeTests() {
  var app = createApp({ html: "<p>hello</p>" });
  var big = "<p>" + "x".repeat(400000) + "</p>";
  var started = Date.now();
  inputBurst(app, 120, function (i) { return big + "<p>typing " + i + "</p>"; });
  var elapsed = Date.now() - started;

  check(app.reads.html === 0, "typing 120 keys does not serialize the article (innerHTML reads=" + app.reads.html + ")");
  check(app.reads.scroll === 0, "typing 120 keys does not measure scrollHeight (reads=" + app.reads.scroll + ")");
  check(app.reads.box === 0, "typing 120 keys does not read bounding boxes (reads=" + app.reads.box + ")");
  check(app.layout.ticks === 0, "typing 120 keys schedules but does not run the layout tick");
  check(elapsed < 1000, "the 120-key hot path stays bounded (elapsed=" + elapsed + " ms)");
  console.log("BENCHMARK: 120 keystrokes over a 400 KB article in " + elapsed + " ms, 0 serializations");

  await wait(120);
  check(app.reads.html === 1, "the debounced flush serializes the article exactly once (reads=" + app.reads.html + ")");
  check(app.reads.scroll === 1, "the debounced measurement reads scrollHeight exactly once (reads=" + app.reads.scroll + ")");
  check(app.layout.ticks === 1, "the debounced measurement runs the layout tick exactly once (ticks=" + app.layout.ticks + ")");
  check(app.requests.length === 1, "120 keystrokes produce one save request (requests=" + app.requests.length + ")");
  if (app.requests.length === 1) {
    check(app.requests[0].body.content === big + "<p>typing 120</p>",
      "the single save carries the latest body");
  }
  check(app.pageCount.textContent.indexOf("2 page") === 0,
    "page counter is refreshed from the single measurement (" + app.pageCount.textContent + ")");
}

function caretTest() {
  var app = createApp({ html: "<p>hello</p>", selection: { start: 3, end: 3 }, collab: true });
  app.article.dispatch("beforeinput", {
    inputType: "insertText",
    data: "X",
    getTargetRanges: function () { return []; }
  });
  app.setHtml("<p>helXlo</p>");
  app.setText("helXlo");
  app.article.dispatch("input", { inputType: "insertText" });
  check(app.edits.length === 1, "one collaboration edit is emitted for the keystroke");
  if (app.edits.length === 1) {
    var edit = app.edits[0];
    check(edit.position === 3 && edit.content === "X" && edit.removeLength === 0,
      "the edit still uses the pre-edit caret position and inserted run (" +
      JSON.stringify(edit) + ")");
  }
  check(app.reads.html === 0, "the collaboration keystroke does not serialize the article");
  check(app.article.isConnected === true, "the article stays in the DOM while typing");
}

function staticTests() {
  var editor = readModule("03_editor.js");
  var save = readModule("02_save.js");
  var layout = readModule("04_ui_a_layout.js");
  var inputHandler = between(editor, 'article.addEventListener("input", function (e) {',
    'article.addEventListener("blur", function () {', "03_editor input handler");
  check(inputHandler.indexOf("docsQueueArticleSave(article)") !== -1,
    "the input handler queues the save instead of capturing the body");
  check(inputHandler.indexOf("scheduleDocsMeasure()") !== -1,
    "the input handler schedules one deferred measurement");
  check(inputHandler.indexOf("article.innerHTML") === -1,
    "the input handler performs no synchronous whole-article serialization");
  check(inputHandler.indexOf("updatePageCount()") === -1,
    "the input handler does not measure page height synchronously");

  check(save.indexOf("function docsArticleContent(article, docId) {") !== -1,
    "02_save exposes a deferred article content provider");
  check(save.indexOf("function scheduleSaveArticle(article, title) {") !== -1,
    "02_save exposes the keystroke-safe save helper");
  check(save.indexOf("docsResolveContent(entry.content)") !== -1,
    "the flush resolves the deferred body, not a keystroke-time snapshot");
  check(save.indexOf("function capturePendingSaves() {") !== -1,
    "02_save can capture a pending body before a document switch");

  check(editor.indexOf("function scheduleDocsMeasure() {") !== -1,
    "03_editor owns the coalesced measurement scheduler");
  check(editor.indexOf("window.requestIdleCallback(docsMeasureNow") !== -1,
    "the measurement yields to an idle slot when the browser has one");
  check(editor.indexOf("DOCS_MEASURE_DEBOUNCE_MS") !== -1,
    "the measurement debounce is a named constant");

  var guides = between(layout, "function watchPageGuides() {",
    "function docsAfterContentLoad(article) {", "watchPageGuides");
  var sharedTick = guides.indexOf("scheduleDocsMeasure()");
  var fallbackTick = guides.indexOf("timer = setTimeout(function () {");
  check(sharedTick !== -1, "page guides reuse the shared measurement tick");
  check(fallbackTick === -1 || sharedTick < fallbackTick,
    "the shared tick is the primary path; the local timer is only a harness fallback");
}

async function main() {
  staticTests();
  await runtimeTests();
  caretTest();
  if (failures.length) {
    console.log("\n" + failures.length + " failure(s)");
    process.exit(1);
  }
  console.log("\nall docs typing hot-path checks passed");
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
