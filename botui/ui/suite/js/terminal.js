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

  var termApp = {
    tabs: [],
    active: -1,
    labelSeq: 0,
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
      this.root = document.querySelector(".botcoder-terminal-container");
      this.panes = document.getElementById("xtermContainer");
      this.tabsEl = document.getElementById("botcoderTerminalTabs");
      this.findBar = document.getElementById("termFindBar");
      this.findInput = document.getElementById("termFindInput");
      this.findCount = document.getElementById("termFindCount");
      this.liveBtn = document.getElementById("termReturnLive");
      this.liveCount = document.getElementById("termLiveCount");
      this.disconnectBtn = document.getElementById("termDisconnect");
      this.reconnectBtn = document.getElementById("termReconnect");
      if (!this.panes || !this.tabsEl) return;
      if (!window.Terminal) {
        this.panes.innerHTML = '<div class="botcoder-error">' + t("terminal-library-missing", "Terminal library not found.") + "</div>";
        return;
      }
      this.bindToolbar();
      this.bindKeyboard();
      this.addTab();
      window.addEventListener("resize", function () {
        termApp.activeTab() && termApp.activeTab().fit.fit();
      });
    },

    activeTab: function () {
      return this.tabs[this.active] || null;
    },

    addTab: function () {
      if (this.tabs.length >= MAX_TABS) return;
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
        pending: 0,
        search: { query: "", matches: [], index: -1 }
      };
      this.wireTab(tab);
      this.tabs.push(tab);
      this.switchTab(index);
      this.connect(tab);
      if (window.GBTerminalTheme) {
        window.GBTerminalTheme.observe(function (nextTheme) {
          tab.term.options.theme = nextTheme;
        });
      }
      return tab;
    },

    wireTab: function (tab) {
      tab.term.onData(function (data) {
        if (tab.ws && tab.ws.readyState === WebSocket.OPEN && tab.state === "connected") {
          tab.ws.send(data);
        }
      });
      tab.term.onResize(function (size) {
        if (tab.ws && tab.ws.readyState === WebSocket.OPEN) {
          tab.ws.send("resize " + size.cols + " " + size.rows);
        }
        if (tab === termApp.activeTab()) termApp.updateStatus(size);
      });
      tab.term.onScroll(function () {
        var buffer = tab.term.buffer.active;
        if (buffer.viewportY >= buffer.baseY && tab.pending) {
          tab.pending = 0;
          termApp.updateLive();
        }
      });
    },

    focusTab: function (index) {
      var select = this.tabsEl && this.tabsEl.querySelector('.botcoder-term-tab-select[data-select="' + index + '"]');
      if (select) select.focus();
    },

    switchTab: function (index, focusTerminal) {
      if (index < 0 || index >= this.tabs.length) return;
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

    closeTab: function (index, options) {
      var tab = this.tabs[index];
      if (!tab) return;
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
          var current = self.tabs.indexOf(tab);
          if (current === -1) return;
          if (ok) self.closeTab(current, { force: true });
          else self.focusTab(current);
        });
        return;
      }
      tab.generation += 1;
      if (tab.reconnectTimer) clearTimeout(tab.reconnectTimer);
      if (tab.ws) {
        tab.intentional = true;
        try { tab.ws.close(); } catch (e) { logError(e, "terminal.close"); }
      }
      try { tab.term.dispose(); } catch (e) { logError(e, "terminal.dispose"); }
      tab.pane.remove();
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

    connect: function (tab) {
        return window.GBTerminalSession.connect(this, tab);
    },

    writeOutput: function (tab, text) {
      var buffer = tab.term.buffer.active;
      var atBottom = buffer.viewportY >= buffer.baseY;
      tab.term.write(text == null ? "" : String(text));
      if (!atBottom) {
        tab.pending += 1;
        this.updateLive();
      } else if (tab.pending) {
        tab.pending = 0;
        this.updateLive();
      }
    },

    renderTabs: function () {
      var self = this;
      this.tabsEl.innerHTML = "";
      this.tabs.forEach(function (tab, index) {
        var node = document.createElement("div");
        node.className = "botcoder-term-tab" + (index === self.active ? " active" : "") + " state-" + tab.state;
        node.dataset.tab = String(index);
        var select = document.createElement("button");
        select.type = "button";
        select.className = "botcoder-term-tab-select";
        select.setAttribute("role", "tab");
        select.setAttribute("aria-selected", index === self.active ? "true" : "false");
        select.tabIndex = index === self.active ? 0 : -1;
        select.dataset.select = String(index);
        select.title = tab.label + " — " + self.stateText(tab.state);
        var dot = document.createElement("span");
        dot.className = "botcoder-term-state-dot";
        dot.setAttribute("aria-hidden", "true");
        select.appendChild(dot);
        var label = document.createElement("span");
        label.className = "botcoder-term-tab-label";
        label.textContent = tab.label;
        select.appendChild(label);
        select.addEventListener("click", function () { self.switchTab(index); });
        select.addEventListener("keydown", function (event) {
          var next = null;
          if (event.key === "ArrowRight") next = Math.min(self.tabs.length - 1, index + 1);
          else if (event.key === "ArrowLeft") next = Math.max(0, index - 1);
          else if (event.key === "Home") next = 0;
          else if (event.key === "End") next = self.tabs.length - 1;
          if (next === null) return;
          event.preventDefault();
          self.switchTab(next, false);
          self.focusTab(next);
        });
        node.appendChild(select);
        var close = document.createElement("button");
        close.type = "button";
        close.className = "botcoder-term-tab-close";
        close.textContent = "\u00d7";
        close.setAttribute("aria-label", t("terminal-end-session", "End session and close tab") + " " + (index + 1));
        close.title = t("terminal-end-session", "End session and close tab") + " " + (index + 1);
        close.addEventListener("click", function (event) {
          event.stopPropagation();
          self.closeTab(index);
        });
        node.appendChild(close);
        self.tabsEl.appendChild(node);
      });
      if (this.tabs.length < MAX_TABS) {
        var add = document.createElement("button");
        add.type = "button";
        add.className = "botcoder-term-tab-add";
        add.id = "termNewTab";
        add.title = t("terminal-new-tab-shortcut", "New terminal (Ctrl+T)");
        add.textContent = "+";
        add.addEventListener("click", function () { self.addTab(); });
        this.tabsEl.appendChild(add);
      }
    },

    stateText: function (state) {
      if (state === "connected") return t("terminal-state-connected", "Connected");
      if (state === "connecting") return t("terminal-state-connecting", "Connecting");
      if (state === "disconnected") return t("terminal-state-disconnected", "Disconnected");
      if (state === "unavailable") return t("terminal-state-unavailable", "Unavailable");
      return t("terminal-state-error", "Error");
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
      if (this.liveBtn) this.liveBtn.disabled = !pending;
    },

    updateStatus: function (size) {
      var el = document.getElementById("termDimensions");
      if (el && size) el.textContent = size.cols + "x" + size.rows;
      var state = document.getElementById("termConnectionState");
      var tab = this.activeTab();
      if (state && tab) state.textContent = this.stateText(tab.state);
    },

    bindToolbar: function () {
      var self = this;
      var findBtn = document.getElementById("termFindToggle");
      if (findBtn) findBtn.addEventListener("click", function () { self.openFind(); });
      var prev = document.getElementById("termFindPrev");
      var next = document.getElementById("termFindNext");
      var close = document.getElementById("termFindClose");
      if (prev) prev.addEventListener("click", function () { self.stepMatch(-1); });
      if (next) next.addEventListener("click", function () { self.stepMatch(1); });
      if (close) close.addEventListener("click", function () { self.closeFind(); });
      if (this.findInput) {
        this.findInput.addEventListener("input", function () { self.runSearch(); });
        this.findInput.addEventListener("keydown", function (event) {
          if (event.key === "Enter") {
            event.preventDefault();
            self.stepMatch(event.shiftKey ? -1 : 1);
          } else if (event.key === "Escape") {
            event.preventDefault();
            self.closeFind();
          }
        });
      }
      if (this.liveBtn) this.liveBtn.addEventListener("click", function () { self.returnToLive(); });
      if (this.disconnectBtn) this.disconnectBtn.addEventListener("click", function () { self.disconnect(); });
      if (this.reconnectBtn) this.reconnectBtn.addEventListener("click", function () { self.reconnect(); });
      var clear = document.getElementById("termClear");
      if (clear) clear.addEventListener("click", function () { self.clear(); });
    },

    bindKeyboard: function () {
      var self = this;
      this.root.addEventListener("keydown", function (event) {
        var mod = event.ctrlKey || event.metaKey;
        if (mod && !event.shiftKey && (event.key === "f" || event.key === "F")) {
          event.preventDefault();
          self.openFind();
        } else if (mod && !event.shiftKey && (event.key === "t" || event.key === "T")) {
          event.preventDefault();
          self.addTab();
        } else if (mod && !event.shiftKey && (event.key === "w" || event.key === "W")) {
          event.preventDefault();
          self.closeTab(self.active);
        } else if (mod && event.shiftKey && (event.key === "d" || event.key === "D")) {
          event.preventDefault();
          self.disconnect();
        } else if (event.key === "F3") {
          event.preventDefault();
          self.stepMatch(event.shiftKey ? -1 : 1);
        }
      });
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
      if (tab.ws) {
        try { tab.ws.close(); } catch (e) { logError(e, "terminal.disconnect"); }
      }
      tab.ws = null;
      tab.term.options.disableStdin = true;
      tab.term.write("\x1b[33m" + t("terminal-disconnected-hint", "Disconnected. Input is disabled; choose Reconnect to start a new shell.") + "\x1b[0m\r\n");
      this.renderTabs();
      this.updateToolbar();
    },

    reconnect: function () {
      var tab = this.activeTab();
      if (!tab) return;
      if (tab.reconnectTimer) clearTimeout(tab.reconnectTimer);
      tab.reconnectTimer = null;
      tab.intentional = false;
      tab.attempts = 0;
      tab.term.options.disableStdin = false;
      tab.term.write("\x1b[36m" + t("terminal-reconnect-new-shell", "Starting a new shell — previous commands are not resent.") + "\x1b[0m\r\n");
      this.connect(tab);
    },

    clear: function () {
      var tab = this.activeTab();
      if (tab) tab.term.clear();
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
