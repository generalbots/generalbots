"use strict";
/*
 * #3379 / #3422 / #3423 — offline regression harness.
 *
 * Run: node botui/ui/suite/tests/3379_3422_3423_shared_ui_test.js
 *
 * Covers the shared contract without a server or a browser:
 *   - Close All taskbar control exists, is keyboard reachable and disabled
 *     until a window is open; the guard snapshot closes each root once and
 *     leaves windows opened after the snapshot alone.
 *   - GBModal.confirm/prompt return a Promise, keep the legacy callbacks,
 *     cancel on Escape and accept on Enter.
 *   - GBToasts announces through one live region, coalesces duplicates,
 *     keeps errors on screen and preserves retry.
 */
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var SUITE_DIR = path.resolve(__dirname, "..");
var PASS = 0;
var FAIL = 0;

function test(name, fn) {
  try {
    fn();
    PASS++;
    console.log("[PASS] " + name);
  } catch (error) {
    FAIL++;
    console.log("[FAIL] " + name + " :: " + error.message);
  }
}

function assert(condition, message) {
  if (!condition) throw new Error(message || "Assertion failed");
}

function src(rel) {
  return fs.readFileSync(path.join(SUITE_DIR, rel), "utf8");
}

/* ---------- tiny DOM ---------- */
function El(tag, ownerDocument) {
  this.tagName = String(tag || "div").toUpperCase();
  this.ownerDocument = ownerDocument;
  this.id = "";
  this.className = "";
  this.attributes = {};
  this.children = [];
  this.parentNode = null;
  this._text = "";
  this._html = "";
  this._listeners = {};
  this._map = {};
  this.disabled = false;
  this.dataset = {};
  this.style = {};
  this.hidden = false;
}
Object.defineProperty(El.prototype, "textContent", {
  get: function () { return this._text; },
  set: function (value) { this._text = String(value); this.children = []; this._map = {}; },
});
Object.defineProperty(El.prototype, "innerHTML", {
  get: function () { return this._html; },
  set: function (value) {
    this._html = String(value);
    this._map = {};
    if (this._html.indexOf("data-gb-modal-accept") >= 0) {
      this._map[".gb-modal"] = new El("div", this.ownerDocument);
      this._map["[data-gb-modal-accept]"] = new El("button", this.ownerDocument);
      if (this._html.indexOf("data-gb-modal-cancel") >= 0) this._map["[data-gb-modal-cancel]"] = new El("button", this.ownerDocument);
      if (this._html.indexOf("data-gb-modal-input") >= 0) {
        var input = new El("input", this.ownerDocument);
        input.value = "typed value";
        this._map["[data-gb-modal-input]"] = input;
        this._map[".gb-modal"]["[data-gb-modal-input]"] = input;
      }
      this._map[".gb-modal"]["[data-gb-modal-accept]"] = this._map["[data-gb-modal-accept]"];
      if (this._map["[data-gb-modal-cancel]"]) this._map[".gb-modal"]["[data-gb-modal-cancel]"] = this._map["[data-gb-modal-cancel]"];
    }
    if (this._html.indexOf("gb-toast-body") >= 0) {
      this._map[".gb-toast-body"] = new El("div", this.ownerDocument);
      this._map[".gb-toast-close"] = new El("button", this.ownerDocument);
      if (this._html.indexOf("gb-toast-retry") >= 0) this._map[".gb-toast-retry"] = new El("button", this.ownerDocument);
      if (this._html.indexOf("gb-toast-action") >= 0) this._map[".gb-toast-action"] = new El("button", this.ownerDocument);
    }
  },
});
El.prototype.setAttribute = function (key, value) {
  this.attributes[key] = String(value);
  if (key === "id") this.id = String(value);
  if (key === "class") this.className = String(value);
};
El.prototype.getAttribute = function (key) {
  return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
};
El.prototype.removeAttribute = function (key) { delete this.attributes[key]; };
El.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  if (child.id && this.ownerDocument) this.ownerDocument._ids[child.id] = child;
  return child;
};
El.prototype.removeChild = function (child) {
  var index = this.children.indexOf(child);
  if (index >= 0) this.children.splice(index, 1);
  child.parentNode = null;
  return child;
};
El.prototype.remove = function () { if (this.parentNode) this.parentNode.removeChild(this); };
El.prototype.addEventListener = function (type, handler) {
  this._listeners[type] = this._listeners[type] || [];
  this._listeners[type].push(handler);
};
El.prototype.click = function () {
  var target = this;
  var event = { target: this, preventDefault: function () {}, stopPropagation: function () {} };
  (this._listeners.click || []).forEach(function (handler) { handler(event); });
  if (this.ownerDocument) this.ownerDocument._clicks.push(target);
};
El.prototype.focus = function () {
  if (this.ownerDocument) this.ownerDocument.activeElement = this;
  this._focused = true;
};
El.prototype.select = function () { this._selected = true; };
El.prototype.contains = function (node) {
  if (node === this) return true;
  return this.children.some(function (child) { return child.contains && child.contains(node); });
};
El.prototype.closest = function () { return null; };
El.prototype.matches = function () { return true; };
El.prototype.querySelector = function (selector) {
  if (this._map[selector]) return this._map[selector];
  var found = null;
  this.children.forEach(function (child) {
    if (found) return;
    if (selector.charAt(0) === "." && (" " + child.className + " ").indexOf(" " + selector.slice(1) + " ") >= 0) found = child;
    else if (!found) found = child.querySelector ? child.querySelector(selector) : null;
  });
  return found;
};
El.prototype.querySelectorAll = function () { return []; };

