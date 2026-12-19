//! Embedded shared harness source for the Rust QuickJS UI worker.

pub(super) const SOURCE: &str = r####""use strict";
/*
 * Shared tiny-DOM harness for the #3379 / #3422 / #3423 offline tests.
 * No dependencies: the two test files load it with require().
 */
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var SUITE_DIR = path.resolve(__dirname, "..");
var state = { pass: 0, fail: 0, pending: [] };

function test(name, fn) {
  try {
    var result = fn();
    if (result && typeof result.then === "function") {
      state.pending.push(result.then(function () {
        state.pass += 1;
        console.log("[PASS] " + name);
      }, function (error) {
        state.fail += 1;
        console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
      }));
      return;
    }
    state.pass += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    state.fail += 1;
    console.log("[FAIL] " + name + " :: " + error.message);
  }
}

function assert(condition, message) {
  if (!condition) throw new Error(message || "Assertion failed");
}

function src(rel) {
  return fs.readFileSync(path.join(SUITE_DIR, rel), "utf8");
}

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
  this.classList = {
    add: function (name) { this._owner.className += " " + name; },
    remove: function (name) { this._owner.className = (" " + this._owner.className + " ").replace(" " + name + " ", " ").trim(); },
    toggle: function (name, force) { if (force === false) this.remove(name); else this.add(name); },
    contains: function (name) { return (" " + this._owner.className + " ").indexOf(" " + name + " ") >= 0; },
    _owner: this,
  };
}
Object.defineProperty(El.prototype, "textContent", {
  get: function () { return this._text; },
  set: function (value) {
    this._text = String(value);
    this._textHistory = this._textHistory || [];
    this._textHistory.push(this._text);
    this.children = [];
    this._map = {};
  },
});
Object.defineProperty(El.prototype, "innerHTML", {
  get: function () { return this._html; },
  set: function (value) {
    this._html = String(value);
    this._map = {};
    if (this._html.indexOf("data-gb-modal-accept") >= 0) {
      var root = new El("div", this.ownerDocument);
      this._map[".gb-modal"] = root;
      var accept = new El("button", this.ownerDocument);
      this._map["[data-gb-modal-accept]"] = accept;
      root._map["[data-gb-modal-accept]"] = accept;
      root._focusables = [];
      if (this._html.indexOf("data-gb-modal-cancel") >= 0) {
        var cancel = new El("button", this.ownerDocument);
        this._map["[data-gb-modal-cancel]"] = cancel;
        root._map["[data-gb-modal-cancel]"] = cancel;
        root._focusables.push(cancel);
      }
      if (this._html.indexOf("data-gb-modal-input") >= 0) {
        var input = new El("input", this.ownerDocument);
        input.value = "typed value";
        this._map["[data-gb-modal-input]"] = input;
        root._map["[data-gb-modal-input]"] = input;
        root._focusables.push(input);
      }
      root._focusables.push(accept);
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
  if (this.disabled) return;
  var event = { target: this, preventDefault: function () {}, stopPropagation: function () {} };
  (this._listeners.click || []).forEach(function (handler) { handler(event); });
};
El.prototype.focus = function () {
  if (this.ownerDocument) this.ownerDocument.activeElement = this;
  this._focused = true;
};
El.prototype.select = function () { this._selected = true; };
El.prototype.contains = function (el) {
  if (el === this) return true;
  return this.children.some(function (child) { return child.contains && child.contains(el); });
};
El.prototype.closest = function () { return null; };
El.prototype.matches = function () { return true; };
El.prototype.querySelector = function (selector) {
  if (this._map[selector]) return this._map[selector];
  var found = null;
  this.children.forEach(function (child) {
    if (found) return;
    if (selector.charAt(0) === "." && (" " + child.className + " ").indexOf(" " + selector.slice(1) + " ") >= 0) found = child;
    else if (child.querySelector) found = child.querySelector(selector);
  });
  return found;
};
El.prototype.querySelectorAll = function (selector) {
  if (this._focusables && /button|input|tabindex/.test(String(selector))) {
    return this._focusables.filter(function (el) { return !el.disabled; });
  }
  return [];
};

function makeDocument() {
  var doc = {
    _ids: {},
    _listeners: {},
    activeElement: null,
    readyState: "complete",
    head: null,
    body: null,
  };
  doc.createElement = function (tag) { return new El(tag, doc); };
  doc.getElementById = function (id) { return doc._ids[id] || null; };
  doc.contains = function (el) { return !!el; };
  doc.dispatchEvent = function () {};
  doc.addEventListener = function (type, handler) {
    doc._listeners[type] = doc._listeners[type] || [];
    doc._listeners[type].push(handler);
  };
  doc.removeEventListener = function (type, handler) {
    var list = doc._listeners[type] || [];
    var index = list.indexOf(handler);
    if (index >= 0) list.splice(index, 1);
  };
  doc.querySelectorAll = function (selector) {
    if (selector === ".gb-toast") {
      return doc.body.children.filter(function (el) { return /(^| )gb-toast( |$)/.test(el.className); });
    }
    return [];
  };
  doc.head = doc.createElement("head");
  doc.body = doc.createElement("body");
  doc.documentElement = doc.createElement("html");
  return doc;
}

function makeSandbox(doc) {
  var context = {
    console: console,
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
    setTimeout: function (fn) { context._timers.push(fn); return context._timers.length; },
    clearTimeout: function () {},
    setInterval: function (fn) { context._timers.push(fn); return context._timers.length; },
    clearInterval: function () {},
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
  context.gbT = function (key, fallback, params) {
    var text = fallback == null ? key : String(fallback);
    if (params) Object.keys(params).forEach(function (name) { text = text.split("{" + name + "}").join(String(params[name])); });
    return text;
  };
  var vmContext = vm.createContext(context);
  return { context: vmContext, raw: context };
}

function load(file, sandbox) {
  vm.runInContext(src(file), sandbox.context, { filename: file });
}

function flush(sandbox, rounds) {
  var raw = sandbox.raw;
  for (var i = 0; i < (rounds || 10); i += 1) {
    var timers = raw._timers.slice();
    raw._timers = [];
    timers.forEach(function (fn) { fn(); });
  }
}

function finish() {
  Promise.all(state.pending).then(function () {
    console.log("\n" + state.pass + " passed, " + state.fail + " failed");
    process.exit(state.fail ? 1 : 0);
  });
}

module.exports = {
  test: test,
  assert: assert,
  src: src,
  makeDocument: makeDocument,
  makeSandbox: makeSandbox,
  load: load,
  flush: flush,
  finish: finish,
};
"####;
