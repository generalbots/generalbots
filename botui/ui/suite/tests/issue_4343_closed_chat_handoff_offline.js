"use strict";
/* #4343 — when Chat was closed, reloading its window (new DOM + async auth)
 * must not receive the Ask-about-this-change draft before its composer/session
 * are ready, and the reopened Chat must keep the reviewed project/branch/file.
 * Run: node botui/ui/suite/tests/issue_4343_closed_chat_handoff_offline.js */
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var assert = require("assert");

var ROOT = process.env.GB_SRC_ROOT || path.resolve(__dirname, "../../../..");
var askSource = fs.readFileSync(path.join(ROOT, "botui/ui/suite/chat/chat-ask-about.js"), "utf8");
var entitySource = fs.readFileSync(path.join(ROOT, "botui/ui/suite/js/entity-chat.js"), "utf8");
var passed = 0;
function check(cond, message) { if (!cond) throw new Error(message); passed += 1; }

function makeDoc() {
  var doc = { _ids: {}, _listeners: {}, readyState: "complete", activeElement: null };
  function El(tag) {
    this.tagName = String(tag || "div").toUpperCase();
    this.className = "";
    this.dataset = {};
    this.children = [];
    this.parentNode = null;
    this.value = "";
    this.hidden = false;
    this.textContent = "";
    this._html = "";
    this._attrs = {};
    this._listeners = {};
    this._q = {};
    this.isConnected = true;
    this.classList = { add: function () {}, remove: function () {}, toggle: function () {}, contains: function () { return false; } };
  }
  Object.defineProperty(El.prototype, "id", {
    get: function () { return this._id || ""; },
    set: function (value) { this._id = String(value); doc._ids[this._id] = this; }
  });
  Object.defineProperty(El.prototype, "innerHTML", {
    get: function () { return this._html; },
    set: function (value) { this._html = String(value); }
  });
  El.prototype.setAttribute = function (name, value) {
    this._attrs[name] = String(value);
    if (name === "id") this.id = value;
  };
  El.prototype.getAttribute = function (name) {
    return Object.prototype.hasOwnProperty.call(this._attrs, name) ? this._attrs[name] : null;
  };
  El.prototype.addEventListener = function (type, fn) {
    this._listeners[type] = this._listeners[type] || [];
    this._listeners[type].push(fn);
  };
  El.prototype.removeEventListener = function () {};
  El.prototype.dispatchEvent = function () {};
  El.prototype.click = function () { (this._listeners.click || []).forEach(function (fn) { fn({ target: this, preventDefault: function () {} }); }); };
  El.prototype.focus = function () { doc.activeElement = this; };
  El.prototype.appendChild = function (child) {
    child.parentNode = this;
    this.children.push(child);
    if (child.id) doc._ids[child.id] = child;
    return child;
  };
  El.prototype.insertBefore = function (child, ref) {
    child.parentNode = this;
    this.children.push(child);
    if (child.id) doc._ids[child.id] = child;
    return child;
  };
  El.prototype.remove = function () { this.isConnected = false; };
  El.prototype.contains = function (node) { return node === this || this.children.indexOf(node) !== -1; };
  El.prototype.closest = function () { return null; };
  El.prototype.querySelector = function (selector) {
    if (!this._q[selector]) this._q[selector] = new El("div");
    return this._q[selector];
  };
  El.prototype.querySelectorAll = function () { return []; };
  doc.createElement = function (tag) { return new El(tag); };
  doc.getElementById = function (id) { return doc._ids[id] || null; };
  doc.querySelector = function (selector) {
    if (selector === "#window-body-chat #messageInput") return doc.getElementById("messageInput");
    if (selector === "#chat-app footer") return null;
    return null;
  };
  doc.addEventListener = function (type, fn) {
    doc._listeners[type] = doc._listeners[type] || [];
    doc._listeners[type].push(fn);
  };
  doc.removeEventListener = function () {};
  doc.dispatchEvent = function () {};
  doc.body = new El("body");
  doc.head = new El("head");
  doc.documentElement = new El("html");
  return { doc: doc, El: El };
}

function buildChatDom(dom) {
  var doc = dom.doc, El = dom.El;
  var root = new El("div"); root.id = "window-body-chat";
  var app = new El("div"); app.id = "chat-app";
  var form = new El("form"); form.id = "chatForm";
  var input = new El("textarea"); input.id = "messageInput";
  root.appendChild(app); app.appendChild(form); form.appendChild(input);
  doc.activeElement = input;
  return { root: root, app: app, form: form, input: input };
}

