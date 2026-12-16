#!/usr/bin/env node
"use strict";

/*
 * #3673 — two app windows render in one document, so a tab click or a modal
 * dismissal must stay inside the window that owns the element. The test builds
 * two app roots, loads the shipped fraud.js once per root (exactly what the
 * window manager does) and proves that a click in root B does not change root A.
 *
 * Run: node botui/ui/suite/tests/issue_3673_multi_window_isolation.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const SOURCE = fs.readFileSync(path.join(SUITE, "fraud/fraud.js"), "utf8");

/* ── Minimal DOM: simple selectors, one shared document ───────────────────── */

function collect(node, out) {
  out.push(node);
  node.childNodes.forEach((child) => collect(child, out));
  return out;
}

function parseSelector(selector) {
  return String(selector).split(",").map((part) => {
    const tokens = [];
    const text = part.trim();
    const head = text.match(/^([a-zA-Z][\w-]*)?/);
    if (head && head[1]) tokens.push({ tag: head[1].toUpperCase() });
    const rest = text.slice(head && head[1] ? head[1].length : 0);
    const re = /#([\w-]+)|\.([\w-]+)|\[([\w-]+)(?:([\^$*]?=)"([^"]*)")?\]/g;
    let match;
    while ((match = re.exec(rest))) {
      if (match[1]) tokens.push({ id: match[1] });
      else if (match[2]) tokens.push({ cls: match[2] });
      else {
        tokens.push({
          attr: match[3],
          op: match[4] || "",
          value: match[5] === undefined ? null : match[5],
        });
      }
    }
    return tokens;
  });
}

function matchesTokens(node, tokens) {
  return tokens.every((token) => {
    if (token.tag) return node.tagName === token.tag;
    if (token.id) return node.id === token.id;
    if (token.cls) return node.classList.contains(token.cls);
    if (token.attr) {
      const value = node.getAttribute(token.attr);
      if (value === null) return false;
      if (token.op === "" && token.value === null) return true;
      if (token.op === "=") return value === token.value;
      if (token.op === "^=") return value.indexOf(token.value) === 0;
      return false;
    }
    return false;
  });
}

function matches(node, selector) {
  return parseSelector(selector).some((tokens) => matchesTokens(node, tokens));
}

function descendants(root) {
  const all = [];
  root.childNodes.forEach((child) => collect(child, all));
  return all;
}

class FakeNode {
  constructor(tag) {
    this.tagName = String(tag || "div").toUpperCase();
    this.childNodes = [];
    this.parentNode = null;
    this.attributes = Object.create(null);
    this.dataset = {};
    this.id = "";
    this.style = {};
    this.textContent = "";
    this.innerHTML = "";
    this._classes = new Set();
    this._listeners = Object.create(null);
    const node = this;
    this.classList = {
      add(...names) { names.forEach((name) => node._classes.add(name)); },
      remove(...names) { names.forEach((name) => node._classes.delete(name)); },
      contains(name) { return node._classes.has(name); },
      toggle(name, force) {
        const on = force === undefined ? !node._classes.has(name) : !!force;
        if (on) node._classes.add(name);
        else node._classes.delete(name);
      },
    };
  }

  set className(value) {
    this._classes = new Set(String(value).split(/\s+/).filter(Boolean));
  }

  get className() {
    return Array.from(this._classes).join(" ");
  }

  appendChild(child) {
    child.parentNode = this;
    this.childNodes.push(child);
    return child;
  }

  setAttribute(name, value) {
    const text = String(value);
    this.attributes[name] = text;
    if (name === "id") this.id = text;
    if (name.indexOf("data-") === 0) {
      const key = name.slice(5).replace(/-([a-z])/g, (_, ch) => ch.toUpperCase());
      this.dataset[key] = text;
    }
  }

  getAttribute(name) {
    return Object.prototype.hasOwnProperty.call(this.attributes, name)
      ? this.attributes[name]
      : null;
  }

  hasAttribute(name) {
    return Object.prototype.hasOwnProperty.call(this.attributes, name);
  }

  addEventListener(type, fn) {
    if (!this._listeners[type]) this._listeners[type] = [];
    this._listeners[type].push(fn);
  }

  click() {
    const event = { target: this, currentTarget: this, preventDefault() {} };
    (this._listeners.click || []).slice().forEach((fn) => fn.call(this, event));
  }

  closest(selector) {
    let node = this;
    while (node) {
      if (node !== this.document && matches(node, selector)) return node;
      node = node.parentNode;
    }
    return null;
  }

  querySelectorAll(selector) {
    return descendants(this).filter((node) => matches(node, selector));
  }

  querySelector(selector) {
    const found = this.querySelectorAll(selector);
    return found.length ? found[0] : null;
  }
}