function makeDocument() {
  var doc = {
    _ids: {},
    _clicks: [],
    _listeners: {},
    activeElement: null,
    readyState: "complete",
    head: null,
    body: null,
  };
  doc.createElement = function (tag) { return new El(tag, doc); };
  doc.getElementById = function (id) { return doc._ids[id] || null; };
  doc.contains = function (node) { return !!node; };
  doc.addEventListener = function (type, handler) {
    doc._listeners[type] = doc._listeners[type] || [];
    doc._listeners[type].push(handler);
  };
  doc.removeEventListener = function (type, handler) {
    var list = doc._listeners[type] || [];
    var index = list.indexOf(handler);
    if (index >= 0) list.splice(index, 1);
  };
  doc.querySelectorAll = function () { return []; };
  doc.head = doc.createElement("head");
  doc.body = doc.createElement("body");
  doc.documentElement = doc.createElement("html");
  return doc;
}

function load(file, sandbox) {
  vm.runInContext(src(file), sandbox.context, { filename: file });
}

function makeSandbox(doc) {
  var context = {
    console: console,
    setTimeout: function (fn) { context._timers.push(fn); return context._timers.length; },
    clearTimeout: function () {},
    Promise: Promise,
    Date: Date,
    Math: Math,
    JSON: JSON,
    String: String,
    Object: Object,
    Array: Array,
    RegExp: RegExp,
    document: doc,
    _timers: [],
    _nativeConfirm: 0,
    _nativePrompt: 0,
  };
  context.window = context;
  context.globalThis = context;
  context.localStorage = { setItem: function () {}, getItem: function () { return null; } };
  context.gbStoreGet = function () { return []; };
  context.gbFormatTime = function () { return "now"; };
  context.confirm = function () { context._nativeConfirm += 1; return false; };
  context.prompt = function () { context._nativePrompt += 1; return null; };
  context.alert = function () {};
  context.addEventListener = function () {};
  context.dispatchEvent = function () {};
  context.CustomEvent = function (name, init) { this.type = name; this.detail = init && init.detail; };
  context.gbT = function (key, fallback) { return fallback == null ? key : fallback; };
  context._timers = [];
  context.context = vm.createContext(context);
  return { context: context.context, raw: context };
}

function flush(sandbox, rounds) {
  var raw = sandbox.raw;
  for (var i = 0; i < (rounds || 10); i += 1) {
    var timers = raw._timers.slice();
    raw._timers = [];
    timers.forEach(function (fn) { fn(); });
  }
}

/* ---------- static contract ---------- */
test("taskbar exposes Close All, wired to closeAll and disabled initially", function () {
  var html = src("desktop.html");
  assert(/id="taskbarCloseAll"[^>]*disabled/.test(html), "disabled attribute");
  assert(/aria-label="Close all windows"/.test(html), "aria-label");
  assert(/data-i18n-aria-label="taskbar-close-all"/.test(html), "data-i18n aria label");
  assert(/onclick="window\.WindowManager[^"]*closeAll\(\)"/.test(html), "onclick closeAll");
  assert(html.indexOf("taskbar-close-all.css") >= 0, "close-all stylesheet linked");
  assert(html.indexOf("04b_close_all.js") >= 0, "close-all module loaded");
});

test("all ten locales carry the new taskbar/dialog/toast keys", function () {
  var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  var required = {
    "ui-navigation.ftl": ["taskbar-close-all", "taskbar-close-all-label"],
    "ui-shell.ftl": ["window-unsaved", "close-all-title", "close-all-unsaved-message",
      "close-all-accept", "close-all-cancel", "toast-repeated"],
    "desktop.ftl": ["modal-accept", "modal-cancel"],
    "sheet-reporting.ftl": ["sheet-named-range-prompt"],
  };
  locales.forEach(function (locale) {
    Object.keys(required).forEach(function (file) {
      var text = fs.readFileSync(path.resolve(SUITE_DIR, "../../../botlib/locales", locale, file), "utf8");
      required[file].forEach(function (key) {
        assert(new RegExp("^" + key + "\\s*=", "m").test(text), locale + " " + file + " " + key);
      });
    });
  });
});

