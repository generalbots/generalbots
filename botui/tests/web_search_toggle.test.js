"use strict";

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULE = path.join(
  __dirname,
  "..",
  "ui",
  "suite",
  "chat",
  "modules",
  "45_web_search_toggle.js",
);

let passed = 0;
let failed = 0;

function assertEqual(actual, expected, label) {
  const a = JSON.stringify(actual);
  const e = JSON.stringify(expected);
  if (a === e) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + "\n  expected: " + e + "\n  actual:   " + a);
  }
}

function makeStorage(initial) {
  const data = Object.assign({}, initial || {});
  return {
    data: data,
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
    },
    setItem: function (key, value) {
      data[key] = String(value);
    },
  };
}

function makeButton() {
  const attributes = {};
  const classes = new Set();
  const listeners = {};
  return {
    title: "",
    dataset: {},
    attributes: attributes,
    textContent: "Web on",
    addEventListener: function (type, handler) {
      listeners[type] = handler;
    },
    setAttribute: function (name, value) {
      attributes[name] = String(value);
    },
    getAttribute: function (name) {
      return attributes[name];
    },
    classList: {
      add: function (name) { classes.add(name); },
      remove: function (name) { classes.delete(name); },
      contains: function (name) { return classes.has(name); },
      toggle: function (name, force) {
        if (force === undefined) {
          if (classes.has(name)) classes.delete(name);
          else classes.add(name);
        } else if (force) {
          classes.add(name);
        } else {
          classes.delete(name);
        }
      },
    },
    querySelector: function (selector) {
      if (selector === ".web-search-label") return label;
      return null;
    },
    closest: function (selector) {
      return selector === "#webSearchBtn" ? this : null;
    },
    click: function () {
      if (listeners.click) listeners.click({ preventDefault: function () {} });
      if (documentClick) {
        documentClick({ target: this, preventDefault: function () {} });
      }
    },
  };
}

let label = null;
let documentClick = null;

function loadModule(options) {
  const opts = options || {};
  const storage = opts.storage || makeStorage();
  const button = makeButton();
  label = { textContent: "Web on" };
  const window = {
    removeEventListener: function () {},
    __INITIAL_BOT_NAME__: opts.bot || "demo",
    ChatState: { currentUserId: opts.user || "user-1" },
    localStorage: storage,
    dispatchEvent: function () {},
    addEventListener: function () {},
    removeEventListener: function () {},
  };
  const sandbox = {
    window: window,
    document: {
      readyState: "complete",
      dataset: {},
      documentElement: { dataset: {} },
      getElementById: function (id) {
        return id === "webSearchBtn" ? button : null;
      },
      addEventListener: function (type, handler) {
        if (type === "click") documentClick = handler;
      },
    },
    CustomEvent: function (type, init) {
      return { type: type, detail: init && init.detail };
    },
    console: console,
  };
  vm.runInNewContext(fs.readFileSync(MODULE, "utf8"), sandbox, {
    filename: MODULE,
  });
  return { api: window.ChatWebSearch, button: button, storage: storage, window: window };
}

let loaded = loadModule();
assertEqual(loaded.api.isEnabled(), false, "default is off");
assertEqual(loaded.button.getAttribute("aria-pressed"), "false", "aria-pressed is false by default");
assertEqual(loaded.button.title.indexOf("Web search: off"), 0, "tooltip says off");
assertEqual(loaded.button.classList.contains("is-off"), true, "muted by default");

loaded.api.setEnabled(true);
assertEqual(loaded.api.isEnabled(), true, "setEnabled(true) flips the state");
assertEqual(loaded.button.getAttribute("aria-pressed"), "true", "aria-pressed follows the state");
assertEqual(loaded.button.title.indexOf("Web search: on"), 0, "tooltip says on");
assertEqual(loaded.button.classList.contains("is-off"), false, "on state is not muted");
assertEqual(label.textContent, "Web on", "visible label says on");
assertEqual(loaded.storage.getItem(loaded.api.storageKey()), "true", "choice is persisted");

loaded = loadModule({ storage: loaded.storage });
assertEqual(loaded.api.isEnabled(), true, "reload keeps the persisted on state");
assertEqual(loaded.button.getAttribute("aria-pressed"), "true", "reload paints on");

loaded.button.click();
assertEqual(loaded.api.isEnabled(), false, "click turns search back off");
assertEqual(loaded.button.getAttribute("aria-pressed"), "false", "click repaints aria-pressed");

const other = loadModule({ storage: loaded.storage, user: "user-2" });
assertEqual(other.api.isEnabled(), false, "a different user keeps the default off");
assertEqual(
  loaded.api.storageKey() !== other.api.storageKey(),
  true,
  "storage keys are scoped per bot and user",
);

console.log(`web_search_toggle: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
