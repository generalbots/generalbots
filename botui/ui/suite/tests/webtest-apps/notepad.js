"use strict";
var h = require("./00_harness");

h.test("NOTEPAD: files exist", function () {
  h.assert(h.fileExists("notepad/notepad.js"), "notepad.js missing");
  h.assert(h.fileExists("notepad/modules/13_delta.js"), "notepad delta module missing");
});

h.test("NOTEPAD: mounts after load (readyState complete)", function () {
  var src = h.readFile("notepad/notepad.js");
  h.assert(/readyState/.test(src), "notepad.js missing readyState guard");
  var doc = h.makeDocument({ readyState: "complete", ids: ["gb-notepad-root", "gb-notepad-files", "gb-notepad-new", "gb-notepad-del", "gb-notepad-text", "gb-notepad-status"] });
  var sandbox = {
    window: {},
    document: doc,
    localStorage: { getItem: function () { return null; }, setItem: function () {} },
    Date: Date, Math: Math, JSON: JSON,
    console: { warn: function () {}, error: function () {}, log: function () {} },
    setTimeout: function (fn) { return 0; },
    clearTimeout: function () {},
    gbT: function (k,f){return f;},
  };
  sandbox.window = sandbox;
  h.loadScript("notepad/notepad.js", sandbox);
  h.assert(doc.getElementById("gb-notepad-text"), "notepad editor marker present");
});

h.test("NOTEPAD: one listener per control (New button)", function () {
  var doc = h.makeDocument({ readyState: "complete", ids: ["gb-notepad-root", "gb-notepad-files", "gb-notepad-new", "gb-notepad-del", "gb-notepad-text", "gb-notepad-status"] });
  var sandbox = {
    window: {},
    document: doc,
    localStorage: { getItem: function () { return null; }, setItem: function () {} },
    Date: Date, Math: Math, JSON: JSON,
    console: { warn: function () {}, error: function () {}, log: function () {} },
    setTimeout: function (fn) { return 0; }, clearTimeout: function () {},
    gbT: function (k,f){return f;},
  };
  sandbox.window = sandbox;
  h.loadScript("notepad/notepad.js", sandbox);
  var clicks = h.countListeners(doc.getElementById("gb-notepad-new"), "click");
  h.assert(clicks <= 1, "expected <=1 click listener on gb-notepad-new, got " + clicks);
});

h.test("NOTEPAD: hostile input as text (textarea/value path)", function () {
  var src = h.readFile("notepad/modules/13_delta.js");
  h.assert(src.indexOf(".value") !== -1 || src.indexOf("textContent") !== -1,
    "notepad delta should write text values, not HTML");
});

h.test("NOTEPAD: #2962 guards the root and every control lookup", function () {
  var src = h.readFile("notepad/notepad.js");
  h.assert(src.indexOf('if (!root || !root.classList || root.dataset.npInit === "1") return;') !== -1,
    "the app root must be null/classList-guarded before any DOM access");
  h.assert(src.indexOf("if (!sel || !ta || !status || !newBtn || !delBtn) return;") !== -1,
    "missing controls must fail closed instead of throwing on addEventListener");
  h.assert(src.indexOf('root.querySelector("#gb-notepad-new").addEventListener') === -1 &&
    src.indexOf('root.querySelector("#gb-notepad-del").addEventListener') === -1,
    "no direct listener binding on a fresh querySelector result");
});

h.test("NOTEPAD: #2962 boot does not throw when controls are missing", function () {
  var root = h.makeElement("gb-notepad-root", "div");
  root.querySelector = function () { return null; };
  var doc = {
    readyState: "complete",
    getElementById: function (id) { return id === "gb-notepad-root" ? root : null; },
    addEventListener: function () {},
  };
  var sandbox = {
    document: doc,
    localStorage: { getItem: function () { return null; }, setItem: function () {} },
    Date: Date, Math: Math, JSON: JSON,
    console: { warn: function () {}, error: function () {}, log: function () {} },
    setTimeout: function () { return 0; }, clearTimeout: function () {},
    gbT: function (k, f) { return f; },
  };
  sandbox.window = sandbox;
  h.loadScript("notepad/notepad.js", sandbox);
  h.assert(root.dataset.npInit !== "1",
    "an incomplete shell must stay uninitialized so a later boot can retry");
});

