(function (window) {
  "use strict";
  var WM = window.__GBWindowManager;
  if (!WM) return;
  var WindowManager = WM.WindowManager;
  var SWITCHER_ID = "gb-app-switcher";
  // The desktop rect in front of the temporary sheet. 03_window_chrome keeps
  // its own copy after a phone resize; this map catches the same moment for
  // compact windows and is cleared again when the split returns.
  var desktopStyles = new WeakMap();

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function appTitle(manager, id) {
    var rec = manager.openWindows.find(function (w) { return w.id === id; });
    return (rec && rec.title) || id;
  }

  /*
   * #3741 — a phone (or a landscape window with no room for two panes) keeps
   * one app active. The other windows stay mounted but parked, and a fixed
   * switcher inside the viewport brings them back without losing their state.
   * Widening restores every saved rect, so the previous split returns.
   */
  WM.defineMethods(WindowManager.prototype, {
    _compactLimits() {
      return WM.LAYOUT_LIMITS || {
        divider: 8,
        minPaneWidth: 300,
        minPaneHeight: 360,
        appMinimums: {},
      };
    },

    _paneMinimum(id) {
      var limits = this._compactLimits();
      var base = typeof this._windowAppId === "function"
        ? this._windowAppId(id)
        : String(id || "").split("-")[0];
      var table = limits.appMinimums || {};
      var entry = table[base] || {};
      return {
        width: Number(entry.width) || limits.minPaneWidth || 300,
        height: Number(entry.height) || limits.minPaneHeight || 360,
      };
    },

    _compactCandidates() {
      return this.openWindows.filter(function (rec) {
        if (!rec || !rec.id || rec.tool) return false;
        if (rec.isMinimized || rec.isMaximized || rec.isFullscreen) return false;
        return !!document.getElementById("window-" + rec.id);
      }).map(function (rec) { return rec.id; });
    },

    _pairFits(a, b, bounds) {
      var A = this._paneMinimum(a);
      var B = this._paneMinimum(b);
      var limits = this._compactLimits();
      var divider = limits.divider || 8;
      var spaceW = Math.max(0, bounds.width - bounds.margin * 2);
      var spaceH = Math.max(0, bounds.height);
      var side = spaceW >= A.width + B.width + divider &&
        spaceH >= Math.max(A.height, B.height);
      var stack = spaceH >= A.height + B.height + divider &&
        spaceW >= Math.max(A.width, B.width);
      return side || stack;
    },

    _compactCapacity(ids) {
      if (!ids || ids.length < 2) return false;
      var bounds = this._viewportBounds();
      for (var i = 0; i < ids.length; i += 1) {
        for (var j = i + 1; j < ids.length; j += 1) {
          if (this._pairFits(ids[i], ids[j], bounds)) return true;
        }
      }
      return false;
    },

    _shouldCompact(ids) {
      if (!ids || ids.length < 2) return false;
      // Phone/tablet defaults to one active app even when two narrow panes
      // would technically fit: the sheet header, status bar and keyboard need
      // the same width as the app body.
      if (typeof this._isSheetMode === "function" && this._isSheetMode()) return true;
      return !this._compactCapacity(ids);
    },

    _desktopStyleSnapshot(el) {
      return el ? (desktopStyles.get(el) || null) : null;
    },

    _captureWindowStyle(id) {
      var el = document.getElementById("window-" + id);
      if (!el) return null;
      var saved = this._desktopStyleSnapshot(el);
      var style = el.style || {};
      return {
        left: (saved && saved.left) || style.left || "",
        top: (saved && saved.top) || style.top || "",
        width: (saved && saved.width) || style.width || "",
        height: (saved && saved.height) || style.height || "",
        maxWidth: (saved && saved.maxWidth) || style.maxWidth || "",
        maxHeight: (saved && saved.maxHeight) || style.maxHeight || "",
        borderRadius: (saved && saved.borderRadius) || style.borderRadius || "",
        display: style.display || "",
        zIndex: style.zIndex || "",
      };
    },

    _applyWindowStyle(el, style) {
      if (!el || !style) return;
      ["left", "top", "width", "height", "maxWidth", "maxHeight",
        "borderRadius", "display", "zIndex"].forEach(function (key) {
        if (style[key] !== undefined && style[key] !== null) {
          el.style[key] = style[key];
        }
      });
    },

    _restoreCompactWindow(id) {
      var state = this._compactLayout;
      var el = document.getElementById("window-" + id);
      if (!el) return;
      if (state && state.styles && state.styles[id]) {
        this._applyWindowStyle(el, state.styles[id]);
      }
      el.classList.remove("gb-window-parked");
      el.classList.remove("gb-window-sheet");
      el.removeAttribute("aria-hidden");
      el.inert = false;
    },

    _applyCompactSheet(id) {
      var el = document.getElementById("window-" + id);
      if (!el) return;
      var b = this._viewportBounds();
      /* #4144 — a phone sheet is edge-to-edge: the viewport bounds already
         exclude the taskbar, and the app switcher floats over the scroll
         surface, so neither a margin nor a switcher reserve shrinks the frame. */
      var sheetWidth = Math.max(160, b.width);
      var sheetHeight = Math.max(160, Math.floor(b.height + b.margin * 2));
      el.classList.add("gb-window-sheet");
      el.style.left = "0px";
      el.style.top = "0px";
      el.style.width = sheetWidth + "px";
      el.style.height = sheetHeight + "px";
      el.style.maxWidth = sheetWidth + "px";
      el.style.maxHeight = sheetHeight + "px";
      try {
        document.documentElement.style.setProperty(
          "--gb-usable-height", sheetHeight + "px");
      } catch (e) {
      }
      if (typeof this._syncWindowWidthState === "function") {
        this._syncWindowWidthState(id);
      }
    },

    _parkCompactWindow(id) {
      var el = document.getElementById("window-" + id);
      if (!el) return;
      el.style.display = "none";
      el.classList.add("gb-window-parked");
      el.setAttribute("aria-hidden", "true");
      el.inert = true;
    },

    _showCompactWindow(id) {
      var el = document.getElementById("window-" + id);
      if (!el) return;
      el.style.display = "flex";
      el.classList.remove("gb-window-parked");
      el.removeAttribute("aria-hidden");
      el.inert = false;
      this._applyCompactSheet(id);
    },

    _enterCompactLayout(ids, activeId) {
      var state = this._compactLayout || { ids: [], styles: {}, activeId: null };
      var self = this;
      ids.forEach(function (id) {
        if (!state.styles[id]) state.styles[id] = self._captureWindowStyle(id);
      });
      state.ids.forEach(function (id) {
        if (ids.indexOf(id) === -1) self._restoreCompactWindow(id);
      });
      state.ids = ids.slice();
      state.activeId = ids.indexOf(activeId) === -1 ? ids[0] : activeId;
      this._compactLayout = state;
      if (document.documentElement && document.documentElement.dataset) {
        document.documentElement.dataset.gbLayout = "single";
      }
      if (document.body && document.body.classList) {
        document.body.classList.add("gb-layout-single");
      }
      ids.forEach(function (id) {
        if (id === state.activeId) self._showCompactWindow(id);
        else self._parkCompactWindow(id);
      });
      this._updateCompactSwitcher();
    },

    _exitCompactLayout() {
      var state = this._compactLayout;
      if (!state) return;
      var self = this;
      state.ids.forEach(function (id) {
        var el = document.getElementById("window-" + id);
        self._restoreCompactWindow(id);
        if (el) desktopStyles.delete(el);
      });
      this._compactLayout = null;
      if (document.documentElement && document.documentElement.dataset) {
        delete document.documentElement.dataset.gbLayout;
      }
      if (document.body && document.body.classList) {
        document.body.classList.remove("gb-layout-single");
      }
      var switcher = document.getElementById(SWITCHER_ID);
      if (switcher && switcher.parentNode) switcher.parentNode.removeChild(switcher);
    },

    _syncCompactLayout() {
      var ids = this._compactCandidates();
      var state = this._compactLayout;
      if (state && !this._shouldCompact(ids)) {
        this._exitCompactLayout();
        return;
      }
      if (!this._shouldCompact(ids)) return;
      var active = ids.indexOf(this.activeWindowId) === -1
        ? ids[0]
        : this.activeWindowId;
      this._enterCompactLayout(ids, active);
    },

    _isCompactLayout() {
      return !!this._compactLayout;
    },

    _activateCompactWindow(id, opts) {
      var state = this._compactLayout;
      if (!state || state.ids.indexOf(id) === -1) return false;
      state.activeId = id;
      var self = this;
      state.ids.forEach(function (otherId) {
        if (otherId === id) self._showCompactWindow(otherId);
        else self._parkCompactWindow(otherId);
      });
      this._updateCompactSwitcher();
      if (!opts || opts.focus !== false) this.focus(id);
      return true;
    },

    _updateCompactSwitcher() {
      var state = this._compactLayout;
      if (!state) return;
      var host = document.getElementById(SWITCHER_ID);
      if (!host) {
        host = document.createElement("div");
        host.id = SWITCHER_ID;
        host.className = "gb-app-switcher";
        host.setAttribute("role", "tablist");
        host.setAttribute("aria-label", t("window-switcher-label", "Open apps"));
        document.body.appendChild(host);
      }
      while (host.children && host.children.length) {
        host.removeChild(host.children[0]);
      }
      var activeTitle = appTitle(this, state.activeId);
      var status = document.createElement("span");
      status.className = "gb-app-switcher-status";
      status.setAttribute("role", "status");
      status.setAttribute("aria-live", "polite");
      status.textContent = t("window-switcher-showing", "Showing {app}", { app: activeTitle });
      host.appendChild(status);
      var self = this;
      state.ids.forEach(function (id) {
        var title = appTitle(self, id);
        var button = document.createElement("button");
        button.type = "button";
        button.className = "gb-app-switcher-btn";
        button.setAttribute("role", "tab");
        button.setAttribute("data-app-id", id);
        button.setAttribute("aria-selected", id === state.activeId ? "true" : "false");
        button.setAttribute("aria-label", t("window-switcher-open", "Show {app}", { app: title }));
        button.textContent = title;
        button.addEventListener("click", function () {
          self._activateCompactWindow(id);
        });
        host.appendChild(button);
      });
    },
  });

  /*
   * The window-manager modules are loaded in order; wrapping keeps the compact
   * contract in one file without duplicating open/focus/close or snap code.
   */
  var proto = WindowManager.prototype;

  function wrap(name, factory) {
    var original = proto[name];
    if (typeof original !== "function" || original.__gbCompactWrapped) return;
    var wrapped = factory(original);
    wrapped.__gbCompactWrapped = true;
    proto[name] = wrapped;
  }

  wrap("_clampWindowIntoView", function (original) {
    return function (id) {
      if (this._compactLayout && this._compactLayout.ids.indexOf(id) !== -1) {
        if (this._compactLayout.activeId !== id) return;
        this._applyCompactSheet(id);
        return;
      }
      var el = document.getElementById("window-" + id);
      if (el && typeof this._isSheetMode === "function" && this._isSheetMode() &&
          !desktopStyles.has(el)) {
        var style = el.style || {};
        desktopStyles.set(el, {
          left: style.left || "",
          top: style.top || "",
          width: style.width || "",
          height: style.height || "",
          maxWidth: style.maxWidth || "",
          maxHeight: style.maxHeight || "",
          borderRadius: style.borderRadius || "",
        });
      }
      return original.call(this, id);
    };
  });

  wrap("focus", function (original) {
    return function (id) {
      if (this._compactLayout &&
          this._compactLayout.ids.indexOf(id) !== -1 &&
          this._compactLayout.activeId !== id) {
        this._activateCompactWindow(id, { focus: false });
      }
      var result = original.call(this, id);
      if (this._compactLayout) this._updateCompactSwitcher();
      return result;
    };
  });

  wrap("open", function (original) {
    return function () {
      var result = original.apply(this, arguments);
      if (typeof this._syncCompactLayout === "function") this._syncCompactLayout();
      return result;
    };
  });

  wrap("_closeNow", function (original) {
    return function () {
      var result = original.apply(this, arguments);
      if (typeof this._syncCompactLayout === "function") this._syncCompactLayout();
      return result;
    };
  });

  wrap("snapWindow", function (original) {
    return function () {
      var result = original.apply(this, arguments);
      if (typeof this._syncCompactLayout === "function") this._syncCompactLayout();
      return result;
    };
  });

  wrap("toggleMinimize", function (original) {
    return function (id) {
      // A parked pane is not minimized: the taskbar/dock click is a request to
      // bring it forward (same as the in-viewport switcher), not to hide it.
      if (this._compactLayout &&
          this._compactLayout.ids.indexOf(id) !== -1 &&
          this._compactLayout.activeId !== id) {
        this._activateCompactWindow(id);
        return;
      }
      var result = original.apply(this, arguments);
      if (typeof this._syncCompactLayout === "function") this._syncCompactLayout();
      if (this._compactLayout) {
        var active = this._compactLayout.activeId;
        if (active && this.activeWindowId !== active) {
          this._activateCompactWindow(active);
        }
      }
      return result;
    };
  });
})(window);
