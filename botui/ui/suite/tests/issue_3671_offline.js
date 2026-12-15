#!/usr/bin/env node
"use strict";

/*
 * #3671 — window lifecycle disposes by instance id, not by app id.
 *
 * The shipped `js/app-lifecycle.js` runs in a Node vm with fake timers and
 * document listeners. Opening and closing the SAME app ten times must leave
 * zero live timers/listeners after every close, and two windows of one app must
 * not tear each other down. The legacy app-id bucket (`begin`/`interval`/`end`
 * and the prefix close path) keeps working.
 *
 * Run: node botui/ui/suite/tests/issue_3671_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const CYCLES = 10;

let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function createElement(id) {
  return {
    id: id || "",
    dataset: {},
    listeners: {},
    isConnected: true,
    ancestor: null,
    closest() { return this.ancestor; },
    addEventListener(type, fn) {
      (this.listeners[type] = this.listeners[type] || []).push(fn);
    },
    removeEventListener(type, fn) {
      const list = this.listeners[type] || [];
      const index = list.indexOf(fn);
      if (index !== -1) list.splice(index, 1);
    },
    setAttribute() {},
    getAttribute() { return null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    classList: { add() {}, remove() {}, contains() { return false; } },
  };
}

function createHarness() {
  const timers = new Map();
  let nextTimer = 1;
  const docListeners = new Map();
  const elements = {};

  const document = {
    readyState: "complete",
    currentScript: null,
    body: createElement("body"),
    addEventListener(type, fn) {
      if (!docListeners.has(type)) docListeners.set(type, []);
      docListeners.get(type).push(fn);
    },
    removeEventListener(type, fn) {
      const list = docListeners.get(type) || [];
      const index = list.indexOf(fn);
      if (index !== -1) list.splice(index, 1);
    },
    dispatchEvent(event) {
      const list = (docListeners.get(event.type) || []).slice();
      list.forEach((fn) => fn(event));
      return true;
    },
    getElementById(id) { return elements[id] || null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    createElement() { return createElement(""); },
  };

  function setIntervalFake(fn, ms) {
    const id = nextTimer++;
    timers.set(id, { fn: fn, ms: ms });
    return id;
  }
  function clearIntervalFake(id) {
    timers.delete(id);
  }
  function setTimeoutFake(fn) {
    return setIntervalFake(fn, 0);
  }
  function clearTimeoutFake(id) {
    timers.delete(id);
  }

  const window = {
    gbLogError() {},
    setInterval: setIntervalFake,
    clearInterval: clearIntervalFake,
    setTimeout: setTimeoutFake,
    clearTimeout: clearTimeoutFake,
  };
  window.window = window;

  const sandbox = {
    window: window,
    document: document,
    console: console,
    CustomEvent: function CustomEvent(type, init) {
      this.type = type;
      this.detail = init && init.detail ? init.detail : null;
    },
    setInterval: setIntervalFake,
    clearInterval: clearIntervalFake,
    setTimeout: setTimeoutFake,
    clearTimeout: clearTimeoutFake,
  };
  sandbox.CustomEvent.prototype = {};
  window.CustomEvent = sandbox.CustomEvent;
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/js/app-lifecycle.js"), sandbox, {
    filename: "app-lifecycle.js",
  });

  return {
    window: window,
    document: document,
    sandbox: sandbox,
    addElement(element) { elements[element.id] = element; return element; },
    activeTimers() { return timers.size; },
    listenerCount(type) { return (docListeners.get(type) || []).length; },
    bodyListenerCount(type) { return (document.body.listeners[type] || []).length; },
    setInterval: setIntervalFake,
    clearInterval: clearIntervalFake,
  };
}

function close(h, id) {
  h.document.dispatchEvent({ type: "gb-window-close", detail: { id: id } });
}

/* ── ten open/close cycles of the same app leave nothing behind ─────────── */
(function nonAccumulation() {
  const h = createHarness();
  for (let cycle = 0; cycle < CYCLES; cycle += 1) {
    const timer = h.setInterval(function tick() {}, 1000);
    const listener = function onTick() {};
    h.document.addEventListener("gb-tick", listener);
    h.window.GBAppLifecycle.onDispose("tasks", function () {
      h.clearInterval(timer);
      h.document.removeEventListener("gb-tick", listener);
    });

    check(h.activeTimers() === 1, "cycle " + cycle + ": one poller is live while open");
    check(h.listenerCount("gb-tick") === 1, "cycle " + cycle + ": one listener is live while open");

    close(h, "tasks");

    check(h.activeTimers() === 0, "cycle " + cycle + ": close clears the poller");
    check(h.listenerCount("gb-tick") === 0, "cycle " + cycle + ": close removes the listener");
  }
})();

