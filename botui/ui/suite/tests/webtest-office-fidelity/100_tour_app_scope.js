/**
 * Offline guards for #3185 (guided tour must follow the foreground app) and
 * #3187 (Drive "Open selected" inline onclick threw SyntaxError).
 *
 * #3185 — a Chat tour used to run while Drive/Integrations was in front, and
 * the waiter of the app the user actually opened was dropped at
 * `attemptWaiter` (bare `return`). The engine now (a) resolves every step
 * target inside the owning app's window body only, (b) never falls back to a
 * document-wide selector, (c) reschedules waiters it cannot fulfil yet and
 * (d) defers to the app that owns the foreground window.
 *
 * #3187 — drive.html:223 carried a doubled backslash (`\\'`) inside an inline
 * onclick, so the attribute never compiled. The action moved to a listener in
 * drive/modules/07_events.js (`openSelectedFile`).
 *
 * GB_TOUR_PROBE_ROOT points at a /tmp tree with mutated copies of tour.js /
 * drive.html / 07_events.js so a mutation probe can prove the guards fail when
 * a fix is reverted. No browser, server, cargo or CDN is involved.
 */
"use strict";

var h = require("./00_harness");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var TOUR = "botui/ui/suite/js/tour.js";
var OVERLAY = "botui/ui/suite/js/tour/02_overlay.js";
var DRIVE_HTML = "botui/ui/suite/drive/drive.html";
var DRIVE_EVENTS = "botui/ui/suite/drive/modules/07_events.js";
var DRIVE_INIT = "botui/ui/suite/drive/modules/99_init.js";
var PROBE_ROOT = process.env.GB_TOUR_PROBE_ROOT || "";

function readSrc(rel) {
  var candidate = PROBE_ROOT ? path.join(PROBE_ROOT, path.basename(rel)) : "";
  if (candidate && fs.existsSync(candidate)) return fs.readFileSync(candidate, "utf8");
  return h.readRepo(rel);
}
function contains(src, needle, msg) {
  h.assert(src.indexOf(needle) !== -1, (msg || "source must contain") + " <" + needle + ">");
}
function absent(src, needle, msg) {
  h.assert(src.indexOf(needle) === -1, (msg || "source must not contain") + " <" + needle + ">");
}
/** Drop // comment lines so prose cannot satisfy or fail a code check. */
function codeOnly(src) {
  return src.split("\n").filter(function (line) {
    return line.trim().indexOf("//") !== 0;
  }).join("\n");
}

// ---------------------------------------------------------------- mini DOM
function MiniElement(tag) {
  this.tagName = String(tag).toUpperCase();
  this.id = "";
  this.className = "";
  this.attrs = {};
  this.children = [];
  this.parentNode = null;
  this.style = {};
  this.onload = null;
  this.textContent = "";
  var classes = [];
  this.classList = {
    add: function (name) { if (classes.indexOf(name) === -1) classes.push(name); },
    remove: function (name) { classes = classes.filter(function (c) { return c !== name; }); },
    toggle: function () {},
    contains: function (name) { return classes.indexOf(name) !== -1; },
  };
}
MiniElement.prototype = {
  appendChild: function (child) {
    child.parentNode = this;
    this.children.push(child);
    return child;
  },
  removeChild: function (child) {
    this.children = this.children.filter(function (c) { return c !== child; });
    child.parentNode = null;
    return child;
  },
  setAttribute: function (name, value) { this.attrs[name] = String(value); },
  getAttribute: function (name) {
    if (name === "id") return this.id || null;
    if (name === "class") return this.className || null;
    return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null;
  },
  matches: function (selector) {
    if (selector.charAt(0) === "#") return this.id === selector.slice(1);
    var attr = /^\[([-\w]+)="([^"]*)"\]$/.exec(selector);
    if (attr) return this.attrs[attr[1]] === attr[2];
    var cls = /^\.([-\w]+)$/.exec(selector);
    if (cls) return this.classList.contains(cls[1]) ||
      (" " + this.className + " ").indexOf(" " + cls[1] + " ") !== -1;
    return false;
  },
  querySelector: function (selector) {
    var found = null;
    (function walk(node) {
      if (found) return;
      for (var i = 0; i < node.children.length; i += 1) {
        var child = node.children[i];
        if (child.matches(selector)) { found = child; return; }
        walk(child);
        if (found) return;
      }
    })(this);
    return found;
  },
  querySelectorAll: function (selector) {
    var out = [];
    (function walk(node) {
      for (var i = 0; i < node.children.length; i += 1) {
        var child = node.children[i];
        if (child.matches(selector)) out.push(child);
        walk(child);
      }
    })(this);
    return out;
  },
  contains: function (node) {
    var cursor = node;
    while (cursor) {
      if (cursor === this) return true;
      cursor = cursor.parentNode;
    }
    return false;
  },
  getBoundingClientRect: function () {
    return { top: 0, left: 0, width: 100, height: 40, bottom: 40, right: 100 };
  },
  focus: function () {},
  scrollIntoView: function () {},
};

