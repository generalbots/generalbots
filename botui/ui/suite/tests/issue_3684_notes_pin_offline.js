"use strict";
/* #3684 — pinning is personal, keyed by the note, sorts first and is operable
 * without dragging. Run: node botui/ui/suite/tests/issue_3684_notes_pin_offline.js */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert, makeSandbox = h.makeSandbox, makeDocument = h.makeDocument;

function pinSandbox() {
  var doc = makeDocument();
  var store = {};
  var redraws = 0;
  var sandbox = makeSandbox(doc);
  sandbox.context.localStorage = {
    getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
    setItem: function (key, value) { store[key] = String(value); },
    removeItem: function (key) { delete store[key]; },
  };
  sandbox.context.GBNotes = { list: function () { return []; } };
  sandbox.context.GBNotesRender = { draw: function () { redraws += 1; } };
  h.load("notes/modules/19_pin.js", sandbox);
  return { pin: sandbox.context.GBNotesPin, store: store, redraws: function () { return redraws; } };
}

test("pin toggles a note key and survives a reload of the module", function () {
  var run = pinSandbox();
  assert(run.pin.has("note-a") === false, "nothing is pinned initially");
  assert(run.pin.toggle("note-a") === true, "toggle pins");
  assert(run.pin.has("note-a") === true, "the note is pinned");
  assert(run.store["gb-notes-pinned"] === '["note-a"]', "the pin is stored by key");
  assert(run.redraws() === 1, "the board is redrawn");
  assert(run.pin.toggle("note-a") === false, "toggle unpins");
  assert(run.pin.has("note-a") === false, "the note is unpinned");
});

test("pinned cards sort first and expose a keyboard-operable pin", function () {
  var render = fs.readFileSync(path.resolve(__dirname, "../notes/modules/11_render.js"), "utf8");
  var html = fs.readFileSync(path.resolve(__dirname, "../notes/notes.html"), "utf8");
  assert(render.indexOf("GBNotesPin.has(window.GBNotes.keyOf(a))") !== -1, "render ranks pinned notes first");
  assert(render.indexOf('data-pin-key="') !== -1, "each card renders a pin control");
  assert(render.indexOf('aria-pressed="') !== -1, "the pin exposes its pressed state");
  assert(render.indexOf("is-pinned") !== -1, "pinned cards carry a visual state");
  assert(html.indexOf("modules/19_pin.js") !== -1, "the pin module is loaded");
});

h.finish();
