"use strict";
(function (window) {
  var internals = window.__TAURI_INTERNALS__ || null;

  function invoke(command, args) {
    if (!internals || typeof internals.invoke !== "function") {
      return Promise.reject(new Error("Tauri IPC unavailable"));
    }
    return internals.invoke(command, args || {});
  }

  function label() {
    var meta = internals && internals.metadata;
    var current = meta && meta.currentWindow && meta.currentWindow.label;
    return typeof current === "string" && current ? current : "main";
  }

  function windowApi() {
    function call(command) {
      return invoke("plugin:window|" + command, { label: label() });
    }
    return {
      minimize: function () { return call("minimize"); },
      toggleMaximize: function () { return call("toggle_maximize"); },
      close: function () { return call("close"); },
      isMaximized: function () { return call("is_maximized"); }
    };
  }

  var eventApi = {
    emit: function (name, payload) {
      return invoke("plugin:event|emit", { event: name, payload: payload || {} });
    },
    listen: function (name, handler) {
      if (!internals || typeof internals.transformCallback !== "function") {
        return Promise.resolve(function () {});
      }
      return invoke("plugin:event|listen", {
        event: name,
        handler: internals.transformCallback(handler)
      });
    }
  };

  var BOOT_READY_MARKER = "\u200b\u200c\u200b";
  var bootRestoreTimer = 0;

  /* #4178 — signal boot completion without writing a fragment into the URL
   * (which leaked into the address bar, copied links and history). The splash
   * watcher reads this invisible zero-width-only title marker and JS restores
   * the title shortly after the splash closes. */
  function signalBootReady() {
    if (!(window.__TAURI_INTERNALS__ || (window.GBTAURI && window.GBTAURI.available))) {
      return false;
    }
    try {
      if (window.history && typeof window.history.replaceState === "function" &&
          window.location.hash === "#gb-boot-ready") {
        window.history.replaceState(
          window.history.state || null,
          "",
          window.location.pathname + window.location.search
        );
      }
      var base = String(document.title || "");
      if (base.indexOf(BOOT_READY_MARKER) < 0) {
        document.title = base + BOOT_READY_MARKER;
      }
      if (bootRestoreTimer) window.clearTimeout(bootRestoreTimer);
      bootRestoreTimer = window.setTimeout(function () {
        document.title = String(document.title || "").split(BOOT_READY_MARKER).join("");
        bootRestoreTimer = 0;
      }, 2500);
      return true;
    } catch (error) {
      return false;
    }
  }

  window.GBTAURI = Object.freeze({
    available: !!internals,
    invoke: invoke,
    event: eventApi,
    window: { getCurrentWindow: windowApi },
    signalBootReady: signalBootReady
  });
})(window);