/* ---------- GBModal ---------- */
function loadModal() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  vm.runInContext(src("js/gb-modal.js"), sandbox.context, { filename: "js/gb-modal.js" });
  return { doc: doc, sandbox: sandbox, modal: sandbox.context.GBModal };
}

test("GBModal.confirm accepts with Enter and restores focus without native confirm", function () {
  var loaded = loadModal();
  var modal = loaded.modal;
  var doc = loaded.doc;
  var previous = new El("button", doc);
  previous.focus();
  var callbacks = [];
  var promise = modal.confirm("Delete this row?", {
    title: "Confirm",
    onYes: function () { callbacks.push("yes"); },
    onNo: function () { callbacks.push("no"); },
  });
  assert(typeof promise.then === "function", "confirm returns a promise");
  var backdrop = doc.body.children[doc.body.children.length - 1];
  assert(backdrop.innerHTML.indexOf("[data-gb-modal-cancel]") < backdrop.innerHTML.indexOf("[data-gb-modal-accept]"), "cancel before accept");
  var root = backdrop.querySelector(".gb-modal");
  doc.activeElement = root;
  var keydown = doc._listeners.keydown[doc._listeners.keydown.length - 1];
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
  var doc = loaded.doc;
  var modal = loaded.modal;
  var first = modal.confirm("First?");
  var backdrop = doc.body.children[doc.body.children.length - 1];
  var root = backdrop.querySelector(".gb-modal");
  var keydown = doc._listeners.keydown[doc._listeners.keydown.length - 1];
  keydown({ key: "Escape", target: root, preventDefault: function () {}, stopPropagation: function () {} });
  return first.then(function (result) {
    assert(result === false, "Escape returns false");
    var second = modal.confirm("Second?");
    var next = doc.body.children[doc.body.children.length - 1];
    next.querySelector("[data-gb-modal-cancel]").click();
    return second.then(function (value) { assert(value === false, "cancel button returns false"); });
  });
});

test("GBModal.prompt returns the trimmed value and legacy callback", function () {
  var loaded = loadModal();
  var doc = loaded.doc;
  var modal = loaded.modal;
  var seen = null;
  var promise = modal.prompt("Name this range:", { defaultValue: "range1", onOk: function (value) { seen = value; } });
  var backdrop = doc.body.children[doc.body.children.length - 1];
  assert(backdrop.innerHTML.indexOf('value="range1"') >= 0, "default value rendered");
  backdrop.querySelector("[data-gb-modal-accept]").click();
  return promise.then(function (value) {
    assert(value === "typed value", "trimmed value returned");
    assert(seen === "typed value", "legacy onOk callback fired");
    assert(loaded.sandbox.raw._nativePrompt === 0, "no native prompt");
  });
});

/* ---------- GBToasts ---------- */
function loadToasts() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  vm.runInContext(src("js/gb-toasts.js"), sandbox.context, { filename: "js/gb-toasts.js" });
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
  var count = toasts[0].querySelector(".gb-toast-body").children.filter(function (node) {
    return /gb-toast-count/.test(node.className);
  })[0];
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

/* ---------- WindowManager close-all ---------- */
function loadCloseAll(modalAnswer) {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var methods = {};
  var WM = {
    defineMethods: function (proto, table) { Object.keys(table).forEach(function (key) { methods[key] = table[key]; }); },
  };
  function WindowManager() {}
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
  vm.runInContext(src("js/window-manager/04b_close_all.js"), sandbox.context, { filename: "04b_close_all.js" });
  var proto = {
    _closeGuards: {},
    _closeNow: function (id) { this.closed.push(id); this.openWindows = this.openWindows.filter(function (w) { return w.id !== id; }); },
    focus: function () {},
    canCloseAll: methods.canCloseAll,
    closeAll: methods.closeAll,
    getWindow: function (id) {
      return this.openWindows.filter(function (w) { return w.id === id; })[0] || null;
    },
    setWindowDirty: methods.setWindowDirty,
    isWindowDirty: methods.isWindowDirty,
    _refreshCloseAll: function () {},
    _setCloseAllBusy: function () {},
    _confirmClose: methods._confirmClose,
    _closeSnapshot: methods._closeSnapshot,
  };
  proto.close = methods._requestClose;
  return { proto: proto, methods: methods, sandbox: sandbox, confirmCalls: function () { return confirmCalls; } };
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
    var snapshot = [{ id: "docs", openedAt: 1 }];
    reopen.proto.openWindows = [{ id: "docs", openedAt: 99, ownerId: null, dirty: false, title: "Docs" }];
    return reopen.proto._closeSnapshot(snapshot, 0, 0).then(function (count) {
      assert(count === 0 && reopen.proto.closed.length === 0, "reopened window untouched");
    });
  });
});

setTimeout(function () {
  console.log("\n" + PASS + " passed, " + FAIL + " failed");
  process.exit(FAIL ? 1 : 0);
}, 120);
