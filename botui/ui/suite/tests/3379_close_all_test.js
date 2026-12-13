"use strict";
/*
 * #3379 — Close All Windows regression harness.
 * Run: node botui/ui/suite/tests/3379_close_all_test.js
 */
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

test("taskbar exposes Close All, wired to closeAll and disabled initially", function () {
  var html = src("desktop.html");
  assert(/id="taskbarCloseAll"[^>]*disabled/.test(html), "disabled attribute");
  assert(/aria-label="Close all windows"/.test(html), "aria-label");
  assert(/data-i18n-aria-label="taskbar-close-all"/.test(html), "data-i18n aria label");
  assert(/onclick="window\.WindowManager[^"]*closeAll\(\)"/.test(html), "onclick closeAll");
  assert(/aria-keyshortcuts="Alt\+Shift\+W"/.test(html), "keyboard shortcut advertised");
  assert(html.indexOf("taskbar-close-all.css") >= 0, "close-all stylesheet linked");
  assert(html.indexOf("04b_close_all.js") >= 0, "close-all module loaded");
});

test("close-all CSS is token-based and keeps the label at desktop width", function () {
  var css = src("css/desktop/taskbar-close-all.css");
  assert(css.indexOf("--id-focus") >= 0, "focus token");
  assert(css.indexOf("--id-accent") < 0, "no ad-hoc accent");
  assert(css.indexOf("[data-dirty=\"true\"]::before") >= 0, "dirty marker");
  assert(css.indexOf("@media (max-width: 760px)") >= 0, "compact layout");
  assert(css.indexOf(".taskbar-close-all-label") >= 0, "label element styled");
});

test("window manager module registers the guard and the dirty API", function () {
  var js = src("js/window-manager/04b_close_all.js");
  ["setWindowDirty", "isWindowDirty", "registerCloseGuard", "closeAll", "_confirmClose", "_closeSnapshot"].forEach(function (name) {
    assert(js.indexOf(name) >= 0, name + " defined");
  });
  assert(js.indexOf("openedAt !== entry.openedAt") >= 0, "reopened windows skipped");
  assert(js.indexOf("_closeAllRunning") >= 0, "double-click guard");
  assert(js.indexOf("_pendingCloseConfirm") >= 0, "single confirmation");
});

function loadCloseAll(modalAnswer) {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var methods = {};
  function WindowManager() {}
  var WM = {
    defineMethods: function (proto, table) { Object.keys(table).forEach(function (key) { methods[key] = table[key]; }); },
    WindowManager: WindowManager,
  };
  sandbox.context.__GBWindowManager = WM;
  sandbox.context.WindowManager = WindowManager;
  var confirmCalls = 0;
  sandbox.context.GBModal = {
    confirm: function (message) {
      confirmCalls += 1;
      sandbox.context._lastConfirmMessage = message;
      return Promise.resolve(modalAnswer);
    },
  };
  load("js/window-manager/04_window_state.js", sandbox);
  load("js/window-manager/04b_close_all.js", sandbox);
  var proto = {
    _closeGuards: {},
    _closeNow: function (id) {
      this.closed.push(id);
      this.openWindows = this.openWindows.filter(function (w) { return w.id !== id; });
    },
    focus: function () {},
    canCloseAll: methods.canCloseAll,
    closeAll: methods.closeAll,
    getWindow: function (id) {
      return this.openWindows.filter(function (w) { return w.id === id; })[0] || null;
    },
    setWindowDirty: methods.setWindowDirty,
    isWindowDirty: methods.isWindowDirty,
    _prepareEditorClose: methods._prepareEditorClose,
    _runCloseGuard: methods._runCloseGuard,
    _closeGuardFor: methods._closeGuardFor,
    _refreshCloseAll: function () {},
    _setCloseAllBusy: function () {},
    _confirmClose: methods._confirmClose,
    _closeSnapshot: methods._closeSnapshot,
  };
  proto.close = methods._requestClose;
  return { proto: proto, sandbox: sandbox, confirmCalls: function () { return confirmCalls; } };
}

