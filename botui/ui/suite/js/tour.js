/* Guided tour engine for suite apps.
 *
 * A tour is declared per app and registered with GBTour.define(appId, def):
 *   { version: 1, root: "#app-root", steps: [{ target, titleKey, bodyKey,
 *     title, body, placement }] }
 *
 * The first open of an app shows a start/skip prompt. The result is stored in
 * localStorage under "gb-tour:<appId>:v<version>" as completed, skipped or
 * seen. Tours never call the network and degrade to the authored English copy
 * when a translation key is missing.
 */
(function (window, document) {
  "use strict";

  if (window.GBTour) return;

  var STORAGE_PREFIX = "gb-tour:";
  var DEFAULT_VERSION = 1;
  var T = (window.__GBTour = window.__GBTour || {});
  var queue = [];
  var ready = false;

  T.definitions = Object.create(null);
  T.waiters = Object.create(null);
  T.runtime = {
    state: null,
    promptState: null,
    layer: null,
    lastFocused: null,
    positionScheduled: false,
    listenersBound: false,
  };

  function storageGet(key) {
    try {
      return window.localStorage.getItem(key);
    } catch (e) {
      return null;
    }
  }

  function storageSet(key, value) {
    try {
      window.localStorage.setItem(key, value);
    } catch (e) {
      /* localStorage may be disabled; the tour still works for this visit. */
    }
  }

  function storageRemove(key) {
    try {
      window.localStorage.removeItem(key);
    } catch (e) {
      /* ignore */
    }
  }

  function versionOf(def) {
    return String((def && def.version) || DEFAULT_VERSION);
  }

  function statusKey(appId, def) {
    return STORAGE_PREFIX + appId + ":v" + versionOf(def);
  }

  function status(appId) {
    var def = T.definitions[appId];
    return def ? storageGet(statusKey(appId, def)) : null;
  }

  function isComplete(appId) {
    var value = status(appId);
    return value === "completed" || value === "skipped" || value === "seen";
  }

  function translate(key, fallback, params) {
    var value = null;
    if (window.i18n && typeof window.i18n.t === "function") {
      value = window.i18n.t(key, params);
    }
    if (!value || value === key) {
      value = fallback || key;
      if (params && typeof params === "object") {
        Object.keys(params).forEach(function (name) {
          var pattern = new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g");
          value = value.replace(pattern, params[name]);
        });
      }
    }
    return value;
  }

  function setupWizardOpen() {
    var wizard = document.getElementById("setupWizardOverlay");
    if (!wizard) return false;
    var style = window.getComputedStyle(wizard);
    if (style.display === "none" || style.visibility === "hidden") return false;
    return wizard.getBoundingClientRect().height > 0;
  }

  // #3185 — a step target is only valid inside the root that belongs to the
  // tour's own app. Without a root there is nothing to resolve: never fall back
  // to a document-wide lookup, which is how a Chat tour used to reach a Drive
  // node (and the other way round).
  function resolveTarget(step, root) {
    if (!step || !root) return null;
    var target = null;
    if (typeof step.target === "function") {
      try {
        target = step.target(root);
      } catch (e) {
        return null;
      }
    } else if (step.target) {
      target = root.querySelector(step.target);
    }
    if (!target || !document.documentElement.contains(target)) return null;
    if (!root.contains(target)) return null;
    return target;
  }

  // #3185 — every app window owns exactly one body (#window-body-<appId>), so
  // that body is the only DOM a tour for <appId> may spotlight. Standalone app
  // pages (no window manager) fall back to the app's declared root.
  function appRoot(appId) {
    var def = T.definitions[appId];
    if (!def) return null;
    var body = document.getElementById("window-body-" + appId);
    if (body) {
      var inner = def.root ? body.querySelector(def.root) : null;
      return inner || body.querySelector("[data-gb-app]") || body;
    }
    return def.root ? document.querySelector(def.root) : null;
  }

  // The app the user is actually looking at: the window manager's focused
  // window, or (outside the desktop shell) no app at all.
  function foregroundApp() {
    var wm = window.WindowManager;
    var id = wm && wm.activeWindowId ? String(wm.activeWindowId) : "";
    if (id && document.getElementById("window-" + id)) return id;
    var focused = document.querySelector(".window-focused");
    if (focused && focused.id && focused.id.indexOf("window-") === 0) {
      return focused.id.slice("window-".length);
    }
    return null;
  }

  function windowRecord(appId) {
    var wm = window.WindowManager;
    var windows = wm && wm.openWindows ? wm.openWindows : [];
    for (var i = 0; i < windows.length; i += 1) {
      if (windows[i] && windows[i].id === appId) return windows[i];
    }
    return null;
  }

  // A prompt may only be raised for the app in front. Tool/popup windows that
  // belong to the same app (ownerId) keep that app in front.
  function isAppInFront(appId) {
    var fg = foregroundApp();
    if (!fg) return true;
    if (fg === appId) return true;
    var record = windowRecord(fg);
    return !!(record && record.ownerId === appId);
  }

  function mark(appId, value) {
    var def = T.definitions[appId];
    if (def) storageSet(statusKey(appId, def), value);
  }

  function define(appId, def) {
    if (!appId || !def || !Array.isArray(def.steps) || !def.steps.length) return false;
    T.definitions[appId] = def;
    return true;
  }

  function reset(appId) {
    var def = T.definitions[appId];
    if (!def) return;
    storageRemove(statusKey(appId, def));
  }

  function removeWaiter(waiter) {
    waiter.done = true;
    if (waiter.timer) window.clearTimeout(waiter.timer);
    if (T.waiters[waiter.appId] === waiter) delete T.waiters[waiter.appId];
  }

  function scheduleWaiter(waiter) {
    if (waiter.elapsed >= waiter.timeout) {
      removeWaiter(waiter);
      return;
    }
    waiter.elapsed += waiter.delay;
    waiter.delay = Math.min(Math.round(waiter.delay * 1.5), 900);
    waiter.timer = window.setTimeout(function () {
      attemptWaiter(waiter);
    }, waiter.delay);
  }

  function attemptWaiter(waiter) {
    if (waiter.done) return;
    if (!waiter.force && isComplete(waiter.appId)) {
      removeWaiter(waiter);
      return;
    }
    // #3185 — never drop a waiter: while a tour or another app's prompt owns
    // the overlay, keep the request pending so it is retried (and, for the
    // foreground app, replaces the stale prompt) instead of being stranded.
    if (T.runtime.state) {
      scheduleWaiter(waiter);
      return;
    }

    var root = appRoot(waiter.appId);
    var first = waiter.def.steps && waiter.def.steps[0];
    if (!root || !resolveTarget(first, root) || setupWizardOpen() ||
        !(waiter.force || isAppInFront(waiter.appId))) {
      scheduleWaiter(waiter);
      return;
    }
    if (waiter.force) {
      removeWaiter(waiter);
      T.start(waiter.appId, { force: true });
      return;
    }
    replaceStalePrompt(waiter.appId);
    var shown = T.showPrompt(waiter.appId, waiter.def);
    if (shown || (T.runtime.promptState && T.runtime.promptState.appId === waiter.appId)) {
      removeWaiter(waiter);
      return;
    }
    if (T.runtime.promptState) scheduleWaiter(waiter);
    else removeWaiter(waiter);
  }

  // #3185 — an open prompt for another app is stale once a different app owns
  // the foreground. Close it so the foreground app's own prompt can take its
  // place; the prompt was on screen, so it keeps its "seen" bookkeeping.
  function replaceStalePrompt(appId) {
    var prompt = T.runtime.promptState;
    if (!prompt || prompt.appId === appId) return false;
    if (typeof T.close !== "function") return false;
    T.close();
    return true;
  }

  // #3185 — follow the foreground app: a prompt or a running tour that belongs
  // to a window the user has left is closed (never spotlighting a hidden app),
  // and the waiters of the app that just came forward are retried.
  function onWindowFocus() {
    var prompt = T.runtime.promptState;
    var state = T.runtime.state;
    if (prompt && !isAppInFront(prompt.appId) && typeof T.close === "function") T.close();
    else if (state && !isAppInFront(state.appId) && typeof T.close === "function") T.close();
    window.setTimeout(pokeWaiters, 60);
  }

  function autoStart(appId, options) {
    options = options || {};
    var def = T.definitions[appId];
    if (!def || T.waiters[appId]) return;
    if (!options.force && isComplete(appId)) return;
    var waiter = {
      appId: appId,
      def: def,
      force: !!options.force,
      delay: 150,
      elapsed: 0,
      timeout: options.timeout || 8000,
      timer: null,
      done: false,
    };
    T.waiters[appId] = waiter;
    attemptWaiter(waiter);
  }

  function drainWaiters() {
    Object.keys(T.waiters).forEach(function (appId) {
      var waiter = T.waiters[appId];
      if (!waiter) return;
      waiter.elapsed = 0;
      waiter.delay = 150;
      attemptWaiter(waiter);
    });
  }

  // Retry only the waiters that have no retry scheduled (e.g. one that was
  // deferred behind another app's prompt). Keeps `elapsed` so a waiter still
  // expires; used on window focus changes.
  function pokeWaiters() {
    Object.keys(T.waiters).forEach(function (appId) {
      var waiter = T.waiters[appId];
      if (!waiter || waiter.done || waiter.timer) return;
      waiter.delay = 150;
      attemptWaiter(waiter);
    });
  }

  T.storageGet = storageGet;
  T.storageSet = storageSet;
  T.storageRemove = storageRemove;
  T.versionOf = versionOf;
  T.statusKey = statusKey;
  T.status = status;
  T.isComplete = isComplete;
  T.translate = translate;
  T.setupWizardOpen = setupWizardOpen;
  T.resolveTarget = resolveTarget;
  T.appRoot = appRoot;
  T.foregroundApp = foregroundApp;
  T.isAppInFront = isAppInFront;
  T.mark = mark;
  T.define = define;
  T.reset = reset;
  T.removeWaiter = removeWaiter;
  T.scheduleWaiter = scheduleWaiter;
  T.attemptWaiter = attemptWaiter;
  T.autoStart = autoStart;
  T.drainWaiters = drainWaiters;
  T.pokeWaiters = pokeWaiters;
  // #1861 — apps that actually ship a tour, for the replay surface (command
  // palette "Show tour: <App>").
  T.definitionIds = function () {
    return Object.keys(T.definitions);
  };

  function overlayReady() {
    return typeof T.start === "function" && typeof T.showPrompt === "function";
  }

  function defer(method) {
    return function () {
      var args = Array.prototype.slice.call(arguments);
      if (ready || overlayReady()) return T[method].apply(null, args);
      queue.push([method, args]);
      return undefined;
    };
  }

  window.GBTour = {
    define: define,
    autoStart: function (appId, options) {
      if (ready || overlayReady()) return autoStart(appId, options);
      queue.push(["autoStart", [appId, options]]);
      return undefined;
    },
    definitionIds: function () {
      return Object.keys(T.definitions);
    },
    start: defer("start"),
    next: defer("next"),
    prev: defer("prev"),
    skip: defer("skip"),
    close: defer("close"),
    status: status,
    isComplete: isComplete,
    reset: reset,
    current: function () {
      return ready ? window.GBTour.current() : null;
    },
  };

  window.__GBTourQueue = queue;
  window.__GBTourBoot = function (api) {
    ready = true;
    window.GBTour = api;
    queue.forEach(function (call) {
      var method = api[call[0]];
      if (typeof method === "function") method.apply(null, call[1]);
    });
    queue.length = 0;
  };

  // #3185 — the window manager broadcasts focus changes; the tour scopes its
  // prompt and its spotlight to whichever app is in front.
  document.addEventListener("gb-window-focus", onWindowFocus);

  var modules = ["/suite/js/tour/02_overlay.js?v=2", "/suite/js/tour/99_init.js"];

  function loadNext() {
    var src = modules.shift();
    if (!src) return;
    var script = document.createElement("script");
    script.src = src;
    script.async = false;
    script.onload = loadNext;
    script.onerror = loadNext;
    document.head.appendChild(script);
  }

  loadNext();
})(window, document);
