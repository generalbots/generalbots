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

  window.GBTAURI = Object.freeze({
    available: !!internals,
    invoke: invoke,
    event: eventApi,
    window: { getCurrentWindow: windowApi }
  });
})(window);