function buildDocument() {
  var root = new MiniElement("html");
  var body = root.appendChild(new MiniElement("body"));
  var head = root.appendChild(new MiniElement("head"));
  var index = [root];
  var doc = {
    documentElement: root,
    body: body,
    head: head,
    activeElement: body,
    createElement: function (tag) { return new MiniElement(tag); },
    addEventListener: function (name, fn) {
      (this.__listeners[name] = this.__listeners[name] || []).push(fn);
    },
    dispatch: function (name, event) {
      (this.__listeners[name] || []).forEach(function (fn) { fn(event || {}); });
    },
    __listeners: {},
  };
  root.appendChild = function (child) {
    MiniElement.prototype.appendChild.call(root, child);
    return child;
  };
  function register(el) {
    index.push(el);
    (el.children || []).forEach(register);
    return el;
  }
  doc.__register = register;
  doc.getElementById = function (id) {
    for (var i = 0; i < index.length; i += 1) if (index[i].id === id) return index[i];
    return null;
  };
  doc.querySelector = function (selector) {
    for (var i = 0; i < index.length; i += 1) {
      if (index[i] !== root && index[i].matches(selector)) return index[i];
    }
    return null;
  };
  doc.querySelectorAll = function (selector) {
    return index.filter(function (el) { return el !== root && el.matches(selector); });
  };
  return { doc: doc, root: root, body: body, head: head, index: index, register: register };
}

/** window-chat (front) + window-drive, each with its own body and app root. */
function buildShell() {
  var dom = buildDocument();
  var doc = dom.doc;
  var chatWindow = dom.register(dom.body.appendChild(new MiniElement("div")));
  chatWindow.id = "window-chat";
  chatWindow.className = "window-focused";
  var chatBody = dom.register(chatWindow.appendChild(new MiniElement("div")));
  chatBody.id = "window-body-chat";
  var chatApp = dom.register(chatBody.appendChild(new MiniElement("div")));
  chatApp.id = "chat-app";
  chatApp.attrs["data-gb-app"] = "chat";
  var chatMessages = dom.register(chatApp.appendChild(new MiniElement("section")));
  chatMessages.attrs["data-tour"] = "chat.messages";

  var driveWindow = dom.register(dom.body.appendChild(new MiniElement("div")));
  driveWindow.id = "window-drive";
  var driveBody = dom.register(driveWindow.appendChild(new MiniElement("div")));
  driveBody.id = "window-body-drive";
  var driveApp = dom.register(driveBody.appendChild(new MiniElement("div")));
  driveApp.id = "drive-app";
  driveApp.attrs["data-gb-app"] = "drive";
  var driveNav = dom.register(driveApp.appendChild(new MiniElement("aside")));
  driveNav.attrs["data-tour"] = "drive.nav";
  // A node that only exists inside the Drive window: the old document-wide
  // fallback is what let a Chat tour spotlight it.
  var driveOnly = dom.register(driveBody.appendChild(new MiniElement("section")));
  driveOnly.attrs["data-tour"] = "drive.tabs";

  return {
    dom: dom,
    doc: doc,
    chatBody: chatBody,
    chatMessages: chatMessages,
    driveBody: driveBody,
    driveNav: driveNav,
  };
}

function fakeClock() {
  var now = 0;
  var id = 0;
  var pending = [];
  return {
    now: function () { return now; },
    setTimeout: function (fn, delay) {
      id += 1;
      pending.push({ id: id, at: now + (delay || 0), fn: fn });
      return id;
    },
    clearTimeout: function (timerId) {
      pending = pending.filter(function (t) { return t.id !== timerId; });
    },
    pending: function () { return pending.length; },
    run: function (limit) {
      var steps = 0;
      while (pending.length && steps < (limit || 40)) {
        pending.sort(function (a, b) { return a.at - b.at; });
        var next = pending.shift();
        now = next.at;
        next.fn();
        steps += 1;
      }
      return steps;
    },
  };
}

