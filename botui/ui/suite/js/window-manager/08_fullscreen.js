(function (window) {
  "use strict";
  var WM = window.__GBWindowManager;
  if (!WM) return;
  var WindowManager = WM.WindowManager;

  var FALLBACK_CLASS = "window-fullscreen-fallback";
  var ACTIVE_CLASS = "window-fullscreen-active";
  var DOT_SELECTOR = ".window-dot-fullscreen";
  var TYPING_SELECTOR = ".monaco-editor, .xterm, .ace_editor, [contenteditable='true']";
  var ENTER_GRACE_MS = 700;

  function isMac() {
    var nav = window.navigator || {};
    return /Mac|iPhone|iPad/.test(String(nav.platform || nav.userAgent || ""));
  }

  function desktopWindow() {
    var tauri = window.GBTAURI;
    if (tauri && tauri.window && typeof tauri.window.getCurrentWindow === "function") {
      return tauri.window.getCurrentWindow();
    }
    return null;
  }

  function isTypingTarget(target) {
    if (!target || target.nodeType !== 1) return false;
    var tag = target.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
    if (target.isContentEditable === true) return true;
    return typeof target.closest === "function" && !!target.closest(TYPING_SELECTOR);
  }

  function idOf(el) {
    return el && el.id ? String(el.id).replace(/^window-/, "") : null;
  }

  function reportFailure(what, err) {
    if (window.console && typeof window.console.warn === "function") {
      window.console.warn(`[window-manager] ${what} failed`, err);
    }
  }

  WM.defineMethods(WindowManager.prototype, {

  isFullscreen(id) {
    const el = document.getElementById(`window-${id}`);
    if (!el) return false;
    return document.fullscreenElement === el || el.classList.contains(FALLBACK_CLASS);
  },

  fullscreenWindowId() {
    const apiId = idOf(document.fullscreenElement);
    if (apiId && this.openWindows.some((w) => w.id === apiId)) return apiId;
    return idOf(document.querySelector(`.${FALLBACK_CLASS}`));
  },

  toggleFullscreen(id) {
    const obj = this.openWindows.find((w) => w.id === id);
    if (!obj || obj.noMaximize) return;
    const el = document.getElementById(`window-${id}`);
    if (!el || el.classList.contains("window-settings-modal")) return;
    if (obj.isFullscreen || this.isFullscreen(id)) this.exitFullscreen(id);
    else this.enterFullscreen(id);
  },

  enterFullscreen(id) {
    const el = document.getElementById(`window-${id}`);
    if (!el) return;
    this.openWindows.forEach((w) => {
      if (w.id !== id && this.isFullscreen(w.id)) this.exitFullscreen(w.id);
    });
    this._fullscreenEnteredAt = Date.now();
    this._syncFullscreenChrome(id, true);
    this.focus(id);
    const desktop = desktopWindow();
    if (desktop && typeof desktop.setFullscreen === "function") {
      el.classList.add(FALLBACK_CLASS);
      desktop.setFullscreen(true).catch((err) => reportFailure("window fullscreen", err));
      return;
    }
    if (typeof el.requestFullscreen === "function") {
      el.requestFullscreen({ navigationUI: "hide" }).catch(() => {
        el.classList.add(FALLBACK_CLASS);
      });
      return;
    }
    el.classList.add(FALLBACK_CLASS);
  },

  exitFullscreen(id) {
    const el = document.getElementById(`window-${id}`);
    if (!el) return;
    el.classList.remove(FALLBACK_CLASS);
    this._syncFullscreenChrome(id, false);
    const desktop = desktopWindow();
    if (desktop && typeof desktop.setFullscreen === "function") {
      desktop.setFullscreen(false).catch((err) => reportFailure("window exit fullscreen", err));
    }
    if (document.fullscreenElement === el && typeof document.exitFullscreen === "function") {
      const pending = document.exitFullscreen();
      if (pending && typeof pending.catch === "function") {
        pending.catch((err) => reportFailure("document exit fullscreen", err));
      }
    }
    this.focus(id);
  },

  _syncFullscreenChrome(id, active) {
    const obj = this.openWindows.find((w) => w.id === id);
    if (obj) obj.isFullscreen = !!active;
    const el = document.getElementById(`window-${id}`);
    if (!el) return;
    el.classList.toggle(ACTIVE_CLASS, !!active);
    const dot = el.querySelector(DOT_SELECTOR);
    if (!dot) return;
    const key = active ? "window-exit-fullscreen" : "window-fullscreen";
    const text = active ? "Exit fullscreen" : "Fullscreen";
    dot.setAttribute("data-i18n-title", key);
    dot.setAttribute("data-i18n-aria-label", key);
    dot.setAttribute("aria-pressed", active ? "true" : "false");
    const label = window.gbT ? window.gbT(key, text) : text;
    dot.setAttribute("title", label);
    dot.setAttribute("aria-label", label);
  },

  });

  document.addEventListener("keydown", function (e) {
    if (e.key !== "Escape") return;
    const wm = window.WindowManager;
    if (!wm || typeof wm.fullscreenWindowId !== "function") return;
    const id = wm.fullscreenWindowId();
    if (!id) return;
    e.preventDefault();
    e.stopPropagation();
    wm.exitFullscreen(id);
  }, true);

  document.addEventListener("keydown", function (e) {
    const isF11 = e.key === "F11";
    const isMacChord = isMac() && e.ctrlKey && e.metaKey && String(e.key).toLowerCase() === "f";
    if (!isF11 && !isMacChord) return;
    if (isTypingTarget(e.target)) return;
    const wm = window.WindowManager;
    if (!wm || typeof wm.toggleFullscreen !== "function") return;
    const id = wm.fullscreenWindowId() || wm.activeWindowId;
    if (!id) return;
    e.preventDefault();
    wm.toggleFullscreen(id);
  });

  document.addEventListener("fullscreenchange", function () {
    if (desktopWindow()) return;
    const wm = window.WindowManager;
    if (!wm || !Array.isArray(wm.openWindows)) return;
    const apiId = idOf(document.fullscreenElement);
    wm.openWindows.forEach((w) => {
      if (!w.isFullscreen || w.id === apiId) return;
      const el = document.getElementById(`window-${w.id}`);
      if (el) el.classList.remove(FALLBACK_CLASS);
      wm._syncFullscreenChrome(w.id, false);
    });
  });

  function watchDesktopFullscreen() {
    const desktop = desktopWindow();
    if (!desktop || typeof desktop.onResized !== "function" ||
        typeof desktop.isFullscreen !== "function") return;
    desktop.onResized(function () {
      const wm = window.WindowManager;
      if (!wm || !Array.isArray(wm.openWindows)) return;
      if (Date.now() - (wm._fullscreenEnteredAt || 0) < ENTER_GRACE_MS) return;
      const flagged = wm.openWindows.filter((w) => w.isFullscreen);
      if (!flagged.length) return;
      desktop.isFullscreen().then(function (osFullscreen) {
        if (osFullscreen) return;
        flagged.forEach(function (w) {
          if (w.isFullscreen) wm.exitFullscreen(w.id);
        });
      }).catch(function (err) { reportFailure("window fullscreen probe", err); });
    });
  }
  watchDesktopFullscreen();
})(window);
