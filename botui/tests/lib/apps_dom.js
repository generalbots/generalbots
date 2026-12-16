"use strict";

/*
 * Small deterministic DOM/storage sandbox shared by the offline app tests.
 * It implements only the surface the suite modules touch: elements, classes,
 * attributes, children, events, storage and microtask flushing. No browser.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..", "..", "ui", "suite");

function matchesSelector(element, selector) {
  const value = String(selector || "").trim();
  if (!value) return false;
  if (value.charAt(0) === "#") return element.id === value.slice(1);
  if (value.charAt(0) === ".") return element.classList.contains(value.slice(1));
  const attr = /^\[([\w-]+)(?:="([^"]*)")?\]$/.exec(value);
  if (attr) {
    const name = attr[1];
    if (!Object.prototype.hasOwnProperty.call(element.attributes, name)) return false;
    return attr[2] === undefined || element.attributes[name] === attr[2];
  }
  return element.tagName === value.toUpperCase();
}

function makeElement(tag) {
  const listeners = {};
  let className = "";
  let html = "";
  const element = {
    tagName: String(tag || "div").toUpperCase(),
    attributes: {},
    children: [],
    listeners,
    textContent: "",
    value: "",
    hidden: false,
    disabled: false,
    focused: false,
    style: {},
    dataset: {},
    classList: {
      add(name) {
        if (!element.classList.contains(name)) className = (className + " " + name).trim();
      },
      remove(name) {
        className = (" " + className + " ").replace(" " + name + " ", " ").trim();
      },
      contains(name) {
        return (" " + className + " ").indexOf(" " + name + " ") !== -1;
      },
      toggle(name, force) {
        const on = force === undefined ? !element.classList.contains(name) : Boolean(force);
        if (on) element.classList.add(name);
        else element.classList.remove(name);
      },
    },
    setAttribute(name, value) {
      element.attributes[name] = String(value);
      if (name === "id") element.id = String(value);
    },
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(element.attributes, name)
        ? element.attributes[name]
        : null;
    },
    removeAttribute(name) {
      delete element.attributes[name];
    },
    appendChild(child) {
      child.parentNode = element;
      element.children.push(child);
      return child;
    },
    removeChild(child) {
      element.children = element.children.filter((node) => node !== child);
      return child;
    },
    addEventListener(type, handler) {
      (listeners[type] = listeners[type] || []).push(handler);
    },
    removeEventListener(type, handler) {
      listeners[type] = (listeners[type] || []).filter((fn) => fn !== handler);
    },
    dispatchEvent(event) {
      const type = event && event.type ? event.type : event;
      (listeners[type] || []).slice().forEach((handler) => handler(event));
      return true;
    },
    click() {
      element.dispatchEvent({
        type: "click",
        target: element,
        currentTarget: element,
        preventDefault() {},
        stopPropagation() {},
      });
    },
    focus() {
      element.focused = true;
    },
    closest() {
      return null;
    },
    querySelector(selector) {
      const matches = element.querySelectorAll(selector);
      return matches.length ? matches[0] : null;
    },
    querySelectorAll(selector) {
      const out = [];
      const visit = (node) => {
        (node.children || []).forEach((child) => {
          if (matchesSelector(child, selector)) out.push(child);
          visit(child);
        });
      };
      visit(element);
      return out;
    },
    setPointerCapture() {},
    getBoundingClientRect() {
      return { top: 0, left: 0, right: 100, bottom: 40, width: 100, height: 40 };
    },
  };
  Object.defineProperty(element, "className", {
    get() { return className; },
    set(value) { className = String(value); },
  });
  Object.defineProperty(element, "innerHTML", {
    get() { return html; },
    set(value) {
      html = String(value);
      if (html === "") element.children = [];
    },
  });
  return element;
}

function makeDocument(options) {
  const opts = options || {};
  const ids = {};
  const listeners = {};
  const body = makeElement("body");
  const documentElement = makeElement("html");
  const document = {
    readyState: opts.readyState || "complete",
    body,
    documentElement,
    hidden: false,
    _listeners: listeners,
    createElement(tag) {
      return makeElement(tag);
    },
    createTextNode(text) {
      return { nodeType: 3, textContent: String(text) };
    },
    getElementById(id) {
      return ids[id] || null;
    },
    register(id, tag) {
      const element = makeElement(tag || "div");
      element.id = id;
      element.setAttribute("id", id);
      ids[id] = element;
      return element;
    },
    querySelector(selector) {
      if (selector && selector.charAt(0) === "#") return ids[selector.slice(1)] || null;
      return null;
    },
    querySelectorAll() {
      return [];
    },
    addEventListener(type, handler) {
      (listeners[type] = listeners[type] || []).push(handler);
    },
    removeEventListener(type, handler) {
      listeners[type] = (listeners[type] || []).filter((fn) => fn !== handler);
    },
    dispatchEvent(event) {
      const type = event && event.type ? event.type : event;
      (listeners[type] || []).slice().forEach((handler) => handler(event));
      return true;
    },
  };
  return document;
}

function memoryStorage(initial) {
  const data = Object.assign({}, initial || {});
  return {
    data,
    getItem(key) {
      return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
    },
    setItem(key, value) {
      data[key] = String(value);
    },
    removeItem(key) {
      delete data[key];
    },
  };
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 16); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

function readSuite(relative) {
  return fs.readFileSync(path.join(SUITE, relative), "utf8");
}

function runIn(context, relative) {
  return vm.runInContext(readSuite(relative), context, { filename: relative });
}

function evaluate(context, expression) {
  return vm.runInContext(expression, context);
}

module.exports = {
  SUITE,
  makeElement,
  makeDocument,
  memoryStorage,
  flush,
  readSuite,
  runIn,
  evaluate,
};
