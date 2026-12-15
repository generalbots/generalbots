"use strict";

/*
 * Minimal DOM used by the #3862 keyboard regression. It models an element
 * tree with a real capture/bubble path so the shipped gb-keyboard.js and the
 * Slides AI dialog module run unmodified. Focus is tracked on the document.
 */

const COMPOUND = /([#.]?[\w-]+)|(\[[^\]]+\])/g;

let activeDoc = null;

function matches(node, compound) {
  const tokens = compound.match(COMPOUND) || [];
  return tokens.every(function (token) {
    if (token[0] === "#") return node.getAttribute("id") === token.slice(1);
    if (token[0] === ".") {
      return String(node.className || "").split(/\s+/).indexOf(token.slice(1)) >= 0;
    }
    if (token[0] === "[") {
      const body = token.slice(1, -1);
      const eq = body.indexOf("=");
      const name = eq < 0 ? body : body.slice(0, eq);
      const raw = eq < 0 ? null : body.slice(eq + 1).trim().replace(/^["']|["']$/g, "");
      const value = node.getAttribute(name);
      return value !== null && (eq < 0 || value === raw);
    }
    return String(node.tagName || "").toUpperCase() === token.toUpperCase();
  });
}

function splitSelector(selector) {
  return String(selector).split(",").map(function (part) { return part.trim(); });
}

function descendants(node, out) {
  (node.children || []).forEach(function (child) {
    out.push(child);
    descendants(child, out);
  });
  return out;
}

function queryAll(root, selector) {
  const wanted = splitSelector(selector);
  return descendants(root, []).filter(function (node) {
    return wanted.some(function (compound) { return matches(node, compound); });
  });
}

function El(tag) {
  const node = {
    nodeType: 1,
    tagName: String(tag || "").toUpperCase(),
    attrs: {},
    children: [],
    parentNode: null,
    className: "",
    style: {},
    hidden: false,
    disabled: false,
    value: "",
    _listeners: { capture: {}, bubble: {} },
    getAttribute: function (name) {
      return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null;
    },
    setAttribute: function (name, value) { node.attrs[name] = String(value); },
    removeAttribute: function (name) { delete node.attrs[name]; },
    hasAttribute: function (name) { return node.getAttribute(name) !== null; },
    appendChild: function (child) {
      if (child.parentNode) child.parentNode.removeChild(child);
      node.children.push(child);
      child.parentNode = node;
      return child;
    },
    removeChild: function (child) {
      const at = node.children.indexOf(child);
      if (at >= 0) node.children.splice(at, 1);
      if (child.parentNode === node) child.parentNode = null;
      return child;
    },
    remove: function () { if (node.parentNode) node.parentNode.removeChild(node); },
    contains: function (other) {
      let current = other;
      while (current) {
        if (current === node) return true;
        current = current.parentNode;
      }
      return false;
    },
    closest: function (selector) {
      const compounds = splitSelector(selector);
      let current = node;
      while (current && current.nodeType === 1) {
        if (compounds.some(function (compound) { return matches(current, compound); })) {
          return current;
        }
        current = current.parentNode;
      }
      return null;
    },
    querySelectorAll: function (selector) { return queryAll(node, selector); },
    querySelector: function (selector) { return queryAll(node, selector)[0] || null; },
    focus: function () { if (activeDoc) activeDoc.activeElement = node; },
    addEventListener: function (type, fn, capture) {
      const bucket = capture ? node._listeners.capture : node._listeners.bubble;
      (bucket[type] = bucket[type] || []).push(fn);
    },
    removeEventListener: function (type, fn, capture) {
      const bucket = capture ? node._listeners.capture : node._listeners.bubble;
      const list = bucket[type] || [];
      const at = list.indexOf(fn);
      if (at >= 0) list.splice(at, 1);
    },
  };
  Object.defineProperty(node, "id", {
    get: function () { return node.getAttribute("id") || ""; },
    set: function (value) { node.setAttribute("id", value); },
  });
  let text = "";
  Object.defineProperty(node, "textContent", {
    get: function () { return text; },
    set: function (value) {
      text = String(value);
      if (text === "") {
        node.children.forEach(function (child) { child.parentNode = null; });
        node.children = [];
      }
    },
  });
  return node;
}

function makeDocument() {
  const body = El("body");
  const doc = {
    nodeType: 9,
    readyState: "complete",
    activeElement: null,
    body: body,
    documentElement: body,
    _listeners: { capture: {}, bubble: {} },
    createElement: function (tag) { return El(tag); },
    getElementById: function (id) { return queryAll(body, "#" + id)[0] || null; },
    querySelectorAll: function (selector) { return queryAll(body, selector); },
    querySelector: function (selector) { return queryAll(body, selector)[0] || null; },
    addEventListener: function (type, fn, capture) {
      const bucket = capture ? doc._listeners.capture : doc._listeners.bubble;
      (bucket[type] = bucket[type] || []).push(fn);
    },
    removeEventListener: function (type, fn, capture) {
      const bucket = capture ? doc._listeners.capture : doc._listeners.bubble;
      const list = bucket[type] || [];
      const at = list.indexOf(fn);
      if (at >= 0) list.splice(at, 1);
    },
  };
  body.parentNode = doc;
  activeDoc = doc;
  return doc;
}

function makeWindow() {
  const win = {
    _listeners: { capture: {}, bubble: {} },
    setTimeout: function (fn, ms) { return setTimeout(fn, ms); },
    clearTimeout: function (id) { clearTimeout(id); },
    addEventListener: function (type, fn, capture) {
      const bucket = capture ? win._listeners.capture : win._listeners.bubble;
      (bucket[type] = bucket[type] || []).push(fn);
    },
    removeEventListener: function (type, fn, capture) {
      const bucket = capture ? win._listeners.capture : win._listeners.bubble;
      const list = bucket[type] || [];
      const at = list.indexOf(fn);
      if (at >= 0) list.splice(at, 1);
    },
  };
  return win;
}

function runListeners(nodes, type, capture, event) {
  nodes.forEach(function (node) {
    if (!node || !node._listeners) return;
    const bucket = node._listeners[capture ? "capture" : "bubble"];
    const list = (bucket[type] || []).slice();
    list.forEach(function (fn) {
      if (event.__immediate) return;
      fn(event);
    });
  });
}

function fire(env, node, type, init) {
  const event = Object.assign({ type: type, target: node, defaultPrevented: false }, init || {});
  event.preventDefault = function () { event.defaultPrevented = true; };
  event.stopPropagation = function () { event.__stopped = true; };
  event.stopImmediatePropagation = function () {
    event.__stopped = true;
    event.__immediate = true;
  };
  const path = [];
  for (let current = node; current; current = current.parentNode) path.push(current);
  const win = env.win;
  const captureChain = [win].concat(path.slice().reverse());
  runListeners(captureChain, type, true, event);
  if (!event.__immediate) runListeners(path, type, false, event);
  if (!event.__immediate) runListeners([win], type, false, event);
  return event;
}

function key(name, extra) {
  return Object.assign({ key: name, keyCode: 0, which: 0, isComposing: false }, extra || {});
}

module.exports = { El, makeDocument, makeWindow, fire, key };
