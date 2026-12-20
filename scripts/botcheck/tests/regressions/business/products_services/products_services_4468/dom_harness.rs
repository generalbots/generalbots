pub const DOM_HARNESS: &str = r####"
var __elements = {};
var __storage = {};
var __listeners = {};
var sessionStorage = {
  getItem: function (key) {
    return Object.prototype.hasOwnProperty.call(__storage, key) ? __storage[key] : null;
  },
  setItem: function (key, value) { __storage[key] = String(value); },
  removeItem: function (key) { delete __storage[key]; }
};
var localStorage = sessionStorage;
var currentProjectId = null;
var currentProject = "";
var vibeBotId = "default";
var vibeBotName = "default";
globalThis.setInterval = function () { return 1; };
globalThis.clearInterval = function () {};
globalThis.setTimeout = function () { return 1; };
globalThis.clearTimeout = function () {};
function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; }
function __esc(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}
function FakeClassList(el) { this.el = el; this._set = {}; }
FakeClassList.prototype.add = function (name) { this._set[name] = true; };
FakeClassList.prototype.remove = function (name) { delete this._set[name]; };
FakeClassList.prototype.toggle = function (name, force) {
  var on = force === undefined ? !this._set[name] : !!force;
  if (on) this._set[name] = true; else delete this._set[name];
  return on;
};
FakeClassList.prototype.contains = function (name) { return !!this._set[name]; };
function FakeElement(tag, id) {
  this.tagName = String(tag || "div").toUpperCase();
  this.id = id || "";
  this.dataset = {};
  this.style = {};
  this.classList = new FakeClassList(this);
  this.children = [];
  this.attributes = {};
  this._listeners = {};
  this._innerHTML = "";
  this._text = "";
  this.className = "";
  this.scrollHeight = 0;
  this.scrollTop = 0;
  this.clientHeight = 0;
  this.isConnected = true;
  this.hidden = false;
  this.disabled = false;
  this.title = "";
  this.value = "";
  this.options = [];
}
Object.defineProperty(FakeElement.prototype, "innerHTML", {
  get: function () { return this._innerHTML; },
  set: function (value) { this._innerHTML = String(value); this.children = []; this.scrollTop = 0; }
});
Object.defineProperty(FakeElement.prototype, "textContent", {
  get: function () { return this._text; },
  set: function (value) { this._text = String(value == null ? "" : value); this._innerHTML = __esc(this._text); }
});
FakeElement.prototype.setAttribute = function (key, value) { this.attributes[key] = String(value); };
FakeElement.prototype.getAttribute = function (key) {
  return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
};
FakeElement.prototype.removeAttribute = function (key) { delete this.attributes[key]; };
FakeElement.prototype.hasAttribute = function (key) {
  return Object.prototype.hasOwnProperty.call(this.attributes, key);
};
FakeElement.prototype.appendChild = function (child) { this.children.push(child); return child; };
FakeElement.prototype.remove = function () {};
FakeElement.prototype.focus = function () {};
FakeElement.prototype.closest = function () { return null; };
FakeElement.prototype.addEventListener = function (type, handler) {
  if (!this._listeners[type]) this._listeners[type] = [];
  this._listeners[type].push(handler);
};
FakeElement.prototype.removeEventListener = function (type, handler) {
  var list = this._listeners[type] || [];
  var index = list.indexOf(handler);
  if (index >= 0) list.splice(index, 1);
};
FakeElement.prototype.querySelector = function (selector) {
  if (typeof selector === "string" && selector.charAt(0) === "#") {
    return document.getElementById(selector.substring(1));
  }
  return null;
};
FakeElement.prototype.querySelectorAll = function () { return []; };
var document = {
  body: new FakeElement("body"),
  head: new FakeElement("head"),
  documentElement: new FakeElement("html"),
  getElementById: function (id) {
    if (!__elements[id]) __elements[id] = new FakeElement("div", id);
    return __elements[id];
  },
  createElement: function (tag) { return new FakeElement(tag); },
  addEventListener: function (type, handler) {
    if (!__listeners[type]) __listeners[type] = [];
    __listeners[type].push(handler);
  },
  removeEventListener: function (type, handler) {
    var list = __listeners[type] || [];
    var index = list.indexOf(handler);
    if (index >= 0) list.splice(index, 1);
  },
  dispatchEvent: function (event) {
    var list = __listeners[event && event.type] || [];
    for (var i = 0; i < list.length; i++) list[i](event);
    return true;
  },
  querySelector: function (selector) {
    if (typeof selector === "string" && selector.charAt(0) === "#") {
      return this.getElementById(selector.substring(1));
    }
    return null;
  },
  querySelectorAll: function () { return []; }
};
var window = globalThis;
window.__resetElements = function () {
  Object.keys(__elements).forEach(function (key) { delete __elements[key]; });
};
var console = { error: function () {}, warn: function () {}, log: function () {} };
window.console = console;
window.document = document;
window.location = { origin: "http://localhost:3000", hostname: "localhost", href: "http://localhost:3000/suite/desktop.html" };
window.gbT = function (key, fallback) { return fallback == null ? key : fallback; };
window.gbLogError = function () {};
window.gbFormatTime = function () { return ""; };
window.sessionStorage = sessionStorage;
window.localStorage = localStorage;
window.GBStatus = {
  last: null,
  sets: [],
  set: function (id, payload) { this.last = payload; this.sets.push(payload); }
};
window.GBOpen = { popup: function () { return null; }, external: function () { return null; } };
window.GBIcons = { html: function () { return ""; } };
window.VibeShell = {
  projectId: function () { return currentProjectId ? String(currentProjectId) : null; },
  projectName: function () { return currentProject ? String(currentProject) : "vibe"; }
};
window.__currentProject = function (id, name) {
  currentProjectId = id || null;
  currentProject = name || "";
  window.currentProjectId = currentProjectId;
  window.currentProject = currentProject;
};
void 0;
"####;
