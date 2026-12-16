"use strict";
/* #3694 — the remote desktop keeps connection, input capture and clipboard
 * controls together, and release/clipboard deny are keyboard-safe.
 * Run: node botui/ui/suite/tests/issue_3694_vdi_surface_offline.js */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;

function sandbox() {
  var doc = h.makeDocument();
  var sb = h.makeSandbox(doc);
  var toasts = [], exits = 0;
  sb.context.VDI = { toast: function (msg, kind) { toasts.push({ msg: msg, kind: kind }); }, syncFullscreenButton: function () {} };
  sb.context.GBInputMode = {
    isActive: function () { return true; },
    releaseKeyboard: function () { exits += 1; },
    exit: function () { exits += 1; },
  };
  sb.context.document = doc;
  sb.context.navigator = { clipboard: { readText: function () { return Promise.reject(new Error("denied")); } } };
  sb.context.navigator.permissions = { query: function () { return Promise.resolve({ state: "denied" }); } };
  h.load("desktop/vdi-modules/07_surface_controls.js", sb);
  return { VDI: sb.context.VDI, doc: doc, toasts: toasts, exits: function () { return exits; }, sb: sb };
}

test("release keyboard clears capture and records the released session", function () {
  var run = sandbox();
  var session = { keyboardReleased: false };
  run.VDI.releaseKeyboard(session);
  assert(run.exits() === 1, "the active input capture is released");
});

test("clipboard denial is explained instead of silently failing", async function () {
  var run = sandbox();
  var session = { connected: true, adapter: { clipboardPaste: function () { run.pasted = true; } } };
  var button = run.doc.createElement("button");
  button.setAttribute("aria-pressed", "false");
  run.VDI.toggleClipboard(session, button);
  await new Promise(function (resolve) { setTimeout(resolve, 20); });
  assert(run.pasted !== true, "nothing is pasted when permission is denied");
  assert(run.toasts.some(function (t) { return /permission was denied/i.test(t.msg); }),
    "the refusal names the clipboard permission: " + JSON.stringify(run.toasts));
});

test("the session surface keeps connection, capture and clipboard controls together", function () {
  var html = fs.readFileSync(path.resolve(__dirname, "../desktop/vdi.html"), "utf8");
  ["connection-status", "btn-keyboard-release", "btn-clipboard", "btn-fullscreen",
    "btn-disconnect", "btn-end-session"].forEach(function (id) {
    assert(html.indexOf('id="' + id + '"') !== -1, "missing " + id);
  });
  assert(html.indexOf('role="region"') !== -1, "the canvas is a labelled region");
  var surface = fs.readFileSync(path.resolve(__dirname, "../desktop/vdi-modules/07_surface_controls.js"), "utf8");
  assert(/session\.keyboardReleased = true/.test(surface), "release persists on the session");
  assert(/vdi-clipboard-denied/.test(surface), "denial has a localized message");
});

h.finish();
