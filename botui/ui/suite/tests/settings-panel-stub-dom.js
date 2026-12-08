"use strict";
/* Minimal nested-DOM stub for the Settings panel tests (#3260).
   Only the selectors the shipped panels use: tag, [attr], [attr="value"],
   .class and #id, scoped with querySelector[All]. Nothing renders. */

function decode(text) {
  return String(text == null ? "" : text)
    .replace(/&lt;/g, "<").replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");
}

function attrMap(text) {
  var out = {};
  var re = /([a-zA-Z_:][-a-zA-Z0-9_:.]*)(?:="([^"]*)")?/g;
  var m;
  while ((m = re.exec(String(text || "")))) out[m[1].toLowerCase()] = m[2] == null ? "" : decode(m[2]);
  return out;
}

function matches(node, selector) {
  var sel = String(selector || "").trim();
  var m = /^([a-zA-Z][a-zA-Z0-9-]*)?((?:\.[a-zA-Z0-9_-]+|#[a-zA-Z0-9_-]+|\[[^\]]+\])*)$/.exec(sel);
  if (!m) return false;
  if (m[1] && node.tagName !== m[1].toUpperCase()) return false;
  var re = /(?:\.([a-zA-Z0-9_-]+)|#([a-zA-Z0-9_-]+)|\[([a-zA-Z0-9_:.-]+)(?:="([^"]*)")?\])/g;
  var part;
  while ((part = re.exec(m[2] || ""))) {
    if (part[1] && (" " + node.className + " ").indexOf(" " + part[1] + " ") < 0) return false;
    if (part[2] && node.id !== part[2]) return false;
    if (part[3]) {
      var have = node.getAttribute(part[3]);
      if (part[4] === undefined ? have == null : String(have) !== part[4]) return false;
    }
  }
  return true;
}

function descendants(node) {
  var out = [];
  (function walk(n) {
    n.children.forEach(function (child) { out.push(child); walk(child); });
  })(node);
  return out;
}

var VOID = { input: 1, br: 1, img: 1, hr: 1, meta: 1, link: 1 };

function element(tag, attrs) {
  var a = attrs || {};
  var el = {
    tagName: String(tag || "div").toUpperCase(),
    attrs: a,
    children: [],
    parentNode: null,
    handlers: {},
    style: {},
    dataset: {},
    id: a.id || "",
    className: a["class"] || "",
    text_: "",
    checked: Object.prototype.hasOwnProperty.call(a, "checked"),
    disabled: Object.prototype.hasOwnProperty.call(a, "disabled"),
    hidden: Object.prototype.hasOwnProperty.call(a, "hidden"),
    value: Object.prototype.hasOwnProperty.call(a, "value") ? a.value : "",
    appendChild: function (child) { child.parentNode = this; this.children.push(child); return child; },
    appendText: function (text) { this.text_ += text; },
    setAttribute: function (key, value) { this.attrs[key] = String(value); },
    getAttribute: function (key) {
      return Object.prototype.hasOwnProperty.call(this.attrs, key) ? this.attrs[key] : null;
    },
    hasAttribute: function (key) { return Object.prototype.hasOwnProperty.call(this.attrs, key); },
    removeAttribute: function (key) { delete this.attrs[key]; },
    addEventListener: function (type, fn) { (this.handlers[type] = this.handlers[type] || []).push(fn); },
    removeEventListener: function () {},
    dispatch: function (type) {
      var self = this;
      (this.handlers[type] || []).forEach(function (fn) {
        fn({ currentTarget: self, target: self, preventDefault: function () {} });
      });
    },
    click: function () { this.dispatch("click"); },
    closest: function (sel) {
      var node = this;
      while (node) { if (matches(node, sel)) return node; node = node.parentNode; }
      return null;
    },
    querySelector: function (sel) { return descendants(this).filter(function (n) { return matches(n, sel); })[0] || null; },
    querySelectorAll: function (sel) { return descendants(this).filter(function (n) { return matches(n, sel); }); },
    contains: function (n) { return descendants(this).indexOf(n) >= 0; },
    focus: function () {}, blur: function () {}
  };
  Object.defineProperty(el, "textContent", {
    get: function () { return this.text_ + this.children.map(function (c) { return c.textContent; }).join(""); },
    set: function (value) {
      this.text_ = String(value == null ? "" : value);
      this.children.forEach(function (c) { c.parentNode = null; });
      this.children = [];
    }
  });
  Object.defineProperty(el, "innerHTML", {
    get: function () { return this.html_ || ""; },
    set: function (value) {
      this.html_ = String(value == null ? "" : value);
      this.children.forEach(function (c) { c.parentNode = null; });
      this.children = [];
      this.text_ = "";
      parseInto(this.html_, this);
    }
  });
  return el;
}

function parseInto(html, parent) {
  var re = /<(\/?)([a-zA-Z][a-zA-Z0-9-]*)((?:"[^"]*"|'[^']*'|[^>"'])*)>/g;
  var m;
  var last = 0;
  var stack = [];
  function top() { return stack.length ? stack[stack.length - 1] : parent; }
  while ((m = re.exec(html))) {
    var chunk = html.slice(last, m.index);
    if (chunk) top().appendText(decode(chunk));
    last = re.lastIndex;
    if (m[1] === "/") {
      for (var i = stack.length - 1; i >= 0; i--) {
        if (stack[i].tagName === m[2].toUpperCase()) { stack.length = i; break; }
      }
      continue;
    }
    var el = element(m[2], attrMap(m[3]));
    top().appendChild(el);
    if (!/\/\s*$/.test(m[3]) && !VOID[m[2].toLowerCase()]) stack.push(el);
  }
  var tail = html.slice(last);
  if (tail) top().appendText(decode(tail));
}

function makeDom() {
  var body = element("body", {});
  var document = {
    readyState: "complete",
    body: body,
    documentElement: element("html", {}),
    getElementById: function (id) {
      return descendants(body).filter(function (n) { return n.id === id; })[0] || null;
    },
    querySelector: function (sel) {
      return descendants(body).filter(function (n) { return matches(n, sel); })[0] || null;
    },
    querySelectorAll: function (sel) {
      return descendants(body).filter(function (n) { return matches(n, sel); });
    },
    createElement: function (tag) { return element(tag, {}); },
    addEventListener: function () {}, removeEventListener: function () {}
  };
  return { document: document, body: body, element: element };
}

function flush() {
  return new Promise(function (resolve) {
    var left = 8;
    (function tick() { if (left-- <= 0) return resolve(); setImmediate(tick); })();
  });
}

module.exports = { makeDom: makeDom, element: element, flush: flush, matches: matches };
