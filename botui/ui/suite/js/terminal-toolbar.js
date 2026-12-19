"use strict";
/* Keyboard-first terminal toolbar (#3491): visible actions and their shortcuts.
 * Split from terminal.js so the tab/search lifecycle stays small. */
(function (window, document) {
  if (window.GBTerminalToolbar) return;

  function bind(app) {
    var listeners = [];
    function listen(target, type, fn, capture) {
      if (!target || typeof target.addEventListener !== "function") return;
      target.addEventListener(type, fn, capture);
      listeners.push([target, type, fn, capture]);
    }
    bindToolbar(app, listen);
    bindKeyboard(app, listen);
    return function unbind() {
      listeners.forEach(function (entry) {
        var target = entry[0];
        if (target && typeof target.removeEventListener === "function") {
          target.removeEventListener(entry[1], entry[2], entry[3]);
        }
      });
      listeners.length = 0;
    };
  }

  function el(app, id) {
    if (app.root && typeof app.root.querySelector === "function") {
      var scoped = app.root.querySelector("#" + id);
      if (scoped) return scoped;
    }
    return document.getElementById(id);
  }

  function bindToolbar(app, listen) {
    var findBtn = el(app, "termFindToggle");
    if (findBtn) listen(findBtn, "click", function () { app.openFind(); });
    var prev = el(app, "termFindPrev");
    var next = el(app, "termFindNext");
    var close = el(app, "termFindClose");
    if (prev) listen(prev, "click", function () { app.stepMatch(-1); });
    if (next) listen(next, "click", function () { app.stepMatch(1); });
    if (close) listen(close, "click", function () { app.closeFind(); });
    if (app.findInput) {
      listen(app.findInput, "input", function () { app.runSearch(); });
      listen(app.findInput, "keydown", function (event) {
        if (event.key === "Enter") {
          event.preventDefault();
          app.stepMatch(event.shiftKey ? -1 : 1);
        } else if (event.key === "Escape") {
          event.preventDefault();
          app.closeFind();
        }
      });
    }
    if (app.liveBtn) listen(app.liveBtn, "click", function () { app.returnToLive(); });
    if (app.disconnectBtn) listen(app.disconnectBtn, "click", function () { app.disconnect(); });
    if (app.reconnectBtn) listen(app.reconnectBtn, "click", function () { app.reconnect(); });
    var clear = el(app, "termClear");
    if (clear) listen(clear, "click", function () { app.clear(); });
  }

  function bindKeyboard(app, listen) {
    /* Find owns Escape while it is open: close it on the selected tab before
     * xterm can forward the key to the shell. */
    listen(app.root, "keydown", function (event) {
      if (event.key !== "Escape" || !app.findBar || app.findBar.hidden) return;
      event.preventDefault();
      event.stopPropagation();
      app.closeFind();
    }, true);
    listen(app.root, "keydown", function (event) {
      var mod = event.ctrlKey || event.metaKey;
      var key = event.key;
      if (mod && !event.shiftKey && (key === "f" || key === "F")) {
        event.preventDefault();
        app.openFind();
      } else if (mod && !event.shiftKey && (key === "t" || key === "T")) {
        event.preventDefault();
        app.addTab();
      } else if (mod && !event.shiftKey && (key === "w" || key === "W")) {
        event.preventDefault();
        app.closeTab(app.active);
      } else if (mod && event.shiftKey && (key === "d" || key === "D")) {
        event.preventDefault();
        app.disconnect();
      } else if (mod && key === "PageDown") {
        event.preventDefault();
        app.switchRelativeTab(1);
      } else if (mod && key === "PageUp") {
        event.preventDefault();
        app.switchRelativeTab(-1);
      } else if (mod && event.shiftKey && (key === "e" || key === "E")) {
        event.preventDefault();
        app.returnToLive();
      } else if (key === "F3") {
        event.preventDefault();
        app.stepMatch(event.shiftKey ? -1 : 1);
      }
    });
  }

  window.GBTerminalToolbar = { bind: bind };
})(window, document);
