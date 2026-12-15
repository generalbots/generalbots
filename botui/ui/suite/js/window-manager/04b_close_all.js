(function (window) {
  "use strict";
  /*
   * #3379 — Close All Windows with unsaved-work protection.
   *
   * Every window close now passes through this file:
   *   - `setWindowDirty(id, bool)` is the explicit signal apps should call.
   *   - typing inside an app window marks it dirty automatically (a safe
   *     fallback while Docs/Sheets/Mail migrate), cleared by
   *     `gb-window-saved` or an explicit `setWindowDirty(id, false)`.
   *   - `registerCloseGuard(id, fn)` lets an app flush pending writes; a
   *     `false`/rejected guard cancels the close and the window stays open.
   *   - `closeAll()` snapshots the roots once and confirms generic dirty
   *     windows together. Editor save decisions run in snapshot order.
   *     New windows opened meanwhile are left alone.
   */
  var WM = window.__GBWindowManager;
  if (!WM) return;
  var WindowManager = WM.WindowManager;
  var NO_DIRTY_IDS = { chat: 1, terminal: 1, browser: 1, settings: 1, admin: 1, vibe: 1, preview: 1 };

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function titleOf(w) {
    return (w && (w.title || w.id)) || "";
  }

  function windowEl(id) {
    return document.getElementById("window-" + id);
  }

  function domDirty(w) {
    var el = windowEl(w.id);
    if (!el) return false;
    return !!el.querySelector('[data-gb-dirty="true"], [data-unsaved="true"], [data-dirty="true"]');
  }

  WM.defineMethods(WindowManager.prototype, {
    setWindowDirty(id, dirty, reason) {
      var w = this.getWindow(id);
      if (!w) return false;
      var next = !!dirty;
      w.dirty = next;
      w.dirtyReason = next ? (reason || null) : null;
      var dock = document.getElementById("dock-item-" + id);
      if (dock) {
        dock.dataset.dirty = next ? "true" : "false";
        if (next) {
          dock.setAttribute("aria-label", titleOf(w) + " — " + t("window-unsaved", "Unsaved changes"));
        } else {
          dock.removeAttribute("aria-label");
        }
      }
      document.dispatchEvent(new CustomEvent("gb-window-dirty", {
        detail: { id: id, dirty: next, reason: w.dirtyReason },
      }));
      if (typeof this._refreshCloseAll === "function") this._refreshCloseAll();
      return next;
    },

    isWindowDirty(id) {
      var w = this.getWindow(id);
      if (!w) return false;
      return !!(w.dirty || domDirty(w));
    },

    registerCloseGuard(id, fn) {
      this._closeGuards = this._closeGuards || {};
      if (typeof fn === "function") this._closeGuards[id] = fn;
      else delete this._closeGuards[id];
      var w = this.getWindow(id);
      if (w) w.closeGuard = typeof fn === "function" ? fn : null;
      return this;
    },

    unregisterCloseGuard(id) {
      if (this._closeGuards) delete this._closeGuards[id];
      var w = this.getWindow(id);
      if (w) w.closeGuard = null;
      return this;
    },

    _closeGuardFor(id) {
      if (this._closeGuards && typeof this._closeGuards[id] === "function") return this._closeGuards[id];
      var w = this.getWindow(id);
      return w && typeof w.closeGuard === "function" ? w.closeGuard : null;
    },

    _runCloseGuard(id, opts) {
      var self = this;
      if (!this.getWindow(id)) return Promise.resolve(false);
      if (opts && (opts.force || opts.skipGuard)) return Promise.resolve(true);
      var guard = this._closeGuardFor(id);
      var allowed = Promise.resolve(true);
      if (guard) {
        try {
          allowed = Promise.resolve(guard.call(this, this.getWindow(id), opts || {}));
        } catch (err) {
          window.gbLogError ? gbLogError(err, "close guard") : console.error("close guard", err);
          return Promise.resolve(false);
        }
      }
      return allowed.then(function (result) {
        if (result === false) return false;
        if (opts && (opts.confirmed || opts.approvedWindow === windowEl(id))) return true;
        if (!self.isWindowDirty(id)) return true;
        return self._confirmClose([id]);
      });
    },

    _confirmClose(ids) {
      var self = this;
      if (this._pendingCloseConfirm) return this._pendingCloseConfirm;
      var titles = ids.map(function (id) {
        var w = self.getWindow(id);
        return titleOf(w);
      }).filter(Boolean);
      if (!titles.length) return Promise.resolve(true);
      var multiple = titles.length > 1;
      var message = multiple
        ? t("close-all-unsaved-message", "These windows have unsaved changes: {windows}", { windows: titles.join(", ") })
        : t("window-unsaved-close-message", "Discard unsaved changes in {window}?", { window: titles[0] });
      var options = {
        title: multiple
          ? t("close-all-title", "Close all windows?")
          : t("window-unsaved-close-title", "Close window?"),
        message: message,
        confirmLabel: multiple
          ? t("close-all-accept", "Close without saving")
          : t("window-unsaved-close-accept", "Discard changes"),
        cancelLabel: t("close-all-cancel", "Keep open"),
        destructive: true,
      };
      var asked;
      if (window.GBModal && typeof window.GBModal.confirm === "function") {
        asked = window.GBModal.confirm(message, options);
      } else {
        // Keep the window open rather than blocking on a native dialog.
        asked = Promise.resolve(false);
      }
      this._pendingCloseConfirm = Promise.resolve(asked).then(function (ok) {
        self._pendingCloseConfirm = null;
        return ok === true;
      }, function (err) {
        self._pendingCloseConfirm = null;
        window.gbLogError ? gbLogError(err, "close confirm") : console.error("close confirm", err);
        return false;
      });
      return this._pendingCloseConfirm;
    },

    _requestClose(id, opts) {
      var self = this;
      opts = opts || {};
      // Recovery/safe mode must always be able to tear the shell down.
      if (!opts.force && document.body && document.body.classList
          && document.body.classList.contains("gb-safe-mode")) {
        opts = Object.assign({}, opts, { force: true });
      }
      this._closing = this._closing || {};
      if (this._closing[id]) return this._closing[id];
      var task = this._runCloseGuard(id, opts).then(function (allowed) {
        delete self._closing[id];
        if (!allowed) {
          if (self.getWindow(id)) self.focus(id);
          if (typeof self._refreshCloseAll === "function") self._refreshCloseAll();
          return false;
        }
        self._closeNow(id, opts);
        if (typeof self._refreshCloseAll === "function") self._refreshCloseAll();
        return true;
      }, function (err) {
        delete self._closing[id];
        window.gbLogError ? gbLogError(err, "close") : console.error("close", err);
        if (typeof self._refreshCloseAll === "function") self._refreshCloseAll();
        return false;
      });
      this._closing[id] = task;
      return task;
    },

    canCloseAll() {
      return this.openWindows.some(function (w) { return w && !w.ownerId; });
    },

    closeAll(opts) {
      var self = this;
      opts = opts || {};
      if (this._closeAllRunning) return this._closeAllRunning;
      var snapshot = this.openWindows
        .filter(function (w) { return w && !w.ownerId && w.closable !== false; })
        .map(function (w) { return { id: w.id, openedAt: w.openedAt }; });
      if (!snapshot.length) return Promise.resolve(0);
      var previousFocus = document.activeElement;
      var dirty = snapshot
        .filter(function (entry) {
          var host = windowEl(entry.id);
          var app = host && host.querySelector("[data-gb-app]");
          return !(app && typeof app.gbBeforeClose === "function") && self.isWindowDirty(entry.id);
        })
        .map(function (entry) { return entry.id; });
      this._setCloseAllBusy(true);
      var ask = Promise.resolve().then(function () {
        return dirty.length ? self._confirmClose(dirty) : true;
      });
      this._closeAllRunning = ask.then(function (allowed) {
        if (!allowed) {
          self._closeAllRunning = null;
          self._setCloseAllBusy(false);
          if (previousFocus && typeof previousFocus.focus === "function") previousFocus.focus();
          else if (self.activeWindowId) self.focus(self.activeWindowId);
          return 0;
        }
        return self._closeSnapshot(snapshot, 0, 0).then(function (closed) {
          self._closeAllRunning = null;
          self._setCloseAllBusy(false);
          if (closed < snapshot.length) {
            var remaining = snapshot.filter(function (entry) { return self.getWindow(entry.id); })
              .map(function (entry) { return titleOf(self.getWindow(entry.id)); });
            if (window.GBToasts && typeof window.GBToasts.show === "function") {
              window.GBToasts.show(
                t("close-all-incomplete-title", "Some windows stayed open"),
                t("close-all-incomplete-message", "These windows could not close: {windows}", { windows: remaining.join(", ") }),
                "error",
                { persistent: true, retry: function () { return self.closeAll(); } }
              );
            }
          }
          var btn = document.getElementById("taskbarCloseAll");
          if (btn && typeof btn.focus === "function") btn.focus();
          document.dispatchEvent(new CustomEvent("gb-windows-closed", {
            detail: { closed: closed, requested: snapshot.length },
          }));
          return closed;
        });
      }, function (err) {
        self._closeAllRunning = null;
        self._setCloseAllBusy(false);
        window.gbLogError ? gbLogError(err, "close all") : console.error("close all", err);
        return 0;
      });
      return this._closeAllRunning;
    },

    _closeSnapshot(snapshot, index, closed) {
      var self = this;
      if (index >= snapshot.length) return Promise.resolve(closed);
      var entry = snapshot[index];
      var current = this.getWindow(entry.id);
      // A window closed and reopened after the snapshot has a new openedAt;
      // it is not part of what the user confirmed, so leave it alone.
      if (!current || current.openedAt !== entry.openedAt) {
        return this._closeSnapshot(snapshot, index + 1, closed);
      }
      return this.close(entry.id, { confirmed: true }).then(function (ok) {
        return self._closeSnapshot(snapshot, index + 1, closed + (ok ? 1 : 0));
      });
    },

    _setCloseAllBusy(busy) {
      this._closeAllBusy = !!busy;
      var btn = document.getElementById("taskbarCloseAll");
      if (btn) {
        btn.setAttribute("aria-busy", busy ? "true" : "false");
        if (busy) btn.disabled = true;
      }
      this._refreshCloseAll();
    },

    _refreshCloseAll() {
      var btn = document.getElementById("taskbarCloseAll");
      if (!btn) return;
      var busy = !!this._closeAllRunning || !!this._closeAllBusy;
      btn.disabled = busy || !this.canCloseAll();
    },
  });

  function initTaskbarCloseAll() {
    var wm = window.WindowManager;
    if (!wm) return;
    if (typeof wm._refreshCloseAll === "function") wm._refreshCloseAll();
    document.addEventListener("gb-window-changed", function () {
      if (typeof wm._refreshCloseAll === "function") wm._refreshCloseAll();
    });
    document.addEventListener("localeChanged", function () {
      if (typeof wm._refreshCloseAll === "function") wm._refreshCloseAll();
    });
  }

  function initDirtyTracking() {
    window.addEventListener("beforeunload", function (event) {
      var wm = window.WindowManager;
      if (!wm || !wm.openWindows.some(function (entry) {
        var host = windowEl(entry.id);
        var app = host && host.querySelector("[data-gb-app]");
        return app && typeof app.gbHasUnsaved === "function" && app.gbHasUnsaved();
      })) return;
      event.preventDefault();
      event.returnValue = "";
    });
    document.addEventListener("input", function (event) {
      var target = event.target;
      if (!target || !target.closest) return;
      var host = target.closest('[id^="window-"]');
      if (!host) return;
      var id = host.id.replace("window-", "");
      var wm = window.WindowManager;
      var win = wm && wm.getWindow(id);
      if (!win || win.tool || win.noClose) return;
      var base = String(id).split("-")[0];
      if (NO_DIRTY_IDS[base] || win.noDirty) return;
      if (target.closest(".window-header-glass, [data-gb-no-dirty]")) return;
      if (target.tagName === "INPUT" && String(target.type || "").toLowerCase() === "search") return;
      if (wm.setWindowDirty) wm.setWindowDirty(id, true, "input");
    }, true);
    document.addEventListener("gb-window-saved", function (event) {
      var detail = (event && event.detail) || {};
      var id = detail.windowId || detail.appId || detail.id;
      var wm = window.WindowManager;
      if (id && wm && wm.setWindowDirty) wm.setWindowDirty(id, false);
    });
    document.addEventListener("keydown", function (event) {
      if (!event.altKey || !event.shiftKey || String(event.key).toLowerCase() !== "w") return;
      var wm = window.WindowManager;
      if (!wm || !wm.canCloseAll) return;
      event.preventDefault();
      wm.closeAll();
    }, true);
  }

  function boot() {
    if (!window.WindowManager) {
      boot.attempts = (boot.attempts || 0) + 1;
      if (boot.attempts < 20) window.setTimeout(boot, 16);
      return;
    }
    initTaskbarCloseAll();
    initDirtyTracking();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }
})(window);