// Part A: actual chat-ask-about module exposes readiness and accepts a handoff
// only after both composer boot and session markers exist.
(function () {
  var dom = makeDoc();
  var chat = buildChatDom(dom);
  var timers = [];
  var win = {
    console: console, JSON: JSON, Object: Object, String: String, Date: Date, Math: Math, RegExp: RegExp,
    document: dom.doc,
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    setTimeout: function (fn) { timers.push(fn); return timers.length; },
    clearTimeout: function () {},
    setInterval: function () { return 1; },
    clearInterval: function () {},
    addEventListener: function () {},
    location: { search: "", href: "https://example.test/suite/desktop.html" },
    gbT: function (key, fallback) { return fallback == null ? key : String(fallback); },
    Event: function (name) { this.type = name; }
  };
  win.window = win; win.globalThis = win;
  vm.createContext(win);
  vm.runInContext(askSource, win, { filename: "chat-ask-about.js" });
  var api = win.GBChatAskAbout;
  check(api && typeof api.isReady === "function" && typeof api.acceptHandoff === "function",
    "chat-ask-about exposes isReady/acceptHandoff for stale-window gating");
  check(api.isReady() === false, "not ready before the verified Chat session marker");
  check(api.acceptHandoff({ context: "Project: Alpha (alpha) · Branch: main · File: index.html", question: "Explain" }) === false,
    "handoff refused before session marker");
  chat.root.dataset.gbChatSessionReady = "1";
  check(api.isReady() === true, "ready after session marker with booted composer");
  var accepted = api.acceptHandoff({
    context: "Project: Alpha (alpha) · Branch: main · File: index.html",
    question: "Explain the selected change",
    entity: { projectId: "alpha", projectName: "Alpha", branch: "main", file: "index.html" }
  });
  check(accepted === true, "handoff accepted once Chat is ready");
  var snap = api.review();
  check(snap && snap.projectId === "alpha" && snap.branch === "main" && snap.file === "index.html",
    "review keeps project/branch/file after accept");
  check(String(chat.input.value).indexOf("Explain the selected change") !== -1,
    "question seeded into reopened Chat composer");
  check(chat.root.dataset.gbChatAskReady === "1", "boot marker set on Chat root");
})();

// Part B: entity-chat waits for the reopened Chat window instead of delivering
// into the new DOM before session initialization, which previously let the
// session-change watcher clear the draft.
(function () {
  var dom = makeDoc();
  var chat = buildChatDom(dom);
  var timers = [];
  var delivered = [];
  var opened = [];
  var dispatched = [];
  var doc = dom.doc;
  var win = {
    console: console, JSON: JSON, Object: Object, String: String, Date: Date, Math: Math, RegExp: RegExp, Promise: Promise,
    document: doc,
    setTimeout: function (fn) { timers.push(fn); return timers.length; },
    clearTimeout: function () {},
    addEventListener: function () {},
    dispatchEvent: function (ev) { dispatched.push(ev); },
    CustomEvent: function (name, init) { this.type = name; this.detail = init && init.detail; },
    gbT: function (key, fallback, params) {
      var text = fallback == null ? key : String(fallback);
      Object.keys(params || {}).forEach(function (k) { text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + k + "\\s*\\}", "g"), String(params[k])); });
      return text;
    },
    WindowManager: {
      openWindows: [],
      openDeepLink: function (id) { opened.push(id); },
      focus: function () {},
      toggleMinimize: function () {}
    },
    GBChatAskAbout: {
      ready: false,
      payload: null,
      isReady: function () { return this.ready; },
      acceptHandoff: function (payload) { this.payload = payload; return this.ready; }
    },
    GBToasts: { show: function () {} },
    APPS_REGISTRY: []
  };
  win.window = win; win.globalThis = win;
  vm.createContext(win);
  vm.runInContext(entitySource, win, { filename: "entity-chat.js" });
  // The partial creates #messageInput before the deferred chip script arrives.
  var about = win.GBChatAskAbout;
  delete win.GBChatAskAbout;
  var result = win.GBEntityChat.handoff(
    "vibe:change",
    "Project: Alpha (alpha) · Branch: main · File: index.html",
    "Explain the selected change",
    {
      entity: { type: "app", id: "vibe", name: "index.html", projectId: "alpha", projectName: "Alpha", branch: "main", file: "index.html" },
      onDelivered: function (payload) { delivered.push(payload); }
    }
  );
  check(result && result.ok === true, "handoff returns pending delivery handle");
  check(delivered.length === 0, "no delivery before reopened Chat session is ready");
  win.GBChatAskAbout = about;
  timers.splice(0).forEach(function (fn) { fn(); });
  check(win.GBChatAskAbout.payload === null, "acceptHandoff not called while Chat not ready");
  check(dispatched.length === 0, "no stale gb:entity-chat-handoff event before ready");
  win.GBChatAskAbout.ready = true;
  check(timers.length > 0, "wait loop scheduled while Chat initializes");
  timers.splice(0).forEach(function (fn) { fn(); });
  check(delivered.length === 1, "delivery happens after Chat becomes ready");
  check(win.GBChatAskAbout.payload && win.GBChatAskAbout.payload.context.indexOf("index.html") !== -1,
    "accepted payload retains reviewed file context");
  check(delivered[0].entity && delivered[0].entity.projectId === "alpha" &&
    delivered[0].entity.branch === "main" && delivered[0].entity.file === "index.html",
    "delivered payload retains explicit project/branch/file");
})();

check(entitySource.indexOf("gb:entity-chat-handoff") !== -1,
  "legacy shared handoff event fallback remains present");

console.log("issue 4343 closed-chat handoff readiness: PASS (" + passed + " checks)");
