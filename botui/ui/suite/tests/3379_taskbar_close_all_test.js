"use strict";
/*
 * #3379 — Taskbar Close All Windows: real-module behaviour.
 *
 * The baseline 3379_close_all_test.js checks markup and source text. This
 * harness loads the shipped window-manager modules in a Node vm with a
 * minimal DOM shim and drives the actual taskbar control:
 *
 *   1. desktop.html really contains the button and the keyboard contract;
 *   2. Alt+Shift+W reaches WindowManager.closeAll();
 *   3. clean roots all close once and lose their dock entries;
 *   4. a dirty root prompts once, and cancelling keeps clean + dirty open;
 *   5. confirming closes everything and clears every dock entry;
 *   6. concurrent closeAll calls do not double-dispatch close events.
 *
 * Run: node botui/ui/suite/tests/3379_taskbar_close_all_test.js
 */
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var SUITE = path.resolve(__dirname, "..");
var pass = 0;
var fail = 0;
async function test(name, fn) {
  try {
    await fn();
    pass += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    fail += 1;
    console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
  }
}
function assert(condition, message) {
  if (!condition) throw new Error(message || "Assertion failed");
}
function suite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}
function storage(seed) {
  var data = Object.assign({}, seed || {});
  return {
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
    },
    setItem: function (key, value) { data[key] = String(value); },
    removeItem: function (key) { delete data[key]; },
  };
}
function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}
async function settle() {
  for (var i = 0; i < 12; i += 1) await flush();
}
/* --- Minimal DOM: one element type, document events, no CSS. ------------- */
function makeHost(options) {
  var opts = options || {};
  var events = [];
  var listeners = {};
  var elements = {};
  var confirmCalls = 0;
  var lastConfirm = null;
  var confirmAnswer = opts.confirmAnswer === true;
  function El(tag) {
    var classes = new Set();
    this.tagName = String(tag || "div").toUpperCase();
    this.id = "";
    this.className = "";
    this.attributes = {};
    this.children = [];
    this.parentNode = null;
    this.dataset = {};
    this.style = {};
    this.disabled = false;
    this.hidden = false;
    this._listeners = {};
    this.classList = {
      add: function (name) { classes.add(name); },
      remove: function (name) { classes.delete(name); },
      toggle: function (name, force) {
        if (force === false) classes.delete(name);
        else classes.add(name);
      },
      contains: function (name) { return classes.has(name); },
    };
  }
  El.prototype.setAttribute = function (key, value) {
    this.attributes[key] = String(value);
    if (key === "id") this.id = String(value);
    if (key === "class") this.className = String(value);
  };
  El.prototype.getAttribute = function (key) {
    return Object.prototype.hasOwnProperty.call(this.attributes, key)
      ? this.attributes[key]
      : null;
  };
  El.prototype.removeAttribute = function (key) { delete this.attributes[key]; };
  El.prototype.appendChild = function (child) {
    child.parentNode = this;
    this.children.push(child);
    if (child.id) elements[child.id] = child;
    return child;
  };
  El.prototype.removeChild = function (child) {
    var index = this.children.indexOf(child);
    if (index >= 0) this.children.splice(index, 1);
    child.parentNode = null;
    if (child.id && elements[child.id] === child) delete elements[child.id];
    return child;
  };
  El.prototype.remove = function () {
    if (this.parentNode) this.parentNode.removeChild(this);
    else if (this.id) delete elements[this.id];
  };
  El.prototype.addEventListener = function (type, handler) {
    (this._listeners[type] = this._listeners[type] || []).push(handler);
  };
  El.prototype.click = function () {
    if (this.disabled) return;
    var event = {
      type: "click",
      target: this,
      preventDefault: function () {},
      stopPropagation: function () {},
    };
    if (typeof this.onclick === "function") this.onclick(event);
    (this._listeners.click || []).forEach(function (handler) { handler(event); });
  };
  El.prototype.focus = function () {
    document.activeElement = this;
    this._focused = true;
  };
  El.prototype.contains = function (node) {
    if (node === this) return true;
    return this.children.some(function (child) { return child.contains(node); });
  };
  El.prototype.querySelector = function (selector) {
    var found = null;
    this.children.forEach(function (child) {
      if (found || !child.classList) return;
      if (selector.charAt(0) === "." && child.classList.contains(selector.slice(1))) found = child;
      else if (child.querySelector) found = child.querySelector(selector);
    });
    return found;
  };
  El.prototype.querySelectorAll = function (selector) {
    var hits = [];
    this.children.forEach(function (child) {
      if (selector.charAt(0) === "." && child.classList.contains(selector.slice(1))) hits.push(child);
    });
    return hits;
  };
  El.prototype.getBoundingClientRect = function () {
    return { top: 0, left: 0, width: 800, height: 600, right: 800, bottom: 600 };
  };
  El.prototype.insertAdjacentHTML = function () {};
  El.prototype.closest = function () { return null; };
  El.prototype.matches = function () { return false; };
  var body = new El("body");
  var head = new El("head");
  var documentElement = new El("html");
  var document = {
    readyState: "complete",
    title: "",
    body: body,
    head: head,
    documentElement: documentElement,
    activeElement: null,
    _listeners: listeners,
    getElementById: function (id) { return elements[id] || null; },
    createElement: function (tag) { return new El(tag); },
    addEventListener: function (type, handler) {
      (listeners[type] = listeners[type] || []).push(handler);
    },
    removeEventListener: function (type, handler) {
      var list = listeners[type] || [];
      var index = list.indexOf(handler);
      if (index >= 0) list.splice(index, 1);
    },
    dispatchEvent: function (event) {
      events.push({ type: event.type, detail: event.detail });
      (listeners[event.type] || []).slice().forEach(function (handler) { handler(event); });
      return true;
    },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    contains: function (node) { return !!node; },
  };
  var modal = {
    confirm: function (message, config) {
      confirmCalls += 1;
      lastConfirm = { message: message, config: config || {} };
      return Promise.resolve(confirmAnswer === true);
    },
  };
  var context = {
    console: console,
    document: document,
    localStorage: storage(opts.localStorage),
    sessionStorage: storage(opts.sessionStorage),
    location: { href: "http://suite.test/default", search: "" },
    navigator: { userAgent: "node" },
    GBModal: modal,
    gbT: function (key, fallback, params) {
      var text = fallback == null ? key : String(fallback);
      if (params) {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
        });
      }
      return text;
    },
    gbLogError: function () {},
    fetch: function () {
      return Promise.resolve({ ok: false, status: 404, json: function () { return Promise.resolve({}); } });
    },
    setTimeout: function () { return 0; },
    clearTimeout: function () {},
    CustomEvent: function (type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
    addEventListener: function () {},
    dispatchEvent: function (event) { events.push(event); return true; },
  };
  context.window = context;
  context.globalThis = context;
  vm.createContext(context);
  return {
    context: context,
    document: document,
    elements: elements,
    events: events,
    modal: modal,
    confirmCalls: function () { return confirmCalls; },
    lastConfirm: function () { return lastConfirm; },
    setConfirmAnswer: function (value) { confirmAnswer = value === true; },
  };
}
function load(host, rel) {
  vm.runInContext(suite(rel), host.context, { filename: rel });
}
/* Build the real button from desktop.html instead of inventing a control. */
function installTaskbarButton(host) {
  var html = suite("desktop.html");
  var tag = /<button[^>]*\bid="taskbarCloseAll"[^>]*>/.exec(html);
  assert(tag, "desktop.html has no #taskbarCloseAll button");
  var attrs = {};
  var re = /([a-zA-Z0-9:_-]+)="([^"]*)"/g;
  var match = re.exec(tag[0]);
  while (match) {
    attrs[match[1]] = match[2];
    match = re.exec(tag[0]);
  }
  var button = host.document.createElement("button");
  Object.keys(attrs).forEach(function (key) { button.setAttribute(key, attrs[key]); });
  button.disabled = /\sdisabled(?:\s|>)/.test(tag[0]);
  host.elements.taskbarCloseAll = button;
  host.document.body.appendChild(button);
  var center = host.document.createElement("div");
  center.id = "taskbar-center";
  host.document.body.appendChild(center);
  return { html: html, tag: tag[0], attrs: attrs, button: button, center: center };
}
/* Load the shipped registry, class, state, deep-link and close-all modules. */
function makeManager(host) {
  var ui = installTaskbarButton(host);
  ["js/window-manager/01_registry.js",
    "js/window-manager/02_class_core.js",
    "js/window-manager/04_window_state.js",
    "js/window-manager/06_deeplinks.js"].forEach(function (rel) { load(host, rel); });
  var WM = host.context.__GBWindowManager;
  assert(!!WM && typeof WM.WindowManager === "function", "window manager did not load");
  var manager = new WM.WindowManager();
  host.context.WindowManager = manager;
  load(host, "js/window-manager/04b_close_all.js");
  assert(typeof manager.closeAll === "function", "04b_close_all.js did not register closeAll");
  return { manager: manager, WM: WM, ui: ui };
}
/* Seed open roots and the dock entries the taskbar would show. */
function seed(host, manager, specs) {
  var center = host.elements["taskbar-center"];
  specs.forEach(function (spec, index) {
    var win = Object.assign({
      id: spec.id,
      title: spec.title || spec.id,
      ownerId: null,
      openedAt: index + 1,
      dirty: false,
      dirtyReason: null,
      closeGuard: null,
      closable: true,
    }, spec);
    manager.openWindows.push(win);
    var dock = host.document.createElement("div");
    dock.id = "dock-item-" + win.id;
    dock.className = "taskbar-dock-item";
    center.appendChild(dock);
    if (spec.dirty) manager.setWindowDirty(win.id, true, "test");
  });
  manager._refreshCloseAll();
}
function closeEvents(host, id) {
  return host.events.filter(function (event) {
    return event.type === "gb-window-close" && event.detail && event.detail.id === id;
  });
}
function closedEvents(host) {
  return host.events.filter(function (event) { return event.type === "gb-windows-closed"; });
}
function dock(host, id) { return host.elements["dock-item-" + id] || null; }
const ROOTS = [
  { id: "docs", title: "Docs" },
  { id: "sheet", title: "Sheet" },
  { id: "chat", title: "Chat" },
];
async function main() {
  await test("desktop.html exposes the Close All button and keyboard contract", function () {
    var host = makeHost({});
    var ui = installTaskbarButton(host);
    assert(ui.attrs.type === "button", "the control is a native button");
    assert(ui.attrs["aria-keyshortcuts"] === "Alt+Shift+W", "the shortcut is advertised: " + ui.attrs["aria-keyshortcuts"]);
    assert(ui.attrs["aria-label"] === "Close all windows", "accessible name is present");
    assert(ui.attrs["data-i18n-aria-label"] === "taskbar-close-all", "accessible name is localized");
    assert(ui.attrs.title === "Close all windows", "the tooltip names the action");
    assert(ui.attrs["data-i18n-title"] === "taskbar-close-all", "the tooltip is localized");
    assert(/WindowManager[^"]*closeAll\(\)/.test(ui.attrs.onclick || ""), "onclick calls closeAll");
    assert(ui.attrs.tabindex === undefined, "a native button keeps its default tab order");
    assert(/\sdisabled(?:\s|>)/.test(ui.tag), "starts disabled with no windows");
  });
  await test("Alt+Shift+W reaches WindowManager.closeAll()", function () {
    var host = makeHost({});
    var loaded = makeManager(host);
    seed(host, loaded.manager, [ROOTS[0]]);
    var calls = 0;
    loaded.manager.closeAll = function () { calls += 1; return Promise.resolve(0); };
    var event = {
      type: "keydown",
      key: "w",
      altKey: true,
      shiftKey: true,
      preventDefault: function () { this.defaultPrevented = true; },
      stopPropagation: function () {},
    };
    host.document.dispatchEvent(event);
    assert(calls === 1, "the taskbar shortcut invokes closeAll exactly once");
    assert(event.defaultPrevented === true, "the shell consumes the shortcut");
  });
  await test("closing clean windows closes every root once and clears dock entries", async function () {
    var host = makeHost({});
    var loaded = makeManager(host);
    var manager = loaded.manager;
    seed(host, manager, ROOTS);
    assert(loaded.ui.button.disabled === false, "the button enables while windows are open");
    var closed = await manager.closeAll();
    assert(closed === 3, "all three clean roots close: " + closed);
    assert(host.confirmCalls() === 0, "clean windows never prompt");
    assert(manager.openWindows.length === 0, "no window data remains");
    ROOTS.forEach(function (root) {
      assert(dock(host, root.id) === null, "dock entry removed: " + root.id);
      assert(closeEvents(host, root.id).length === 1, "one close event: " + root.id);
    });
    var done = closedEvents(host);
    assert(done.length === 1 && done[0].detail.closed === 3 && done[0].detail.requested === 3,
      "gb-windows-closed reports 3 of 3");
    assert(loaded.ui.button.disabled === true, "the button disables again when empty");
  });
  await test("a dirty window prompts once; cancel keeps clean and dirty windows open", async function () {
    var host = makeHost({ confirmAnswer: false });
    var loaded = makeManager(host);
    var manager = loaded.manager;
    seed(host, manager, [
      { id: "docs", title: "Docs", dirty: true },
      { id: "sheet", title: "Sheet", dirty: true },
      { id: "chat", title: "Chat" },
    ]);
    var closed = await manager.closeAll();
    assert(closed === 0, "cancel closes nothing");
    assert(host.confirmCalls() === 1, "exactly one confirmation");
    var confirm = host.lastConfirm();
    assert(/Docs/.test(confirm.message), "the prompt names Docs");
    assert(/Sheet/.test(confirm.message), "the prompt names Sheet");
    assert(!/Chat/.test(confirm.message), "the prompt does not list the clean Chat window");
    assert(confirm.config.destructive === true, "the prompt is destructive");
    assert(manager.openWindows.length === 3, "cancel keeps every window open");
    ["docs", "sheet", "chat"].forEach(function (id) {
      assert(!!dock(host, id), "dock entry survives cancel: " + id);
      assert(closeEvents(host, id).length === 0, "no close event after cancel: " + id);
    });
    assert(closedEvents(host).length === 0, "no close-all announcement after cancel");
    assert(loaded.ui.button.disabled === false, "the button stays usable after cancel");
  });
  await test("confirming a dirty close-all closes all roots and clears the taskbar", async function () {
    var host = makeHost({ confirmAnswer: true });
    var loaded = makeManager(host);
    var manager = loaded.manager;
    seed(host, manager, [
      { id: "docs", title: "Docs", dirty: true },
      { id: "chat", title: "Chat" },
    ]);
    var closed = await manager.closeAll();
    assert(closed === 2, "the dirty and the clean window both close");
    assert(host.confirmCalls() === 1, "one confirmation covers both windows");
    assert(manager.openWindows.length === 0, "no window data remains");
    ["docs", "chat"].forEach(function (id) {
      assert(dock(host, id) === null, "dock entry cleared: " + id);
      assert(closeEvents(host, id).length === 1, "one close event: " + id);
    });
    var done = closedEvents(host);
    assert(done.length === 1 && done[0].detail.closed === 2, "one close-all announcement for two roots");
    assert(loaded.ui.button.disabled === true, "the now-empty taskbar disables the button");
  });
  await test("concurrent closeAll calls share one run and never double-close", async function () {
    var host = makeHost({});
    var loaded = makeManager(host);
    var manager = loaded.manager;
    seed(host, manager, [ROOTS[0], ROOTS[1]]);
    var first = manager.closeAll();
    var second = manager.closeAll();
    assert(first === second, "a second taskbar activation reuses the running close-all");
    await first;
    assert(manager.openWindows.length === 0, "both windows closed");
    ROOTS.slice(0, 2).forEach(function (root) {
      assert(closeEvents(host, root.id).length === 1,
        "concurrent closeAll still dispatches one close per window: " + root.id);
    });
    assert(closedEvents(host).length === 1, "exactly one close-all announcement");
  });
  console.log("\n" + pass + " passed, " + fail + " failed");
  if (fail > 0) process.exit(1);
}
main().catch(function (error) {
  console.log("[FAIL] harness :: " + (error && error.stack ? error.stack : error));
  process.exit(1);
});
