"use strict";
/* Tiny DOM stub: just enough for the assistant-parity IIFEs to register their
   exports without mounting. `document.readyState` is "loading", so the modules
   that self-mount on load only queue a DOMContentLoaded listener. */
function makeStub() {
  function node(tag) {
    var el = {
      tagName: String(tag || "div").toUpperCase(), className: "", id: "", hidden: false,
      style: {}, dataset: {}, childNodes: [], children: [], parentNode: null,
      classList: {
        add: function () {}, remove: function () {}, contains: function () { return false; },
        toggle: function () {}
      },
      appendChild: function (child) { this.childNodes.push(child); if (child) child.parentNode = this; return child; },
      insertBefore: function (child) { this.childNodes.push(child); if (child) child.parentNode = this; return child; },
      removeChild: function () { return null; },
      remove: function () {},
      setAttribute: function () {}, getAttribute: function () { return null; },
      hasAttribute: function () { return false; }, removeAttribute: function () {},
      addEventListener: function () {}, removeEventListener: function () {},
      querySelector: function () { return null; }, querySelectorAll: function () { return []; },
      closest: function () { return null; }, contains: function () { return false; },
      focus: function () {}, blur: function () {}, click: function () {},
      scrollIntoView: function () {}, getBoundingClientRect: function () {
        return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0 };
      },
      set textContent(value) { this._text = String(value == null ? "" : value); },
      get textContent() { return this._text || ""; },
      set innerHTML(value) { this._html = String(value == null ? "" : value); },
      get innerHTML() { return this._html || ""; }
    };
    return el;
  }

  var documentElement = node("html");
  var body = node("body");
  var head = node("head");
  var document = {
    readyState: "loading",
    documentElement: documentElement,
    body: body,
    head: head,
    createElement: node,
    createTextNode: function (text) { return { textContent: String(text) }; },
    getElementById: function () { return null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    addEventListener: function () {}, removeEventListener: function () {},
    dispatchEvent: function () { return true; },
    createEvent: function () { return { initEvent: function () {} }; }
  };

  var win = {
    document: document,
    location: { href: "http://localhost:3000/chat", hash: "", pathname: "/chat", search: "" },
    navigator: { language: "en", userAgent: "stub" },
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    addEventListener: function () {}, removeEventListener: function () {},
    dispatchEvent: function () { return true; },
    matchMedia: function () { return { matches: false, addEventListener: function () {}, addListener: function () {} }; },
    requestAnimationFrame: function (cb) { return cb; },
    setTimeout: function () { return 0; }, clearTimeout: function () {}, setInterval: function () { return 0; },
    clearInterval: function () {},
    fetch: function () { return Promise.resolve({ ok: false, status: 0, json: function () { return Promise.resolve({}); } }); },
    console: { error: function () {}, warn: function () {}, log: function () {} },
    getComputedStyle: function () { return { getPropertyValue: function () { return ""; } }; },
    MutationObserver: function () { return { observe: function () {}, disconnect: function () {} }; },
    CustomEvent: function (name, options) { this.type = name; this.detail = (options || {}).detail; },
    Intl: Intl,
    Promise: Promise,
    Date: Date,
    JSON: JSON,
    Error: Error
  };
  win.window = win;
  win.self = win;
  win.globalThis = win;
  return win;
}

module.exports = { makeStub: makeStub };
