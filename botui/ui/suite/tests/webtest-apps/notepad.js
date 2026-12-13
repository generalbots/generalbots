"use strict";
var h = require("./00_harness");

h.test("NOTEPAD: files exist", function () {
  h.assert(h.fileExists("notepad/notepad.js"), "notepad.js missing");
  h.assert(h.fileExists("notepad/modules/13_delta.js"), "notepad delta module missing");
  h.assert(h.fileExists("notepad/modules/20_find.js"), "notepad find module missing");
  h.assert(h.fileExists("notepad/modules/25_rewrite.js"), "notepad rewrite module missing");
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
    "gb-notepad-caret:user-c": JSON.stringify({ note: { start: 2, end: 5, scrollTop: 11 } }),
    "gb-notepad-last:user-c": "note",
  };
  var built = notepadSandbox({ data: data });
  var ta = built.doc.getElementById("gb-notepad-text");
  h.assert(ta.value === "hello world", "the note body should restore");
  h.assert(ta.selectionStart === 2 && ta.selectionEnd === 5, "the saved selection should restore");
  h.assert(ta.scrollTop === 11, "the saved scroll position should restore");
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

function findSandbox() {
  var doc = h.makeDocument({ readyState: "complete", ids: [
    "gb-notepad-root", "gb-notepad-text", "gb-notepad-status", "gb-notepad-find",
    "gb-notepad-find-input", "gb-notepad-replace-input", "gb-notepad-find-count",
    "gb-notepad-replace-undo", "gb-notepad-find-open", "gb-notepad-find-prev",
    "gb-notepad-find-next", "gb-notepad-find-close", "gb-notepad-replace-one",
    "gb-notepad-replace-all", "gb-notepad-replace-review", "gb-notepad-review-title",
    "gb-notepad-review-list", "gb-notepad-review-apply", "gb-notepad-review-cancel",
  ] });
  var calls = { persist: 0, mark: 0 };
  var sandbox = {
    window: {}, document: doc, localStorage: { getItem: function () { return null; }, setItem: function () {} },
    Date: Date, Math: Math, JSON: JSON, String: String, RegExp: RegExp,
    console: { warn: function () {}, error: function () {}, log: function () {} },
    setTimeout: function () { return 0; }, clearTimeout: function () {},
    gbT: function (key, fallback) { return fallback; },
  };
  sandbox.window = sandbox;
  h.loadScript("notepad/modules/20_find.js", sandbox);
  var root = doc.getElementById("gb-notepad-root");
  var ta = doc.getElementById("gb-notepad-text");
  var status = doc.getElementById("gb-notepad-status");
  var api = sandbox.GBNotepadFind.init({
    root: root, ta: ta, status: status, t: sandbox.gbT, logError: function () {},
    persist: function () { calls.persist += 1; }, mark: function () { calls.mark += 1; },
  });
  return { doc: doc, ta: ta, api: api, calls: calls };
}

function click(doc, id) {
  doc.getElementById(id).dispatchEvent({ type: "click", target: doc.getElementById(id), preventDefault: function () {} });
}

h.test("NOTEPAD: #3540 replace all previews every match, then undoes once", function () {
  var built = findSandbox();
  var ta = built.ta;
  ta.value = "one\ntwo one";
  ta.selectionStart = 1;
  ta.selectionEnd = 3;
  ta.scrollTop = 7;
  built.api.open(false);
  built.doc.getElementById("gb-notepad-find-input").value = "one";
  built.doc.getElementById("gb-notepad-replace-input").value = "ONE";
  click(built.doc, "gb-notepad-replace-all");
  var review = built.doc.getElementById("gb-notepad-replace-review");
  var list = built.doc.getElementById("gb-notepad-review-list");
  h.assert(review.hidden === false, "replace all should open the review list first");
  h.assert(list.children.length === 2, "the review should list every match, got " + list.children.length);
  h.assert(ta.value === "one\ntwo one", "preview must not change the draft");
  click(built.doc, "gb-notepad-review-apply");
  h.assert(ta.value === "ONE\ntwo ONE", "applying the review should replace all matches");
  h.assert(review.hidden === true, "the review list should close after applying");
  h.assert(built.calls.persist === 1, "one persistence pass after the replacement");
  click(built.doc, "gb-notepad-replace-undo");
  h.assert(ta.value === "one\ntwo one", "one-step undo must restore the original line endings");
  h.assert(ta.selectionStart === 1 && ta.selectionEnd === 3,
    "undo should restore the selection captured before the replacement");
});

h.test("NOTEPAD: #3540 closing find restores the pre-find caret and scroll", function () {
  var built = findSandbox();
  var ta = built.ta;
  ta.value = "alpha beta\ngamma";
  ta.selectionStart = 2;
  ta.selectionEnd = 6;
  ta.scrollTop = 9;
  built.doc.getElementById("gb-notepad-find-input").value = "alpha";
  built.api.open(false);
  h.assert(ta.selectionStart === 0 && ta.selectionEnd === 5, "opening find should select the first match");
  built.api.close(true);
  h.assert(ta.selectionStart === 2 && ta.selectionEnd === 6, "closing find should restore the saved caret");
  h.assert(ta.scrollTop === 9, "closing find should restore the saved scroll position");
});

function rewriteSandbox() {
  var doc = h.makeDocument({ readyState: "complete", ids: [
    "gb-notepad-root", "gb-notepad-text", "gb-notepad-status", "gb-notepad-rewrite",
    "gb-notepad-rewrite-panel", "gb-notepad-rewrite-excerpt", "gb-notepad-rewrite-host",
    "gb-notepad-rewrite-close",
  ] });
  var captured = null;
  var sandbox = {
    window: {}, document: doc, localStorage: { getItem: function () { return null; }, setItem: function () {} },
    Date: Date, Math: Math, JSON: JSON, String: String,
    console: { warn: function () {}, error: function () {}, log: function () {} },
    setTimeout: function () { return 0; }, clearTimeout: function () {},
    gbT: function (key, fallback) { return fallback; },
    GBEntityChat: {
      attach: function (host, config) {
        captured = { host: host, config: config, updates: [] };
        return { update: function (next) { captured.updates.push(next); } };
      },
    },
  };
  sandbox.window = sandbox;
  h.loadScript("notepad/modules/25_rewrite.js", sandbox);
  var root = doc.getElementById("gb-notepad-root");
  var ta = doc.getElementById("gb-notepad-text");
  var status = doc.getElementById("gb-notepad-status");
  var scope = "user-a";
  var api = sandbox.GBNotepadRewrite.init({
    root: root, ta: ta, status: status, t: sandbox.gbT, logError: function () {},
    scope: function () { return scope; }, note: function () { return "note"; },
  });
  return { doc: doc, ta: ta, api: api, captured: function () { return captured; }, setScope: function (v) { scope = v; } };
}

h.test("NOTEPAD: #3540 rewrite shares only the reviewed excerpt through the handoff", function () {
  var built = rewriteSandbox();
  var ta = built.ta;
  ta.value = "hello world";
  ta.selectionStart = 0;
  ta.selectionEnd = 5;
  ta.scrollTop = 3;
  click(built.doc, "gb-notepad-rewrite");
  var captured = built.captured();
  h.assert(captured && captured.config.recheck, "the shared handoff must receive a recheck callback");
  h.assert(captured.config.context === "Selection: hello", "only the reviewed excerpt should be shared");
  h.assert(built.doc.getElementById("gb-notepad-rewrite-panel").hidden === false,
    "the chip and editable question should be visible");
  h.assert(captured.config.recheck().allowed === true, "the unchanged selection should still be allowed");
  ta.setSelectionRange(6, 11);
  built.api.updateSelection();
  h.assert(captured.config.recheck().allowed === false,
    "changing the selection must invalidate the reviewed excerpt");
  h.assert(captured.updates[captured.updates.length - 1].context === "",
    "the chip should drop the context when the selection changes");
  ta.setSelectionRange(0, 5);
  built.setScope("user-b");
  h.assert(captured.config.recheck().allowed === false,
    "a scope change must invalidate the reviewed excerpt");
  built.setScope("user-a");
  built.api.close(true);
  h.assert(ta.selectionStart === 0 && ta.selectionEnd === 5 && ta.scrollTop === 3,
    "closing the Chat panel should return the caret and scroll");
});
