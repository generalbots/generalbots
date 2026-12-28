"use strict";
/* Desktop terminal: keyboard-first tabs, find, live-output return and an
 * explicit disconnect that is separate from closing a tab (#3491). */
(function (window, document) {
  var MAX_TABS = 10;
  var SCROLLBACK = 10000;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    text = text == null ? "" : String(text);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function logError(err, where) {
    if (window.gbLogError) window.gbLogError(err, where);
    else console.error(where, err);
  }

  function newLineCount(text) {
    var value = text == null ? "" : String(text);
    if (!value) return 0;
    var breaks = value.split("\n").length - 1;
    return breaks > 0 ? breaks : 1;
  }

  function findRoot() {
    var script = document.currentScript;
    var scope = script && typeof script.closest === "function"
      ? script.closest('[id^="window-body-"]') : null;
    if (scope && typeof scope.querySelector === "function") {
      var scoped = scope.querySelector(".botcoder-terminal-container");
      if (scoped) return scoped;
    }
    return document.querySelector(".botcoder-terminal-container");
  }

  function findById(root, id) {
    if (root && typeof root.querySelector === "function") {
      var scoped = root.querySelector("#" + id);
      if (scoped) return scoped;
    }
    return document.getElementById(id);
  }

  function disposeTab(tab) {
    if (!tab || tab.disposed) return;
    tab.disposed = true;
    tab.generation += 1;
    tab.intentional = true;
    if (tab.reconnectTimer) clearTimeout(tab.reconnectTimer);
    tab.reconnectTimer = null;
    if (tab.themeDispose) {
      try { tab.themeDispose(); } catch (e) { logError(e, "terminal.theme.dispose"); }
      tab.themeDispose = null;
    }
    if (window.GBTerminalSession && typeof window.GBTerminalSession.release === "function") window.GBTerminalSession.release(tab);
    if (tab.ws) {
      var ws = tab.ws;
      tab.ws = null;
      try { ws.close(); } catch (e) { logError(e, "terminal.close"); }
    }
    try { tab.term.dispose(); } catch (e) { logError(e, "terminal.dispose"); }
    if (tab.pane) {
      if (typeof tab.pane.remove === "function") tab.pane.remove();
      else if (tab.pane.parentNode) tab.pane.parentNode.removeChild(tab.pane);
    }
  }

  var termApp = {
    tabs: [],
    active: -1,
    labelSeq: 0,
    maxTabs: 10,
    disposed: false,
    instanceKey: "",
    resizeHandler: null,
    toolbarCleanup: null,
    container: null,
    root: null,
    panes: null,
    tabsEl: null,
    findBar: null,
    findInput: null,
    findCount: null,
    liveBtn: null,
    liveCount: null,
    disconnectBtn: null,
    reconnectBtn: null,

    init: function () {
      var self = this;
      this.root = findRoot();
      if (!this.root) return;
      this.panes = findById(this.root, "xtermContainer");
      this.tabsEl = findById(this.root, "botcoderTerminalTabs");
      this.findBar = findById(this.root, "termFindBar");
      this.findInput = findById(this.root, "termFindInput");
      this.findCount = findById(this.root, "termFindCount");
      this.liveBtn = findById(this.root, "termReturnLive");
      this.liveCount = findById(this.root, "termLiveCount");
      this.disconnectBtn = findById(this.root, "termDisconnect");
      this.reconnectBtn = findById(this.root, "termReconnect");
      if (!this.panes || !this.tabsEl) return;
      if (!window.Terminal) {
        this.panes.innerHTML = '<div class="botcoder-error">' + t("terminal-library-missing", "Terminal library not found.") + "</div>";
        return;
      }
      if (window.GBTerminalToolbar) {
        var cleanup = window.GBTerminalToolbar.bind(this);
        if (typeof cleanup === "function") this.toolbarCleanup = cleanup;
      }
      this.addTab();
      this.resizeHandler = function () {
        if (self.disposed) return;
        var tab = self.activeTab();
        if (tab && !tab.disposed && tab.fit) {
          try { tab.fit.fit(); } catch (e) { logError(e, "terminal.fit"); }
        }
      };
      window.addEventListener("resize", this.resizeHandler);
      if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function") {
        var key = typeof window.GBAppLifecycle.instanceId === "function"
          ? window.GBAppLifecycle.instanceId(this.root) || "terminal"
          : "terminal";
        this.instanceKey = key;
        window.GBAppLifecycle.onDispose(key, function () { self.dispose(); });
      }
    },
    activeTab: function () {
      return this.tabs[this.active] || null;
    },
    addTab: function () {
      if (this.disposed || this.tabs.length >= MAX_TABS) return;
      var index = this.tabs.length;
      this.labelSeq += 1;
      var pane = document.createElement("div");
      pane.className = "botcoder-term-pane";
      pane.dataset.pane = String(index);
      this.panes.appendChild(pane);
      var term = new window.Terminal(Object.assign({
        fontSize: 13,
        cursorBlink: true,
        cursorStyle: "block",
        allowProposedApi: true,
        scrollback: SCROLLBACK
      }, window.GBTerminalTheme
        ? { theme: window.GBTerminalTheme.theme(), fontFamily: window.GBTerminalTheme.fontFamily() }
        : { fontFamily: "ui-monospace, Consolas, monospace" }));
      term.open(pane);
      var fit = null;
      if (window.FitAddon) {
        fit = new window.FitAddon.FitAddon();
        term.loadAddon(fit);
      }
      var tab = {
        id: "term-" + Date.now() + "-" + Math.random().toString(36).slice(2, 9),
        label: t("terminal-tab-label", "Terminal {number}", { number: this.labelSeq }),
        term: term,
        fit: fit,
        pane: pane,
        ws: null,
        sessionId: null,
        containerName: "",
        state: "connecting",
        generation: 0,
        attempts: 0,
        reconnectTimer: null,
        themeDispose: null,
        disposed: false,
        pending: 0,
        search: { query: "", matches: [], index: -1 }
      };
      this.wireTab(tab);
      this.tabs.push(tab);
      this.switchTab(index);
      this.connect(tab);
      if (window.GBTerminalTheme) {
        var disposeTheme = window.GBTerminalTheme.observe(function (nextTheme) {
          if (tab.disposed) return;
          tab.term.options.theme = nextTheme;
        });
        if (typeof disposeTheme === "function") tab.themeDispose = disposeTheme;
      }
      return tab;
    },
    wireTab: function (tab) {
      tab.term.onData(function (data) {
        if (tab.disposed) return;
        if (tab.state === "connected" && tab.ws && tab.ws.readyState === WebSocket.OPEN) {
          tab.ws.send(data);
        }
      });
      tab.term.onResize(function (size) {
        if (tab.disposed) return;
        if (tab.ws && tab.ws.readyState === WebSocket.OPEN) {
          tab.ws.send("resize " + size.cols + " " + size.rows);
        }
        if (tab === termApp.activeTab()) termApp.updateStatus(size);
      });
      tab.term.onScroll(function () {
        if (tab.disposed) return;
        var buffer = tab.term.buffer.active;
        if (buffer.viewportY >= buffer.baseY) tab.pending = 0;
        if (tab === termApp.activeTab()) termApp.updateLive();
      });
    },
    focusTab: function (index) {
      var select = this.tabsEl && this.tabsEl.querySelector('.botcoder-term-tab-select[data-select="' + index + '"]');
      if (select) select.focus();
    },
    switchTab: function (index, focusTerminal) {
      if (this.disposed || index < 0 || index >= this.tabs.length) return;
      this.tabs.forEach(function (tab, i) {
        tab.pane.classList.toggle("active", i === index);
      });
      this.active = index;
      var tab = this.tabs[index];
      if (tab.fit) {
        try { tab.fit.fit(); } catch (e) { logError(e, "terminal.fit"); }
      }
      this.renderTabs();
      this.syncFind();
      this.updateToolbar();
      if (focusTerminal !== false) tab.term.focus();
      this.updateStatus();
    },
    switchRelativeTab: function (delta) {
      if (!this.tabs.length) return;
      var next = (this.active + delta) % this.tabs.length;
      if (next < 0) next += this.tabs.length;
      this.switchTab(next);
    },
    /* #3597 — closing an active session is guarded; cancel keeps the tab,
     * its scrollback and focus untouched. Disconnect remains a separate action. */
    closeTab: function (index, options) {
      if (this.disposed) return;
      var tab = this.tabs[index];
      if (!tab || tab.disposed) return;
      var force = !!(options && options.force);
      var guarded = !force && (tab.state === "connected" || tab.state === "connecting");
      if (guarded && window.GBModal && typeof window.GBModal.confirm === "function") {
        var self = this;
        window.GBModal.confirm(
          t("terminal-close-tab-confirm", "Close this tab and end its shell session? Its output will be discarded."),
          {
            title: t("terminal-close-tab-confirm-title", "Close terminal tab"),
            confirmLabel: t("terminal-close-tab", "Close tab"),
            cancelLabel: t("modal-cancel", "Cancel"),
            destructive: true
          }
        ).then(function (ok) {
          if (!ok || self.disposed || tab.disposed) return;
          var current = self.tabs.indexOf(tab);
          if (current !== -1) self.closeTab(current, { force: true });
        });
        return;
      }
      this.removeTab(index);
    },
    removeTab: function (index) {
      if (this.disposed) return;
      var tab = this.tabs[index];
      if (!tab) return;
      disposeTab(tab);
      this.tabs.splice(index, 1);
      if (!this.tabs.length) {
        this.active = -1;
        this.addTab();
        this.focusTab(0);
        return;
      }
      if (index < this.active) this.active -= 1;
      if (this.active >= this.tabs.length) this.active = this.tabs.length - 1;
      if (this.active < 0) this.active = 0;
      this.tabs.forEach(function (item, i) { item.pane.dataset.pane = String(i); });
      this.switchTab(this.active, false);
      this.focusTab(Math.min(index, this.tabs.length - 1));
    },
    /* Full window teardown: invalidate pending connects/reconnects, release
     * sockets, timers, listeners and xterm once, and never add a replacement. */
    dispose: function () {
      if (this.disposed) return;
      this.disposed = true;
      if (this.toolbarCleanup) {
        try { this.toolbarCleanup(); } catch (e) { logError(e, "terminal.toolbar.dispose"); }
        this.toolbarCleanup = null;
      }
      if (this.resizeHandler) {
        if (typeof window.removeEventListener === "function") {
          window.removeEventListener("resize", this.resizeHandler);
        }
        this.resizeHandler = null;
      }
      var tabs = this.tabs.slice();
      this.tabs = [];
      this.active = -1;
      tabs.forEach(disposeTab);
    },
    connect: function (tab) {
        return window.GBTerminalSession.connect(this, tab);
    },
    writeOutput: function (tab, text) {
      var buffer = tab.term.buffer.active;
      var atBottom = buffer.viewportY >= buffer.baseY;
      tab.term.write(text == null ? "" : String(text));
      if (!atBottom) {
        tab.pending += newLineCount(text);
        this.updateLive();
      } else if (tab.pending) {
        tab.pending = 0;
        this.updateLive();
      }
    },
    renderTabs: function () {
      window.GBTerminalTabsView.render(this);
    },
    stateText: function (state) {
      return window.GBTerminalTabsView.stateText(state);
    },
    updateToolbar: function () {
      var tab = this.activeTab();
      var canDisconnect = !!tab && (tab.state === "connected" || tab.state === "connecting");
      var canReconnect = !!tab && (tab.state === "disconnected" || tab.state === "error" || tab.state === "unavailable");
      if (this.disconnectBtn) this.disconnectBtn.hidden = !canDisconnect;
      if (this.reconnectBtn) this.reconnectBtn.hidden = !canReconnect;
      this.updateLive();
      this.updateStatus();
    },
    updateLive: function () {
      var tab = this.activeTab();
      var pending = tab ? tab.pending : 0;
      if (this.liveCount) {
        this.liveCount.textContent = pending
          ? t("terminal-new-lines", "{count} new", { count: pending })
          : "";
        this.liveCount.hidden = !pending;
      }
      // Find can scroll back even when the shell is idle.
      var buffer = tab && tab.term.buffer.active;
      if (this.liveBtn) this.liveBtn.disabled = !pending && !(buffer && buffer.viewportY < buffer.baseY);
    },
    updateStatus: function (size) {
      var tab = this.activeTab();
      var el = findById(this.root, "termDimensions");
      if (el) {
        var dims = size || (tab && tab.term && typeof tab.term.cols === "number"
          ? { cols: tab.term.cols, rows: tab.term.rows } : null);
        if (dims) el.textContent = dims.cols + "x" + dims.rows;
      }
      var state = findById(this.root, "termConnectionState");
      if (state && tab) state.textContent = this.stateText(tab.state);
    },
    openFind: function () {
      window.GBTerminalFind.open(this);
    },
    closeFind: function () {
      window.GBTerminalFind.close(this);
    },
    syncFind: function () {
      window.GBTerminalFind.sync(this);
    },
    findMatches: function (tab, query) {
      return window.GBTerminalFind.matches(this, tab, query);
    },
    runSearch: function () {
      window.GBTerminalFind.run(this);
    },
    stepMatch: function (delta) {
      window.GBTerminalFind.step(this, delta);
    },
    gotoMatch: function (tab, index) {
      window.GBTerminalFind.goto(this, tab, index);
    },
    updateFindCount: function () {
      window.GBTerminalFind.updateCount(this);
    },
    returnToLive: function () {
      var tab = this.activeTab();
      if (!tab) return;
      tab.pending = 0;
      tab.term.scrollToBottom();
      tab.term.focus();
      this.updateLive();
    },
    disconnect: function (index) {
      var tab = typeof index === "number" ? this.tabs[index] : this.activeTab();
      if (!tab) return;
      tab.generation += 1;
      tab.intentional = true;
      tab.state = "disconnected";
      if (tab.reconnectTimer) clearTimeout(tab.reconnectTimer);
      tab.reconnectTimer = null;
      if (window.GBTerminalSession && typeof window.GBTerminalSession.release === "function") window.GBTerminalSession.release(tab);
      if (tab.ws) {
        var ws = tab.ws;
        tab.ws = null;
        ws.onopen = ws.onmessage = ws.onerror = ws.onclose = null;
        try { ws.close(); } catch (e) { logError(e, "terminal.disconnect"); }
      }
      tab.term.options.disableStdin = true;
      tab.term.write("\x1b[33m" + t("terminal-disconnected-hint", "Disconnected. Input is disabled; choose Reconnect to start a new shell.") + "\x1b[0m\r\n");
      this.renderTabs();
      this.updateToolbar();
      if (tab === this.activeTab() && this.reconnectBtn && !this.reconnectBtn.hidden) {
        this.reconnectBtn.focus();
      }
    },
    reconnect: function () {
      var tab = this.activeTab();
      if (!tab) return;
      if (tab.reconnectTimer) clearTimeout(tab.reconnectTimer);
      tab.reconnectTimer = null;
      tab.intentional = false;
      tab.attempts = 0;
      tab.term.options.disableStdin = true;
      tab.term.write("\x1b[36m" + t("terminal-reconnect-new-shell", "Starting a new shell — previous commands are not resent.") + "\x1b[0m\r\n");
      this.connect(tab);
    },
    clear: function () {
      var tab = this.activeTab();
      if (!tab) return;
      tab.term.clear();
      tab.term.focus();
    }
  };

  window.botCoderTerminal = {
    newTerminal: function () { termApp.addTab(); },
    closeTerminal: function () { termApp.closeTab(termApp.active); },
    clearTerminal: function () { termApp.clear(); },
    reconnect: function () { termApp.reconnect(); },
    disconnect: function () { termApp.disconnect(); },
    find: function () { termApp.openFind(); },
    addTab: function () { termApp.addTab(); },
    switchTab: function (index) { termApp.switchTab(index); },
    closeTab: function (index) { termApp.closeTab(index); }
  };
  window.GBTerminalTabs = termApp;

  function boot() { termApp.init(); }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
})(window, document);