/* ── the shipped Tasks list poller follows the same ten-cycle contract ──── */
(function shippedTasksPollerCycles() {
  const h = createHarness();
  const source = read("botui/ui/suite/tasks/tasks-scoped-filters.js");
  h.sandbox.fetch = function () {
    return Promise.resolve({ ok: true, text: function () { return Promise.resolve(""); } });
  };
  h.sandbox.parseTaskStatsFragment = function () { return {}; };
  for (let cycle = 0; cycle < CYCLES; cycle += 1) {
    const windowEl = createElement("window-tasks");
    const root = createElement("tasks-root");
    const list = createElement("task-list");
    root.ancestor = windowEl;
    list.ancestor = root;
    h.addElement(windowEl);
    h.addElement(root);
    h.addElement(list);

    vm.runInContext(source, h.sandbox, { filename: "tasks-scoped-filters.js" });
    check(h.activeTimers() === 2, "tasks cycle " + cycle + ": list poll + fallback timer are live");
    check(h.listenerCount("htmx:afterRequest") === 1,
      "tasks cycle " + cycle + ": one htmx listener is live");
    check(h.bodyListenerCount("taskCreated") === 1,
      "tasks cycle " + cycle + ": one taskCreated listener is live");

    close(h, "tasks");

    check(h.activeTimers() === 0, "tasks cycle " + cycle + ": close clears both timers");
    check(h.listenerCount("htmx:afterRequest") === 0,
      "tasks cycle " + cycle + ": close removes the htmx listener");
    check(h.bodyListenerCount("taskCreated") === 0,
      "tasks cycle " + cycle + ": close removes the taskCreated listener");
  }
})();

/* ── one instance's close never disposes a sibling instance ─────────────── */
(function instanceIsolation() {
  const h = createHarness();
  const timers = {};
  ["tasks-a", "tasks-b"].forEach(function (key) {
    timers[key] = h.setInterval(function () {}, 1000);
    h.window.GBAppLifecycle.onDispose(key, function () { h.clearInterval(timers[key]); });
  });
  close(h, "tasks-a");
  check(h.activeTimers() === 1, "closing tasks-a leaves the tasks-b poller alive");
  check(timers["tasks-a"] !== timers["tasks-b"], "each instance owns a distinct timer");
  close(h, "tasks-b");
  check(h.activeTimers() === 0, "closing the last instance clears the last poller");
})();

/* ── the legacy app-id bucket still tears down on close and on end() ────── */
(function legacyAppIdCleanup() {
  const h = createHarness();
  h.window.GBAppLifecycle.begin("browser");
  h.window.GBAppLifecycle.interval("browser", function () {}, 1000);
  check(h.activeTimers() === 1, "the app-id bucket starts its timer");
  close(h, "browser");
  check(h.activeTimers() === 0, "closing the app id still cleans the app bucket");

  h.window.GBAppLifecycle.begin("automations");
  h.window.GBAppLifecycle.interval("automations", function () {}, 1000);
  close(h, "automations-lx9k2-17");
  check(h.activeTimers() === 0, "the legacy prefixed-instance path still cleans the app bucket");

  h.window.GBAppLifecycle.begin("goals");
  h.window.GBAppLifecycle.interval("goals", function () {}, 1000);
  h.window.GBAppLifecycle.end("goals");
  check(h.activeTimers() === 0, "end(appId) still clears the app bucket");
})();

/* ── instanceId resolves the exact window shell, not just the app ───────── */
(function instanceResolution() {
  const h = createHarness();
  const windowEl = createElement("window-tasks-4f3a-91");
  const root = createElement("tasks-root");
  root.ancestor = windowEl;
  h.addElement(root);
  check(h.window.GBAppLifecycle.instanceId(root) === "tasks-4f3a-91",
    "a root inside a window resolves to that exact instance id");

  const script = createElement("script");
  script.ancestor = windowEl;
  h.document.currentScript = script;
  check(h.window.GBAppLifecycle.hostInstance() === "tasks-4f3a-91",
    "a module executing inside the window body resolves its host instance");
})();

