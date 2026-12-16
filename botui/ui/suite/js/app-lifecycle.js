"use strict";

(function () {
  var registry = {};
  var instances = {};

  function bucket(appId) {
    if (!registry[appId]) {
      registry[appId] = { intervals: [], timeouts: [], sockets: [], cleanups: [] };
    }
    return registry[appId];
  }

  function cleanup(appId) {
    var b = bucket(appId);
    b.intervals.forEach(clearInterval);
    b.timeouts.forEach(clearTimeout);
    b.sockets.forEach(function (ws) {
      try { ws.close(); } catch (e) { window.gbLogError ? gbLogError(e, "cleanup") : console.error("cleanup", e); }
    });
    b.cleanups.forEach(function (fn) {
      try { fn(); } catch (e) { window.gbLogError ? gbLogError(e, "cleanup") : console.error("cleanup", e); }
    });
    registry[appId] = { intervals: [], timeouts: [], sockets: [], cleanups: [] };
  }

  function instanceBucket(instanceKey) {
    if (!instances[instanceKey]) instances[instanceKey] = { cleanups: [] };
    return instances[instanceKey];
  }

  function disposeInstance(instanceKey) {
    var b = instances[instanceKey];
    if (!b) return;
    var cleanups = b.cleanups.slice();
    delete instances[instanceKey];
    cleanups.forEach(function (fn) {
      try { fn(); } catch (e) {
        window.gbLogError ? gbLogError(e, "disposeInstance") : console.error("disposeInstance", e);
      }
    });
  }

  function windowFor(node) {
    if (node && typeof node.closest === "function") {
      return node.closest(".window-element, .window-element-glass, .window");
    }
    var script = document.currentScript;
    if (script && typeof script.closest === "function") {
      return script.closest(".window-element, .window-element-glass, .window");
    }
    return null;
  }

  function instanceId(node) {
    var win = windowFor(node);
    return win && win.id ? String(win.id).replace(/^window-/, "") : "";
  }

  if (!window.__gbLifecycleCloseBound) {
    window.__gbLifecycleCloseBound = true;
    document.addEventListener("gb-window-close", function (event) {
      var id = event && event.detail && event.detail.id;
      if (!id) return;
      // #3671 — instance disposers are keyed by the exact window id, so closing
      // one instance of an app never tears down a sibling instance.
      disposeInstance(id);
      Object.keys(registry).forEach(function (appId) {
        if (appId === id || id.indexOf(appId + "-") === 0) cleanup(appId);
      });
    });
  }

  window.GBAppLifecycle = {
    begin: function (appId) {
      cleanup(appId);
      var root = document.querySelector(".gb-app");
      if (root && !root.dataset.gbApp) root.dataset.gbApp = appId;
      return bucket(appId);
    },
    interval: function (appId, fn, ms) {
      var t = setInterval(fn, ms);
      bucket(appId).intervals.push(t);
      return t;
    },
    timeout: function (appId, fn, ms) {
      var t = setTimeout(fn, ms);
      bucket(appId).timeouts.push(t);
      return t;
    },
    socket: function (appId, ws) {
      bucket(appId).sockets.push(ws);
      return ws;
    },
    onCleanup: function (appId, fn) {
      bucket(appId).cleanups.push(fn);
    },
    // #3671 — instance-scoped cleanup. The key is the window id (for example
    // `tasks` or `tasks-lx9k2-17`), so two windows of the same app never share
    // a disposer registry. Returns an unsubscribe function for idempotent
    // re-arming inside one open window.
    onDispose: function (instanceKey, fn) {
      if (!instanceKey || typeof fn !== "function") return function () {};
      var b = instanceBucket(instanceKey);
      if (b.cleanups.indexOf(fn) === -1) b.cleanups.push(fn);
      return function () {
        var index = b.cleanups.indexOf(fn);
        if (index !== -1) b.cleanups.splice(index, 1);
      };
    },
    offDispose: function (instanceKey, fn) {
      var b = instances[instanceKey];
      if (!b) return;
      var index = b.cleanups.indexOf(fn);
      if (index !== -1) b.cleanups.splice(index, 1);
      if (!b.cleanups.length) delete instances[instanceKey];
    },
    dispose: function (instanceKey) {
      disposeInstance(instanceKey);
    },
    disposeInstance: disposeInstance,
    instanceId: instanceId,
    hostInstance: function () {
      return instanceId();
    },
    end: function (appId) {
      cleanup(appId);
    },
    announce: function (message) {
      var el = document.getElementById("gb-sr-live");
      if (!el) {
        el = document.createElement("div");
        el.id = "gb-sr-live";
        el.className = "gb-sr-status";
        el.setAttribute("role", "status");
        el.setAttribute("aria-live", "polite");
        el.setAttribute("aria-atomic", "true");
        document.body.appendChild(el);
      }
      if (el.textContent !== message) {
        el.textContent = "";
      }
      el.textContent = message;
    },
    setState: function (stateName, message) {
      var roots = document.querySelectorAll(".gb-app");
      for (var i = 0; i < roots.length; i++) {
        if (stateName) {
          roots[i].setAttribute("data-gb-state", stateName);
        } else {
          roots[i].removeAttribute("data-gb-state");
        }
        var msgEl = roots[i].querySelector(".gb-state.is-active .gb-state-msg");
        if (msgEl && message !== undefined) msgEl.textContent = message;
        if (!stateName && message !== undefined) {
          var loadingMsgs = roots[i].querySelectorAll(
            ".gb-state-loading .gb-state-msg, .gb-state.is-loading .gb-state-msg"
          );
          for (var j = 0; j < loadingMsgs.length; j++) {
            loadingMsgs[j].textContent = message;
          }
        }
      }
      if (message) window.GBAppLifecycle.announce(message);
    },
  };
})();