function notepadSandbox(opts) {
  opts = opts || {};
  var data = opts.data || {};
  var blocked = opts.blocked === true;
  var doc = h.makeDocument({ readyState: "complete", ids: ["gb-notepad-root", "gb-notepad-files", "gb-notepad-new", "gb-notepad-del", "gb-notepad-text", "gb-notepad-status", "gb-notepad-retry"] });
  var sandbox = {
    window: {},
    document: doc,
    localStorage: {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
      setItem: function (key, value) {
        if (blocked && key.indexOf("gb-notepad-index") === 0) throw new Error("quota");
        data[key] = String(value);
      },
      removeItem: function (key) { delete data[key]; },
    },
    Date: Date, Math: Math, JSON: JSON,
    console: { warn: function () {}, error: function () {}, log: function () {} },
    setTimeout: function (fn) { return 0; }, clearTimeout: function () {},
    gbT: function (k, f) { return f; },
  };
  sandbox.window = sandbox;
  sandbox.setBlocked = function (value) { blocked = value; };
  sandbox.data = data;
  h.loadScript("notepad/notepad.js", sandbox);
  return { sandbox: sandbox, doc: doc };
}

h.test("NOTEPAD: #3460 failed index write keeps the draft visible and retries", function () {
  var built = notepadSandbox({ blocked: true });
  var status = built.doc.getElementById("gb-notepad-status");
  var retry = built.doc.getElementById("gb-notepad-retry");
  var ta = built.doc.getElementById("gb-notepad-text");
  h.assert(ta.value.indexOf("Welcome to Notepad") === 0, "the unsaved welcome note should stay visible");
  h.assert(status.textContent.indexOf("Not saved") === 0, "a failed write must not report Saved, got: " + status.textContent);
  h.assert(retry.hidden === false, "the retry action should be visible after a failure");
  built.sandbox.setBlocked(false);
  retry.dispatchEvent({ type: "click", target: retry, preventDefault: function () {} });
  h.assert(Object.prototype.hasOwnProperty.call(built.sandbox.data, "gb-notepad-index:anonymous"),
    "retry should persist the pending index");
  h.assert(status.textContent === "Saved", "retry should restore the Saved status, got: " + status.textContent);
  h.assert(retry.hidden === true, "retry should hide after a successful save");
});

h.test("NOTEPAD: #3460 notes are isolated per authenticated account", function () {
  var data = {};
  data["gb-user-data"] = JSON.stringify({ id: "user-a" });
  var a = notepadSandbox({ data: data });
  a.doc.getElementById("gb-notepad-text").value = "private A";
  a.doc.getElementById("gb-notepad-text").dispatchEvent({ type: "input", target: a.doc.getElementById("gb-notepad-text") });
  h.assert(Object.prototype.hasOwnProperty.call(data, "gb-notepad-index:user-a"), "user A index missing");
  var aIndex = data["gb-notepad-index:user-a"];

  data["gb-user-data"] = JSON.stringify({ id: "user-b" });
  var b = notepadSandbox({ data: data });
  h.assert(Object.prototype.hasOwnProperty.call(data, "gb-notepad-index:user-b"), "user B index missing");
  h.assert(data["gb-notepad-index:user-a"] === aIndex, "user B must not rewrite user A's notes");
});

h.test("NOTEPAD: #3381 restores the caret and focuses the editor", function () {
  var data = {
    "gb-user-data": JSON.stringify({ id: "user-c" }),
    "gb-notepad-index:user-c": JSON.stringify({ note: "hello world" }),
    "gb-notepad-caret:user-c": JSON.stringify({ note: { start: 2, end: 5 } }),
    "gb-notepad-last:user-c": "note",
  };
  var built = notepadSandbox({ data: data });
  var ta = built.doc.getElementById("gb-notepad-text");
  h.assert(ta.value === "hello world", "the note body should restore");
  h.assert(ta.selectionStart === 2 && ta.selectionEnd === 5, "the saved selection should restore");
  h.assert(ta.focused === true, "the textarea should receive focus after restore");
});

h.test("NOTEPAD: #3381 a blank note starts at the beginning", function () {
  var data = {
    "gb-user-data": JSON.stringify({ id: "user-d" }),
    "gb-notepad-index:user-d": JSON.stringify({ blank: "" }),
    "gb-notepad-last:user-d": "blank",
  };
  var built = notepadSandbox({ data: data });
  var ta = built.doc.getElementById("gb-notepad-text");
  h.assert(ta.value === "", "the blank note should be empty");
  h.assert(ta.selectionStart === 0 && ta.selectionEnd === 0, "a blank note should start at position 0");
});