/* ── the window status registry follows the same close contract ─────────── */
function loadWindowStatus(h) {
  h.sandbox.window.APPS_REGISTRY = [];
  var methods = {};
  function WindowManager() {}
  h.sandbox.window.WindowManager = { openWindows: [], _refreshCloseAll: function () {} };
  h.sandbox.window.__GBWindowManager = {
    APPS_REGISTRY: [],
    WindowManager: WindowManager,
    defineMethods: function (proto, table) {
      Object.keys(table).forEach(function (key) { methods[key] = table[key]; });
    },
  };
  [
    "botui/ui/suite/js/window-manager/07_status_a_core.js",
    "botui/ui/suite/js/window-manager/07_status_b_render.js",
    "botui/ui/suite/js/window-manager/07_status_c_events.js",
  ].forEach(function (rel) {
    vm.runInContext(read(rel), h.sandbox, { filename: rel.split("/").pop() });
  });
  return {
    methods: methods,
    internals: h.sandbox.window.__GBStatusInternal,
    listenApp: h.sandbox.window.__GBStatusInternal.listenApp,
  };
}

function openInstance(h, status, id) {
  status.listenApp(id, true);
  var timer = h.setInterval(function () {}, 1000);
  h.sandbox.window.GBAppLifecycle.onDispose(id, function () { h.clearInterval(timer); });
}

function statusListenerCount(h, id) {
  return h.listenerCount("gb:status:" + id);
}

function liveStatusListeners(status) {
  return Object.keys(status.internals.listeners).length;
}

/* Three reopen cycles of one app: the close event must remove the per-window
 * status listener and the per-instance poller, so reopening never stacks a
 * second gb:status channel or a second interval. */
(function reopenDisposesStatusChannel() {
  var h = createHarness();
  var status = loadWindowStatus(h);
  var baseline = h.listenerCount("gb-window-close");
  var channelsOpen = [];
  var channelsAfterClose = [];
  var timersOpen = [];
  for (var cycle = 0; cycle < 3; cycle += 1) {
    var id = "tasks-c" + cycle + "-7f1";
    openInstance(h, status, id);
    channelsOpen.push(liveStatusListeners(status));
    timersOpen.push(h.activeTimers());
    check(statusListenerCount(h, id) === 1, "reopen cycle " + cycle + ": one status channel while open");
    close(h, id);
    channelsAfterClose.push(liveStatusListeners(status));
    console.log("[#3671] reopen cycle " + cycle + ": channels open=" + channelsOpen[cycle] +
      " after close=" + channelsAfterClose[cycle] + " timers=" + h.activeTimers());
  }
  check(channelsOpen.join(",") === "1,1,1",
    "every reopen has exactly one status channel (got " + channelsOpen.join(",") + ")");
  check(channelsAfterClose.join(",") === "0,0,0",
    "close leaves no status channel (got " + channelsAfterClose.join(",") + ")");
  check(timersOpen.join(",") === "1,1,1",
    "every reopen has exactly one poller (got " + timersOpen.join(",") + ")");
  check(h.activeTimers() === 0, "every reopen poller is cleared");
  // A poll fetch that resolves after close must not resurrect the channel.
  var late = status.internals.setStatus("tasks-c2-7f1", { state: "busy", text: "late" });
  check(late === null, "a late status write after close is ignored");
  check(statusListenerCount(h, "tasks-c2-7f1") === 0,
    "a late status write after close does not re-arm the channel");
  check(Object.keys(status.internals.store).length === 0,
    "no window status snapshot survives a close (got " +
      Object.keys(status.internals.store).length + ")");
  // Reopening the same stable id clears the tombstone and restores the channel.
  openInstance(h, status, "tasks");
  check(statusListenerCount(h, "tasks") === 1, "reopening a closed id restores its channel");
  close(h, "tasks");
  check(statusListenerCount(h, "tasks") === 0, "the reopened id is disposed again");
  check(h.listenerCount("gb-window-close") === baseline,
    "reopen cycles never stack another gb-window-close listener");
})();

/* Close all runs the very same teardown for every snapshot entry, including a
 * distinct instance id per window (the `app-<stamp>-<rand>` forceNew form). */
