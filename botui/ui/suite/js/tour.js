(function (window, document) {
  "use strict";

  if (window.GBTour) return;

  var STORAGE_PREFIX = "gb-tour:";
  var DEFAULT_VERSION = 1;
  /* A walkthrough may read the screen or open a local preview. It may never
   * send, purchase, change access or publish real content (#3606). */
  var SAFE_SAFETY = { "read-only": true, "preview": true };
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

  function versionOf(def) {
    return String((def && def.version) || DEFAULT_VERSION);
  }

  function progressStore() {
    return T.progressStore || null;
  }

  function status(appId) {
    var store = progressStore();
    return store ? store.status(appId) : null;
  }

  function progress(appId) {
    var store = progressStore();
    return store ? store.progress(appId) : null;
  }

  /* A finished walkthrough is the only status that means "done". */
  function isComplete(appId) {
    var store = progressStore();
    return store ? store.isComplete(appId) : false;
  }

  /* Automatic prompts stay quiet after any interaction; Help can still resume. */
  function isSuppressed(appId) {
    var store = progressStore();
    return store ? store.isSuppressed(appId) : false;
  }

  function statusKey(appId, def) {
    var store = progressStore();
    return store ? store.statusKey(appId, def) :
      STORAGE_PREFIX + appId + ":v" + versionOf(def);
  }

  function availability(appId) {
    var store = progressStore();
    return store ? store.availability(appId) : { ok: true, reason: "" };
  }

  /* Whether the account may use the app at all, even when it is not open yet. */
  function access(appId) {
    var store = progressStore();
    return store && typeof store.access === "function"
      ? store.access(appId)
      : { ok: true, reason: "" };
  }

  function appSpec(appId) {
    var apps = window.APPS_REGISTRY || [];
    for (var i = 0; i < apps.length; i += 1) {
      if (apps[i] && apps[i].id === appId) return apps[i];
    }
    return null;
  }

  function canSeeAdminApps() {
    var wm = window.__GBWindowManager || window.WindowManager || {};
    return typeof wm.canSeeAdminApps === "function" && wm.canSeeAdminApps();
  }

  /* A step that needs a role is never suggested or shown to another account. */
  function stepPermitted(step) {
    if (!step) return false;
    var role = step.requiresRole || step.role || (step.admin === true ? "admin" : "");
    if (role === "admin" && !canSeeAdminApps()) return false;
    if (typeof step.permitted === "function") {
      try {
        return step.permitted() !== false;
      } catch (e) {
        return false;
      }
    }
    return true;
  }

  function launchApp(appId) {
    var wm = window.WindowManager;
    if (!wm || typeof wm.launchFromMenu !== "function") return false;
    var spec = appSpec(appId);
    var hxGet = (spec && (spec.hxGet || spec.url)) || ("/suite/" + appId + "/" + appId + ".html");
    wm.launchFromMenu(appId, (spec && spec.title) || appId, hxGet);
    return true;
  }

  function mark(appId, value, detail) {
    var store = progressStore();
    if (store) store.mark(appId, value, detail);
  }

  function reset(appId) {
    var store = progressStore();
    if (store) store.reset(appId);
  }

  function translate(key, fallback, params) {
    var value = null;
    if (window.i18n && typeof window.i18n.t === "function") {
      value = window.i18n.t(key, params);
    }
    if (!value || value === key) {
      value = fallback || key;
    }
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        var pattern = new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g");
        value = value.replace(pattern, params[name]);
      });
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
    if (target.disabled === true) return null;
    if (target.getAttribute && target.getAttribute("aria-disabled") === "true") return null;
    if (typeof target.getBoundingClientRect === "function") {
      var rect = target.getBoundingClientRect();
      if (rect && rect.width === 0 && rect.height === 0) return null;
    }
    return target;
  }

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

  function suggest(appId) {
    var def = T.definitions[appId];
    if (!def || !def.steps || !def.steps.length) return null;
    var root = appRoot(appId);
    if (!root) return null;
    for (var i = 0; i < def.steps.length; i += 1) {
      var step = def.steps[i];
      if (!stepPermitted(step)) continue;
      if (!resolveTarget(step, root)) continue;
      return {
        index: i,
        title: translate(step.titleKey, step.title || ""),
        body: translate(step.bodyKey, step.body || ""),
      };
    }
    return null;
  }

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

  function isAppInFront(appId) {
    var fg = foregroundApp();
    if (!fg) return true;
    if (fg === appId) return true;
    var record = windowRecord(fg);
    return !!(record && record.ownerId === appId);
  }

  function safeValue(value) {
    return !value || SAFE_SAFETY[value] === true;
  }

  function define(appId, def) {
    if (!appId || !def || !Array.isArray(def.steps) || !def.steps.length) return false;
    if (!safeValue(def.safety)) return false;
    for (var i = 0; i < def.steps.length; i += 1) {
      if (!safeValue(def.steps[i] && def.steps[i].safety)) return false;
    }
    def.safety = def.safety || "read-only";
    T.definitions[appId] = def;
    return true;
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
    if (!waiter.force && isSuppressed(waiter.appId)) {
      removeWaiter(waiter);
      return;
    }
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

  function replaceStalePrompt(appId) {
    var prompt = T.runtime.promptState;
    if (!prompt || prompt.appId === appId) return false;
    if (typeof T.close !== "function") return false;
    T.close();
    return true;
  }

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
    if (!options.force && isSuppressed(appId)) return;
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

  function skipApp(appId) {
    var def = T.definitions[appId];
    if (!def) return false;
    var record = progress(appId);
    mark(appId, "skipped", { index: record ? record.index : 0 });
    if (typeof T.close === "function" &&
        ((T.runtime.promptState && T.runtime.promptState.appId === appId) ||
         (T.runtime.state && T.runtime.state.appId === appId))) {
      T.close();
    }
    return true;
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

  function pokeWaiters() {
    Object.keys(T.waiters).forEach(function (appId) {
      var waiter = T.waiters[appId];
      if (!waiter || waiter.done || waiter.timer) return;
      waiter.delay = 150;
      attemptWaiter(waiter);
    });
  }

  T.versionOf = versionOf;
  T.statusKey = statusKey;
  T.status = status;
  T.progress = progress;
  T.isComplete = isComplete;
  T.isSuppressed = isSuppressed;
  T.translate = translate;
  T.setupWizardOpen = setupWizardOpen;
  T.resolveTarget = resolveTarget;
  T.appRoot = appRoot;
  T.availability = availability;
  T.access = access;
  T.appSpec = appSpec;
  T.stepPermitted = stepPermitted;
  T.launchApp = launchApp;
  T.suggest = suggest;
  T.foregroundApp = foregroundApp;
  T.isAppInFront = isAppInFront;
  T.mark = mark;
  T.define = define;
  T.reset = reset;
  T.removeWaiter = removeWaiter;
  T.scheduleWaiter = scheduleWaiter;
  T.attemptWaiter = attemptWaiter;
  T.autoStart = autoStart;
  T.skipApp = skipApp;
  T.drainWaiters = drainWaiters;
  T.pokeWaiters = pokeWaiters;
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
    resume: function (appId, options) {
      var merged = options || {};
      merged.force = true;
      merged.resume = true;
      return window.GBTour.start(appId, merged);
    },
    restart: function (appId, options) {
      var merged = options || {};
      merged.force = true;
      merged.restart = true;
      return window.GBTour.start(appId, merged);
    },
    next: defer("next"),
    prev: defer("prev"),
    skip: defer("skip"),
    skipApp: function (appId) {
      if (ready || overlayReady()) return skipApp(appId);
      queue.push(["skipApp", [appId]]);
      return undefined;
    },
    close: defer("close"),
    status: status,
    progress: progress,
    isComplete: isComplete,
    isSuppressed: isSuppressed,
    availability: availability,
    access: access,
    launchApp: launchApp,
    suggest: suggest,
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

  document.addEventListener("gb-window-focus", onWindowFocus);

  var modules = ["/suite/js/tour/01_progress.js?v=2", "/suite/js/tour/02_layout.js?v=1", "/suite/js/tour/02a_launch.js?v=1", "/suite/js/tour/02_overlay.js?v=4", "/suite/js/tour/99_init.js?v=2"];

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