test("closeAll asks once for dirty roots and closes the snapshot once each", function () {
  var loaded = loadCloseAll(true);
  var proto = loaded.proto;
  proto.openWindows = [
    { id: "docs", openedAt: 1, ownerId: null, dirty: true, title: "Docs" },
    { id: "sheet", openedAt: 2, ownerId: null, dirty: true, title: "Sheet" },
    { id: "chat", openedAt: 3, ownerId: null, dirty: false, title: "Chat" },
    { id: "sheet-child", openedAt: 4, ownerId: "sheet", dirty: true, title: "Child" },
  ];
  proto.closed = [];
  return proto.closeAll().then(function (closed) {
    assert(closed === 3, "three roots closed");
    assert(loaded.confirmCalls() === 1, "one confirmation");
    assert(/Docs/.test(loaded.sandbox.context._lastConfirmMessage), "dirty list names Docs");
    assert(/Sheet/.test(loaded.sandbox.context._lastConfirmMessage), "dirty list names Sheet");
    assert(proto.closed.indexOf("sheet-child") < 0, "children are not closed twice");
  });
});

test("closeAll cancel keeps every window and a reopened window is left alone", function () {
  var cancel = loadCloseAll(false);
  cancel.proto.openWindows = [
    { id: "docs", openedAt: 1, ownerId: null, dirty: true, title: "Docs" },
    { id: "mail", openedAt: 2, ownerId: null, dirty: false, title: "Mail" },
  ];
  cancel.proto.closed = [];
  return cancel.proto.closeAll().then(function (closed) {
    assert(closed === 0 && cancel.proto.closed.length === 0, "cancel closes nothing");
    var reopen = loadCloseAll(true);
    reopen.proto.openWindows = [{ id: "docs", openedAt: 1, ownerId: null, dirty: false, title: "Docs" }];
    reopen.proto.closed = [];
    reopen.proto.openWindows = [{ id: "docs", openedAt: 99, ownerId: null, dirty: false, title: "Docs" }];
    return reopen.proto._closeSnapshot([{ id: "docs", openedAt: 1 }], 0, 0).then(function (count) {
      assert(count === 0 && reopen.proto.closed.length === 0, "reopened window untouched");
    });
  });
});

test("a rejected close guard keeps the window open", function () {
  var loaded = loadCloseAll(true);
  var proto = loaded.proto;
  proto.openWindows = [{ id: "docs", openedAt: 1, ownerId: null, dirty: true, title: "Docs" }];
  proto.closed = [];
  proto._closeGuards.docs = function () { return Promise.resolve(false); };
  return proto.close("docs", { confirmed: true }).then(function (ok) {
    assert(ok === false, "close refused");
    assert(proto.closed.length === 0, "window still open");
  });
});

test("Close All waits for editors and preserves failed or replaced windows", async function () {
  var loaded = loadCloseAll(true);
  var proto = loaded.proto;
  var doc = loaded.sandbox.context.document;
  var calls = 0;
  proto.closed = [];
  proto.openWindows = ["docs", "sheet", "slides"].map(function (id) {
    var app = { gbBeforeClose: async function () {
      calls++;
      await Promise.resolve();
      if (id === "slides") doc._ids["window-slides"] = doc.createElement("div");
      return id !== "sheet";
    } };
    var host = doc.createElement("div");
    host.id = "window-" + id;
    host.querySelector = function (selector) { return selector === "[data-gb-app]" ? app : null; };
    doc.body.appendChild(host);
    return { id: id, title: id, dirty: true, openedAt: 1 };
  });
  var pending = proto.closeAll();
  assert(proto.closed.length === 0, "no teardown before the save");
  assert(await pending === 1, "only the saved editor closed");
  assert(proto.closed[0] === "docs" && calls === 3, "each editor consulted once");
  assert(!doc.getElementById("window-sheet").inert, "failed editor remains usable");
  assert(loaded.confirmCalls() === 0, "no discard prompt before an editor save");
});

h.finish();