var closeAllRun = (function closeAllDisposesEveryStatusChannel() {
  var h = createHarness();
  var status = loadWindowStatus(h);
  vm.runInContext(read("botui/ui/suite/js/window-manager/04b_close_all.js"), h.sandbox, {
    filename: "04b_close_all.js",
  });
  var wm = {
    openWindows: [],
    closed: [],
    _closeGuards: {},
    getWindow: function (id) {
      return this.openWindows.filter(function (w) { return w.id === id; })[0] || null;
    },
  };
  wm._closeNow = function (id) {
    this.closed.push(id);
    this.openWindows = this.openWindows.filter(function (w) { return w.id !== id; });
    h.document.dispatchEvent({ type: "gb-window-close", detail: { id: id } });
  };
  wm.isWindowDirty = status.methods.isWindowDirty;
  wm._runCloseGuard = status.methods._runCloseGuard;
  wm._closeGuardFor = status.methods._closeGuardFor;
  wm._confirmClose = status.methods._confirmClose;
  wm._closeSnapshot = status.methods._closeSnapshot;
  wm._refreshCloseAll = function () {};
  wm._setCloseAllBusy = function () {};
  wm.focus = function () {};
  wm.closeAll = status.methods.closeAll;
  wm.close = status.methods._requestClose;

  ["docs", "sheet-1"].forEach(function (id, index) {
    openInstance(h, status, id);
    wm.openWindows.push({ id: id, title: id, openedAt: index + 1, ownerId: null, dirty: false });
  });
  check(liveStatusListeners(status) === 2, "close all starts with one status channel per window");
  check(h.activeTimers() === 2, "close all starts with one poller per window");

  return wm.closeAll().then(function (closed) {
    check(closed === 2, "close all closes both snapshot windows");
    check(liveStatusListeners(status) === 0, "close all leaves no status channel behind");
    check(h.listenerCount("gb:status:docs") === 0, "close all drops the first app channel");
    check(h.listenerCount("gb:status:sheet-1") === 0, "close all drops the second app channel");
    check(h.activeTimers() === 0, "close all clears every window poller");
    check(Object.keys(status.internals.store).length === 0, "close all drops the status snapshots");
    console.log("[#3671] close all: status listeners=" + liveStatusListeners(status) +
      " timers=" + h.activeTimers());
  });
})();

/* ── the five named pollers are registered through the new disposer ─────── */
(function shippedWiring() {
  const modules = [
    "botui/ui/suite/tasks/tasks-scoped-state.js",
    "botui/ui/suite/tasks/tasks-scoped-filters.js",
    "botui/ui/suite/goals/modules/15_alerts.js",
    "botui/ui/suite/drive/modules/13_sync.js",
    "botui/ui/suite/settings/settings-agent-runtime.js",
  ];
  modules.forEach(function (rel) {
    const src = read(rel);
    check(src.indexOf("GBAppLifecycle.onDispose(") !== -1,
      rel + " registers an instance-scoped disposer");
    check(src.indexOf("instanceId(") !== -1,
      rel + " resolves the owning window instance");
  });
  check(read("botui/ui/suite/tasks/tasks-scoped-state.js").indexOf(
    "GBAppLifecycle.onDispose(tasksLifecycleInstance(), stopTaskPolling)") !== -1,
    "the task poller stops with its window");
  check(read("botui/ui/suite/tasks/tasks-scoped-filters.js").indexOf(
    "GBAppLifecycle.onDispose(tasksFiltersInstance(), stopListPolling)") !== -1,
    "the task-list poller stops with its window");
  check(read("botui/ui/suite/goals/modules/15_alerts.js").indexOf(
    "GBAppLifecycle.onDispose(goalsAlertsInstance(), stopPoll)") !== -1,
    "the goals alert poller stops with its window");
  check(read("botui/ui/suite/drive/modules/13_sync.js").indexOf(
    "GBAppLifecycle.onDispose(driveSyncInstance(), disposeSync)") !== -1,
    "the drive sync poller stops with its window");
  check(read("botui/ui/suite/settings/settings-agent-runtime.js").indexOf(
    "GBAppLifecycle.onDispose(settingsRuntimeInstance(), stopPoll)") !== -1,
    "the agent runtime poller stops with its window");
})();

closeAllRun.then(function () {
  console.log("issue_3671_offline: " + passed + " checks passed (" + CYCLES +
    " open/close cycles, 3 reopen cycles, close all: no timer or listener accumulation)");
}, function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
