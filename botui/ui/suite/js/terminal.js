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

    switchTab: function (index) {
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
      tab.term.focus();
      this.updateStatus();
    },

    closeTab: function (index) {
      var tab = this.tabs[index];
      if (!tab) return;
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
        return;
      }
      if (this.active >= this.tabs.length) this.active = this.tabs.length - 1;
      this.tabs.forEach(function (item, i) { item.pane.dataset.pane = String(i); });
      this.switchTab(this.active);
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
        node.setAttribute("role", "tab");
        node.setAttribute("aria-selected", index === self.active ? "true" : "false");
        node.tabIndex = index === self.active ? 0 : -1;
        node.dataset.tab = String(index);
        node.title = tab.label + " — " + self.stateText(tab.state);
        var dot = document.createElement("span");
        dot.className = "botcoder-term-state-dot";
        dot.setAttribute("aria-hidden", "true");
        node.appendChild(dot);
        var label = document.createElement("span");
        label.className = "botcoder-term-tab-label";
        label.textContent = tab.label;
        node.appendChild(label);
        var close = document.createElement("button");
        close.type = "button";
        close.className = "botcoder-term-tab-close";
        close.textContent = "\u00d7";
        close.setAttribute("aria-label", t("terminal-close-tab", "Close tab"));
        close.setAttribute("data-i18n-aria-label", "terminal-close-tab");
        close.addEventListener("click", function (event) {
          event.stopPropagation();
          self.closeTab(index);
        });
        node.appendChild(close);
        node.addEventListener("click", function () { self.switchTab(index); });
        node.addEventListener("keydown", function (event) {
          if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            self.switchTab(index);
          } else if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
            event.preventDefault();
            self.switchTab(Math.max(0, Math.min(self.tabs.length - 1, index + (event.key === "ArrowRight" ? 1 : -1))));
          }
        });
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
      if (!this.activeTab() || !this.findBar) return;
      this.findBar.hidden = false;
      this.findInput.value = this.activeTab().search.query || "";
      this.findInput.focus();
      this.findInput.select();
      this.runSearch();
    },

    closeFind: function () {
      if (this.findBar) this.findBar.hidden = true;
      var tab = this.activeTab();
      if (tab) tab.term.focus();
    },

    syncFind: function () {
      var tab = this.activeTab();
      if (!this.findBar || !tab) return;
      this.findInput.value = tab.search.query || "";
      this.updateFindCount();
    },

    findMatches: function (tab, query) {
      var matches = [];
      if (!query) return matches;
      var buffer = tab.term.buffer.active;
      var needle = query.toLowerCase();
      for (var row = 0; row < buffer.length; row++) {
        var line = buffer.getLine(row);
        if (!line) continue;
        var text = line.translateToString(true).toLowerCase();
        var index = text.indexOf(needle);
        while (index !== -1) {
          matches.push({ row: row, col: index, len: query.length });
          index = text.indexOf(needle, index + needle.length);
        }
      }
      return matches;
    },

    runSearch: function () {
      var tab = this.activeTab();
      if (!tab || !this.findInput) return;
      tab.search.query = this.findInput.value;
      tab.search.matches = this.findMatches(tab, tab.search.query);
      tab.search.index = tab.search.matches.length ? 0 : -1;
      this.updateFindCount();
      if (tab.search.matches.length) this.gotoMatch(tab, 0);
      else tab.term.clearSelection();
    },

    stepMatch: function (delta) {
      var tab = this.activeTab();
      if (!tab || !this.findBar || this.findBar.hidden) return;
      if (!tab.search.matches.length) {
        this.runSearch();
        return;
      }
      var total = tab.search.matches.length;
      var next = (tab.search.index + delta + total) % total;
      tab.search.index = next;
      this.gotoMatch(tab, next);
      this.updateFindCount();
    },

    gotoMatch: function (tab, index) {
      var match = tab.search.matches[index];
      if (!match) return;
      tab.term.scrollToLine(Math.max(0, match.row - Math.floor(tab.term.rows / 3)));
      tab.term.select(match.col, match.row, match.len);
      if (tab === this.activeTab()) tab.term.focus();
    },

    updateFindCount: function () {
      if (!this.findCount) return;
      var tab = this.activeTab();
      if (!tab || !tab.search.query) {
        this.findCount.textContent = "0 / 0";
        return;
      }
      var total = tab.search.matches.length;
      this.findCount.textContent = total
        ? (tab.search.index + 1) + " / " + total
        : t("terminal-find-none", "No matches");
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
