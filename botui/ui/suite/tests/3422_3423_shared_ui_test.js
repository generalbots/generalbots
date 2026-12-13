"use strict";
/*
 * #3422 / #3423 — shared dialog and announcement regression harness.
 * Run: node botui/ui/suite/tests/3422_3423_shared_ui_test.js
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;
var flush = h.flush;

test("all ten locales carry the shared dialog/toast/taskbar keys", function () {
  var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  var required = {
    "ui-navigation.ftl": ["taskbar-close-all", "taskbar-close-all-label"],
    "ui-shell.ftl": ["window-unsaved", "close-all-title", "close-all-unsaved-message",
      "close-all-accept", "close-all-cancel", "close-all-incomplete-title",
      "close-all-incomplete-message", "toast-repeated"],
    "desktop.ftl": ["modal-accept", "modal-cancel"],
    "sheet-reporting.ftl": ["sheet-named-range-prompt"],
    "docs-nav.ftl": ["docs-link-url-prompt"],
  };
  locales.forEach(function (locale) {
    Object.keys(required).forEach(function (file) {
      var text = fs.readFileSync(path.resolve(__dirname, "../../../../botlib/locales", locale, file), "utf8");
      required[file].forEach(function (key) {
        assert(new RegExp("^" + key + "\\s*=", "m").test(text), locale + " " + file + " " + key);
      });
    });
  });
});

function loadModal() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  load("js/gb-modal.js", sandbox);
  return { doc: doc, sandbox: sandbox, modal: sandbox.context.GBModal };
}

test("GBModal.confirm accepts with Enter and restores focus without native confirm", function () {
  var loaded = loadModal();
  var previous = new loaded.doc.createElement("button");
  previous.focus();
  var callbacks = [];
  var promise = loaded.modal.confirm("Delete this row?", {
    title: "Confirm",
    onYes: function () { callbacks.push("yes"); },
    onNo: function () { callbacks.push("no"); },
  });
  assert(typeof promise.then === "function", "confirm returns a promise");
  var backdrop = loaded.doc.body.children[loaded.doc.body.children.length - 1];
  assert(backdrop.innerHTML.indexOf("data-gb-modal-cancel") < backdrop.innerHTML.indexOf("data-gb-modal-accept"), "cancel before accept");
  var root = backdrop.querySelector(".gb-modal");
  loaded.doc.activeElement = root;
  var keydown = loaded.doc._listeners.keydown[loaded.doc._listeners.keydown.length - 1];
  keydown({ key: "Enter", target: root, preventDefault: function () {}, stopPropagation: function () {} });
  return promise.then(function (result) {
    assert(result === true, "resolved true");
    assert(callbacks.join(",") === "yes", "onYes once");
    assert(previous._focused === true, "focus restored");
    assert(loaded.sandbox.raw._nativeConfirm === 0, "no native confirm");
  });
});

test("GBModal.confirm cancels on Escape and via the cancel button", function () {
  var loaded = loadModal();
  var first = loaded.modal.confirm("First?");
  var backdrop = loaded.doc.body.children[loaded.doc.body.children.length - 1];
  var root = backdrop.querySelector(".gb-modal");
  var keydown = loaded.doc._listeners.keydown[loaded.doc._listeners.keydown.length - 1];
  keydown({ key: "Escape", target: root, preventDefault: function () {}, stopPropagation: function () {} });
  return first.then(function (result) {
    assert(result === false, "Escape returns false");
    var second = loaded.modal.confirm("Second?");
    var next = loaded.doc.body.children[loaded.doc.body.children.length - 1];
    next.querySelector("[data-gb-modal-cancel]").click();
    return second.then(function (value) { assert(value === false, "cancel button returns false"); });
  });
});

test("GBModal.prompt returns the trimmed value and legacy callback", function () {
  var loaded = loadModal();
  var seen = null;
  var promise = loaded.modal.prompt("Name this range:", { defaultValue: "range1", onOk: function (value) { seen = value; } });
  var backdrop = loaded.doc.body.children[loaded.doc.body.children.length - 1];
  assert(backdrop.innerHTML.indexOf('value="range1"') >= 0, "default value rendered");
  backdrop.querySelector("[data-gb-modal-accept]").click();
  return promise.then(function (value) {
    assert(value === "typed value", "trimmed value returned");
    assert(seen === "typed value", "legacy onOk callback fired");
    assert(loaded.sandbox.raw._nativePrompt === 0, "no native prompt");
  });
});

test("GBModal keeps the legacy (message, callback) overload", function () {
  var loaded = loadModal();
  var called = 0;
  var promise = loaded.modal.confirm("Remove this?", { onYes: function () { called += 1; } });
  var backdrop = loaded.doc.body.children[loaded.doc.body.children.length - 1];
  backdrop.querySelector("[data-gb-modal-accept]").click();
  return promise.then(function (ok) {
    assert(ok === true && called === 1, "legacy callback and promise agree");
  });
});

function loadToasts() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  load("js/gb-toasts.js", sandbox);
  return { doc: doc, sandbox: sandbox, toasts: sandbox.context.GBToasts };
}

test("GBToasts uses one live region and no role-bearing visible toast", function () {
  var loaded = loadToasts();
  loaded.toasts.show("Saved", "The document was saved", "success");
  var polite = loaded.doc.getElementById("gb-toast-live-polite");
  var assertive = loaded.doc.getElementById("gb-toast-live-assertive");
  assert(polite && polite.getAttribute("aria-live") === "polite", "polite region");
  assert(assertive && assertive.getAttribute("aria-live") === "assertive", "assertive region");
  var toast = loaded.doc.body.children.filter(function (node) { return /gb-toast/.test(node.className); })[0];
  assert(toast, "visible toast created");
  assert(!toast.getAttribute("role"), "visible toast carries no live role");
});

test("GBToasts coalesces an identical message and announces once", function () {
  var loaded = loadToasts();
  var first = loaded.toasts.show("Save failed", "Disk full", "error");
  var second = loaded.toasts.show("Save failed", "Disk full", "error");
  assert(first && second === first, "same toast reused");
  var toasts = loaded.doc.body.children.filter(function (node) { return /gb-toast\b/.test(node.className); });
  assert(toasts.length === 1, "one visible toast");
  var body = toasts[0].querySelector(".gb-toast-body");
  var count = body.children.filter(function (node) { return /gb-toast-count/.test(node.className); })[0];
  assert(count && /2/.test(count.textContent), "repeat count shown");
  flush(loaded.sandbox, 4);
  var assertive = loaded.doc.getElementById("gb-toast-live-assertive");
  assert(assertive.textContent === "" || assertive.textContent === "Save failed: Disk full", "single queued announcement");
});

test("GBToasts keeps errors persistent and preserves retry", function () {
  var loaded = loadToasts();
  var retried = 0;
  loaded.toasts.show("Upload failed", "The server rejected the file", "error", {
    retry: function () { retried += 1; return true; },
  });
  var toast = loaded.doc.body.children.filter(function (node) { return /gb-toast\b/.test(node.className); })[0];
  assert(toast.getAttribute("data-gb-toast-persistent") === "true", "error persists");
  var retry = toast.querySelector(".gb-toast-retry");
  assert(retry, "retry button rendered");
  retry.click();
  assert(retried === 1, "retry invoked");
  loaded.toasts.show("Saved", "All good", "success");
  var success = loaded.doc.body.children.filter(function (node) {
    return /gb-toast\b/.test(node.className) && /gb-toast-success/.test(node.className);
  })[0];
  assert(success.getAttribute("data-gb-toast-persistent") === "false", "success is transient");
});

test("canceling a pending sheet or canvas confirmation makes no change", async function () {
  var loaded = loadModal();
  var ctx = loaded.sandbox.context;
  var removed = 0;
  ctx.__LOADED_SHEET = { worksheets: [{ name: "A" }, { name: "B" }] };
  ctx.SheetAPI = { deleteWorksheet: function () { removed++; return Promise.resolve(); } };
  ctx._canvasApp = { elements: [{}], history: [], historyIndex: -1, redraw: function () {} };
  load("sheet/js/modules-sheet-advanced/06_tabs.js", loaded.sandbox);
  load("canvas/modules/03_canvas_tools.js", loaded.sandbox);
  function cancelDialog() {
    var nodes = loaded.doc.body.children;
    nodes[nodes.length - 1].querySelector("[data-gb-modal-cancel]").click();
  }
  var sheet = ctx.SheetTabs.deleteWorksheet(0);
  assert(removed === 0, "worksheet waits for user approval");
  cancelDialog();
  await sheet;
  assert(removed === 0, "cancel leaves the worksheet intact");
  var canvas = ctx._canvasApp.clearCanvas();
  assert(ctx._canvasApp.elements.length === 1, "canvas waits for user approval");
  cancelDialog();
  await canvas;
  assert(ctx._canvasApp.elements.length === 1, "cancel leaves the canvas intact");
});

h.finish();