function makeDocument() {
  const doc = {
    currentScript: null,
    activeElement: null,
    body: null,
    documentElement: null,
    _stubs: Object.create(null),
    createElement(tag) {
      const el = new FakeNode(tag);
      el.document = doc;
      return el;
    },
    getElementById(id) {
      const found = descendants(doc.body).find((node) => node.id === id);
      if (found) return found;
      if (!doc._stubs[id]) {
        const stub = doc.createElement("div");
        stub.document = doc;
        doc._stubs[id] = stub;
      }
      return doc._stubs[id];
    },
    querySelectorAll(selector) {
      return descendants(doc.body).filter((node) => matches(node, selector));
    },
    querySelector(selector) {
      const found = doc.querySelectorAll(selector);
      return found.length ? found[0] : null;
    },
    addEventListener() {},
  };
  doc.body = doc.createElement("div");
  doc.body.setAttribute("id", "body");
  doc.documentElement = doc.body;
  doc.activeElement = doc.body;
  return doc;
}

function button(doc, className, attrs) {
  const el = doc.createElement("button");
  el.className = className;
  Object.keys(attrs || {}).forEach((name) => el.setAttribute(name, attrs[name]));
  return el;
}

function createFraudRoot(doc, appId) {
  const root = doc.createElement("div");
  root.className = "gb-app";
  root.setAttribute("data-app-id", appId);
  root.setAttribute("id", "window-body-" + appId);

  const tabs = doc.createElement("div");
  const transactionsTab = button(doc, "tab active", { "data-tab": "transactions" });
  const rulesTab = button(doc, "tab", { "data-tab": "rules" });
  tabs.appendChild(transactionsTab);
  tabs.appendChild(rulesTab);
  root.appendChild(tabs);

  const transactionsPanel = doc.createElement("div");
  transactionsPanel.className = "tab-panel active";
  transactionsPanel.setAttribute("id", "panel-transactions");
  root.appendChild(transactionsPanel);

  const rulesPanel = doc.createElement("div");
  rulesPanel.className = "tab-panel";
  rulesPanel.setAttribute("id", "panel-rules");
  root.appendChild(rulesPanel);

  const modal = doc.createElement("div");
  modal.className = "modal-overlay";
  modal.setAttribute("id", "ruleModal");
  const close = button(doc, "btn", { "data-close": "ruleModal" });
  modal.appendChild(close);
  root.appendChild(modal);

  const script = doc.createElement("script");
  root.appendChild(script);

  doc.body.appendChild(root);
  return {
    root,
    transactionsTab,
    rulesTab,
    transactionsPanel,
    rulesPanel,
    modal,
    close,
    script,
  };
}

/* ── Shared VM sandbox ────────────────────────────────────────────────────── */

const doc = makeDocument();
const sandbox = {
  document: doc,
  window: null,
  console: { log: console.log, warn() {}, error() {} },
  setTimeout,
  clearTimeout,
  Promise,
  Date,
  JSON,
  Math,
  String,
  Number,
  Array,
  Object,
  fetch: () =>
    Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve([]) }),
  escapeHtml: (value) => String(value == null ? "" : value),
  gbFormatCurrency: (value) => String(value),
  gbFormatDateTime: (value) => String(value),
  gbFormatDate: (value) => String(value),
};
sandbox.window = sandbox;
sandbox.globalThis = sandbox;
const context = vm.createContext(sandbox);

function loadFraud(node) {
  doc.currentScript = node.script;
  vm.runInContext(SOURCE, context, { filename: "fraud/fraud.js" });
}

/* ── Scenario: two windows of the same app ────────────────────────────────── */

const windowA = createFraudRoot(doc, "fraud-a");
const windowB = createFraudRoot(doc, "fraud-b");
loadFraud(windowA);
loadFraud(windowB);

assert(windowA.transactionsTab.classList.contains("active"), "window A starts on transactions");
assert(windowB.transactionsTab.classList.contains("active"), "window B starts on transactions");

windowB.rulesTab.click();

assert(windowB.rulesTab.classList.contains("active"), "B rule tab became active");
assert(!windowB.transactionsTab.classList.contains("active"), "B transactions tab deactivated");
assert(windowB.rulesPanel.classList.contains("active"), "B rules panel shown");
assert(!windowB.transactionsPanel.classList.contains("active"), "B transactions panel hidden");
console.log("PASS tab click switches only the clicked window (B)");

assert(windowA.transactionsTab.classList.contains("active"), "A transactions tab stayed active");
assert(!windowA.rulesTab.classList.contains("active"), "A rule tab was not activated");
assert(windowA.transactionsPanel.classList.contains("active"), "A transactions panel stayed shown");
assert(!windowA.rulesPanel.classList.contains("active"), "A rules panel was not shown");
console.log("PASS tab click left the other window (A) untouched");

windowA.modal.classList.add("active");
windowB.modal.classList.add("active");
windowB.close.click();

assert(!windowB.modal.classList.contains("active"), "B modal dismissed by its own close button");
assert(windowA.modal.classList.contains("active"), "A modal stayed open after B was dismissed");
console.log("PASS modal dismissal closed only the clicked window's modal");

console.log("PASS #3673 multi-window isolation (9 assertions)");