/** Load the real tour.js core against the fake shell, with overlay stubs. */
function loadEngine(shell) {
  var clock = fakeClock();
  var store = {};
  var promptCalls = [];
  var window = {
    localStorage: {
      getItem: function (key) {
        return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null;
      },
      setItem: function (key, value) { store[key] = String(value); },
      removeItem: function (key) { delete store[key]; },
    },
    setTimeout: clock.setTimeout,
    clearTimeout: clock.clearTimeout,
    matchMedia: function () { return { matches: false }; },
    WindowManager: {
      activeWindowId: "chat",
      openWindows: [
        { id: "chat", ownerId: null },
        { id: "drive", ownerId: null },
      ],
    },
  };
  var sandbox = {
    window: window,
    document: shell.doc,
    console: { log: function () {}, error: function () {}, warn: function () {} },
  };
  sandbox.window.document = shell.doc;
  window.localStorage = sandbox.window.localStorage;
  window.WindowManager = sandbox.window.WindowManager;
  vm.createContext(sandbox);
  vm.runInContext(readSrc(TOUR), sandbox, { filename: TOUR });

  var T = window.__GBTour;
  T.showPrompt = function (appId) {
    if (T.runtime.state || T.runtime.promptState) return false;
    promptCalls.push(appId);
    T.runtime.promptState = { appId: appId };
    return true;
  };
  T.start = function (appId) {
    promptCalls.push("start:" + appId);
    T.runtime.promptState = null;
    T.runtime.state = { appId: appId };
    return true;
  };
  T.close = function () {
    T.runtime.promptState = null;
    T.runtime.state = null;
  };
  return { window: window, T: T, clock: clock, promptCalls: promptCalls, store: store };
}

function defineTours(T) {
  T.define("chat", { version: 1, root: "#chat-app", steps: [{ target: '[data-tour="chat.messages"]' }] });
  T.define("drive", { version: 1, root: "#drive-app", steps: [{ target: '[data-tour="drive.nav"]' }] });
  T.define("integrations", { version: 1, root: "[data-integrations-app]", steps: [{ target: '[data-tour="integrations.header"]' }] });
}

// ------------------------------------------------------- #3185 static guards
h.staticTest("#3185 tour resolves a step target only inside the owning app's window body", function () {
  var src = codeOnly(readSrc(TOUR));
  contains(src, 'document.getElementById("window-body-" + appId)',
    "appRoot must scope by the app's own window body");
  contains(src, "function appRoot(appId)", "appRoot is missing");
  contains(src, "function foregroundApp()", "foregroundApp is missing");
  contains(src, "T.appRoot = appRoot;", "appRoot must be exported to the overlay");
  contains(codeOnly(readSrc(OVERLAY)), "var root = options.root || T.appRoot(appId);",
    "start() must resolve the tour root through appRoot(appId)");
});

h.staticTest("#3185 resolveTarget has no document-wide fallback", function () {
  var src = codeOnly(readSrc(TOUR));
  absent(src, "document.querySelector(step.target)", "targets must never be resolved document-wide");
  contains(src, "if (!step || !root) return null;", "resolveTarget must require an app root");
  contains(src, "if (!root.contains(target)) return null;", "a target outside the app root must be rejected");
});

h.staticTest("#3185 attemptWaiter reschedules instead of dropping the waiter", function () {
  var src = codeOnly(readSrc(TOUR));
  contains(src, "if (T.runtime.state) {\n      scheduleWaiter(waiter);",
    "a waiter blocked by a running tour must be rescheduled");
  contains(src, "function replaceStalePrompt(appId)", "the stale prompt replacement helper is missing");
  contains(src, 'document.addEventListener("gb-window-focus", onWindowFocus);',
    "the engine must follow foreground app changes");
});

// ------------------------------------------------------- #3187 static guards
h.staticTest("#3187 Drive open-selected button has no inline handler and no doubled backslash", function () {
  var src = readSrc(DRIVE_HTML);
  absent(src, "DriveModule.selectedFiles||[]);if(sel.length)", "the broken inline handler is still present");
  absent(src, "data-path=\\\\" + "'", "a doubled backslash escape survives in drive.html");
  var line = src.split("\n").filter(function (l) { return l.indexOf("drive-open-selected-btn") !== -1; })[0] || "";
  h.assert(line.length > 0, "the open-selected button must carry an id");
  absent(line, "onclick=", "the button must not use an inline onclick");
});

