"use strict";
/* Stub DOM + window sandbox for the chat-sidebar conversation harnesses.

   Not a browser: just enough of the DOM (children, classes, attributes,
   listeners, id/class selectors) and of `window` (timers, window events, a
   scripted `fetch`, `gbT`) to run the shipping sidebar modules in a vm context
   and observe what they render and request. Mirrors `chat-parity-stub-dom.js`:
   the scenarios live in the `webtest-*.js` sibling, the scaffolding here. */
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var ROOT = path.resolve(__dirname, "../../../..");
var DOC_BODY = null;

function matchSel(el, sel) {
  var parts = String(sel || "").trim().match(/[.#]?[A-Za-z0-9_-]+/g) || [];
  if (!parts.length) return false;
  return parts.every(function (tok) {
    if (tok.charAt(0) === "#") return el.id === tok.slice(1);
    if (tok.charAt(0) === ".") return el.classList.contains(tok.slice(1));
    return el.tagName === tok.toUpperCase();
  });
}

function descendants(el, out) {
  out = out || [];
  el.children.forEach(function (child) { out.push(child); descendants(child, out); });
  return out;
}

function createEl(tag) {
  var el = {
    tagName: String(tag || "div").toUpperCase(), id: "", className: "", style: {},
    dataset: {}, value: "", disabled: false, scrollTop: 0, clientHeight: 240,
    scrollHeight: 240, children: [], parentNode: null, _text: "", _html: "",
    _attrs: {}, _listeners: {}
  };
  el.classList = {
    add: function (c) { if (!el.classList.contains(c)) el.className = (el.className + " " + c).trim(); },
    remove: function (c) {
      el.className = el.className.split(/\s+/).filter(function (x) { return x && x !== c; }).join(" ");
    },
    contains: function (c) { return el.className.split(/\s+/).indexOf(c) !== -1; },
    toggle: function (c, on) {
      var has = el.classList.contains(c);
      var want = on === undefined ? !has : !!on;
      if (want && !has) el.classList.add(c);
      if (!want && has) el.classList.remove(c);
      return want;
    }
  };
  el.appendChild = function (child) {
    if (!child) return child;
    child.parentNode = el;
    el.children.push(child);
    return child;
  };
  el.insertBefore = function (child, ref) {
    if (!ref) return el.appendChild(child);
    var at = el.children.indexOf(ref);
    child.parentNode = el;
    if (at === -1) el.children.push(child);
    else el.children.splice(at, 0, child);
    return child;
  };
  el.removeChild = function (child) {
    var at = el.children.indexOf(child);
    if (at !== -1) el.children.splice(at, 1);
    if (child) child.parentNode = null;
    return child;
  };
  el.setAttribute = function (name, value) { el._attrs[name] = String(value); };
  el.getAttribute = function (name) {
    return Object.prototype.hasOwnProperty.call(el._attrs, name) ? el._attrs[name] : null;
  };
  el.hasAttribute = function (name) { return Object.prototype.hasOwnProperty.call(el._attrs, name); };
  el.removeAttribute = function (name) { delete el._attrs[name]; };
  el.addEventListener = function (type, fn) { (el._listeners[type] = el._listeners[type] || []).push(fn); };
  el.removeEventListener = function () {};
  el.dispatchEvent = function (evt) {
    (el._listeners[evt.type] || []).slice().forEach(function (fn) { fn(evt); });
    return true;
  };
  el.querySelectorAll = function (sel) {
    return descendants(el).filter(function (node) { return matchSel(node, sel); });
  };
  el.querySelector = function (sel) { return el.querySelectorAll(sel)[0] || null; };
  el.contains = function (node) { return descendants(el).indexOf(node) !== -1; };
  el.focus = function () {};
  el.blur = function () {};
  el.click = function () {
    el.dispatchEvent({ type: "click", preventDefault: function () {}, stopPropagation: function () {} });
  };
  Object.defineProperties(el, {
    textContent: {
      get: function () {
        return el._text + el.children.map(function (child) { return child.textContent || ""; }).join("");
      },
      set: function (value) {
        el.children.slice().forEach(function (child) { child.parentNode = null; });
        el.children = [];
        el._text = String(value == null ? "" : value);
      }
    },
    innerHTML: {
      get: function () { return el._html; },
      set: function (value) {
        el.children.slice().forEach(function (child) { child.parentNode = null; });
        el.children = [];
        el._html = String(value == null ? "" : value);
      }
    },
    firstElementChild: { get: function () { return el.children[0] || null; } },
    nextSibling: {
      get: function () {
        if (!el.parentNode) return null;
        var at = el.parentNode.children.indexOf(el);
        return at === -1 ? null : el.parentNode.children[at + 1] || null;
      }
    },
    isConnected: {
      get: function () {
        var node = el;
        while (node) { if (node === DOC_BODY) return true; node = node.parentNode; }
        return false;
      }
    }
  });
  return el;
}

function makeDocument() {
  var body = createEl("body");
  DOC_BODY = body;
  return {
    readyState: "complete", body: body, documentElement: createEl("html"),
    createElement: createEl,
    createTextNode: function (text) { return { nodeType: 3, textContent: String(text) }; },
    getElementById: function (id) {
      return descendants(body).filter(function (node) { return node.id === id; })[0] || null;
    },
    querySelector: function (sel) {
      return descendants(body).filter(function (node) { return matchSel(node, sel); })[0] || null;
    },
    querySelectorAll: function (sel) {
      return descendants(body).filter(function (node) { return matchSel(node, sel); });
    },
    addEventListener: function () {}, removeEventListener: function () {},
    dispatchEvent: function () { return true; }
  };
}

/* `fetch` answers from a queue of callbacks; each callback returns a fetch
   response object (`{ok, status, json}`) or throws to reject the request. */
function makeEnv(doc) {
  var requests = [], replyQueue = [], listeners = {}, timers = [], nextTimer = 1;
  function empty() {
    return { ok: true, status: 200, json: function () { return Promise.resolve({ sessions: [] }); } };
  }
  var sandbox = {
    document: doc,
    location: { href: "http://localhost:3000/default", pathname: "/default", search: "", hash: "" },
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    addEventListener: function (type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    removeEventListener: function () {},
    dispatchEvent: function (evt) {
      (listeners[evt.type] || []).slice().forEach(function (fn) { fn(evt); });
      return true;
    },
    CustomEvent: function (type, options) { this.type = type; this.detail = (options || {}).detail; },
    getGBAccessToken: function () { return "harness-token"; },
    GBResolveActiveBot: function () { return "default"; },
    // sidebar-enhance.js provides this before sidebar-history.js loads in the
    // browser; the harness loads them out of order, so stand it up here.
    GBSidebarBase: { byId: function (id) { return doc.getElementById(id); } },
    gbFormatDate: function (date) { return date.toISOString().slice(0, 10); },
    gbT: function (key, fallback, params) {
      return String(fallback == null ? key : fallback).replace(/\{(\w+)\}/g, function (all, name) {
        return params && params[name] !== undefined ? String(params[name]) : all;
      });
    },
    setTimeout: function (fn, ms) {
      var id = nextTimer++;
      timers.push({ id: id, fn: fn, ms: ms || 0 });
      return id;
    },
    clearTimeout: function (id) {
      for (var i = timers.length - 1; i >= 0; i--) if (timers[i].id === id) timers.splice(i, 1);
    },
    fetch: function (url) {
      requests.push(String(url));
      var next = replyQueue.shift();
      if (!next) return Promise.resolve(empty());
      try { return Promise.resolve(next(String(url))); }
      catch (error) { return Promise.reject(error); }
    },
    console: console
  };
  sandbox.window = sandbox;
  sandbox.self = sandbox;
  sandbox.globalThis = sandbox;
  var context = vm.createContext(sandbox);
  return {
    sandbox: sandbox,
    requests: requests,
    reply: function (fn) { replyQueue.push(fn); },
    fire: function (type, detail) {
      sandbox.dispatchEvent(new sandbox.CustomEvent(type, { detail: detail }));
    },
    flush: function () {
      var ran = 0;
      while (timers.length && ran < 50) {
        var timer = timers.shift();
        ran++;
        if (typeof timer.fn === "function") timer.fn();
      }
      return ran;
    },
    load: function (rel) {
      var file = path.join(ROOT, rel);
      vm.runInContext(fs.readFileSync(file, "utf8"), context, { filename: rel });
    }
  };
}

function settle() {
  var chain = Promise.resolve();
  for (var i = 0; i < 12; i++) chain = chain.then(function () {});
  return chain;
}

module.exports = { makeDocument: makeDocument, makeEnv: makeEnv, settle: settle };
