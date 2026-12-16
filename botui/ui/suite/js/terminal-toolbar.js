"use strict";
/* Keyboard-first terminal toolbar (#3491): visible actions and their shortcuts.
 * Split from terminal.js so the tab/search lifecycle stays small. */
(function (window, document) {
  if (window.GBTerminalToolbar) return;

  function bind(app) {
    bindToolbar(app);
    bindKeyboard(app);
  }

  function bindToolbar(app) {
    var findBtn = document.getElementById("termFindToggle");
    if (findBtn) findBtn.addEventListener("click", function () { app.openFind(); });
    var prev = document.getElementById("termFindPrev");
    var next = document.getElementById("termFindNext");
    var close = document.getElementById("termFindClose");
    if (prev) prev.addEventListener("click", function () { app.stepMatch(-1); });
    if (next) next.addEventListener("click", function () { app.stepMatch(1); });
    if (close) close.addEventListener("click", function () { app.closeFind(); });
    if (app.findInput) {
      app.findInput.addEventListener("input", function () { app.runSearch(); });
      app.findInput.addEventListener("keydown", function (event) {
        if (event.key === "Enter") {
          event.preventDefault();
          app.stepMatch(event.shiftKey ? -1 : 1);
        } else if (event.key === "Escape") {
          event.preventDefault();
          app.closeFind();
        }
      });
    }
    if (app.liveBtn) app.liveBtn.addEventListener("click", function () { app.returnToLive(); });
    if (app.disconnectBtn) app.disconnectBtn.addEventListener("click", function () { app.disconnect(); });
    if (app.reconnectBtn) app.reconnectBtn.addEventListener("click", function () { app.reconnect(); });
    var clear = document.getElementById("termClear");
    if (clear) clear.addEventListener("click", function () { app.clear(); });
  }

  function bindKeyboard(app) {
    /* Find owns Escape while it is open: close it on the selected tab before
     * xterm can forward the key to the shell. */
    app.root.addEventListener("keydown", function (event) {
      if (event.key !== "Escape" || !app.findBar || app.findBar.hidden) return;
      event.preventDefault();
      event.stopPropagation();
      app.closeFind();
    }, true);
    app.root.addEventListener("keydown", function (event) {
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