h.staticTest("#3187 the open-selected action is bound with a listener", function () {
  var events = codeOnly(readSrc(DRIVE_EVENTS));
  contains(events, "function openSelectedFile()", "openSelectedFile is missing");
  contains(events, 'openSelectedBtn.addEventListener("click", openSelectedFile)',
    "the button must be bound with addEventListener");
  contains(codeOnly(readSrc(DRIVE_INIT)), "bindOpenSelectedButton();", "init must bind the button");
  contains(codeOnly(readSrc(DRIVE_INIT)), "openSelectedFile: openSelectedFile,",
    "the action must be exported on DriveModule");
});

// ------------------------------------------------------ #3185 runtime checks
h.test("#3185 a prompt is only raised for the app in front", function () {
  var shell = buildShell();
  var engine = loadEngine(shell);
  defineTours(engine.T);
  engine.window.GBTour.autoStart("chat");
  h.assertEqual(engine.promptCalls.join(","), "chat",
    "the chat prompt is raised while chat owns the foreground");
  h.assertEqual(engine.T.runtime.promptState.appId, "chat", "chat owns the prompt");
});

h.test("#3185 opening Drive replaces the stale Chat prompt", function () {
  var shell = buildShell();
  var engine = loadEngine(shell);
  defineTours(engine.T);
  engine.window.GBTour.autoStart("chat");
  engine.window.WindowManager.activeWindowId = "drive";
  engine.clock.run();
  engine.window.GBTour.autoStart("drive");
  engine.clock.run();
  h.assertEqual(engine.T.runtime.promptState.appId, "drive",
    "the Drive prompt must own the overlay once Drive is in front");
  h.assertEqual(engine.promptCalls[engine.promptCalls.length - 1], "drive",
    "the last prompt raised belongs to Drive");
});

h.test("#3185 a waiter blocked by the foreground app is rescheduled, not dropped", function () {
  var shell = buildShell();
  var engine = loadEngine(shell);
  defineTours(engine.T);
  engine.window.GBTour.autoStart("chat");
  engine.window.WindowManager.activeWindowId = "drive";
  engine.window.GBTour.autoStart("drive");
  engine.clock.run();
  var before = engine.promptCalls.length;
  engine.window.GBTour.autoStart("chat");
  h.assert(!!engine.T.waiters.chat, "the chat waiter must stay pending, not vanish");
  h.assert(!!engine.T.waiters.chat.timer,
    "the blocked waiter must have a retry scheduled (a bare return strands it)");
  engine.clock.run();
  h.assertEqual(engine.promptCalls.length, before,
    "chat must not raise a prompt while Drive is in front");
});

h.test("#3185 a missing target is skipped, never borrowed from another app", function () {
  var shell = buildShell();
  var engine = loadEngine(shell);
  defineTours(engine.T);
  var chatRoot = engine.T.appRoot("chat");
  h.assert(chatRoot === shell.chatBody || chatRoot === shell.chatBody.querySelector("#chat-app"),
    "appRoot('chat') must live in window-body-chat");
  h.assert(!chatRoot.contains(shell.driveNav), "the Drive node is outside the chat root");
  h.assertEqual(engine.T.resolveTarget({ target: '[data-tour="drive.tabs"]' }, chatRoot), null,
    "a selector that only matches inside the Drive window must not resolve for chat");
  h.assert(!!engine.T.resolveTarget({ target: '[data-tour="drive.nav"]' }, engine.T.appRoot("drive")),
    "non-vacuity: the drive target resolves inside the drive root");
  h.assert(engine.T.appRoot("integrations") === null,
    "an app that is not open has no tour root");
});

h.test("#3185 the deferred waiter runs once its app comes back to the front", function () {
  var shell = buildShell();
  var engine = loadEngine(shell);
  defineTours(engine.T);
  engine.window.GBTour.autoStart("chat");
  engine.window.WindowManager.activeWindowId = "drive";
  engine.window.GBTour.autoStart("drive");
  engine.clock.run(4);
  h.assertEqual(engine.T.runtime.promptState.appId, "drive",
    "Drive owns the prompt before the user returns to Chat");
  engine.window.GBTour.autoStart("chat");
  engine.window.WindowManager.activeWindowId = "chat";
  engine.clock.run(4);
  h.assertEqual(engine.T.runtime.promptState.appId, "chat",
    "returning to Chat raises its prompt again");
});
