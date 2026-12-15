(function (window) {
  "use strict";
  var WM = window.__GBWindowManager;
  if (!WM) return;
  var APPS_REGISTRY = WM.APPS_REGISTRY;
  var CATEGORY_LABELS = WM.CATEGORY_LABELS;
  var isCoreAppId = WM.isCoreAppId;
  var isPreviewId = WM.isPreviewId;

class WindowManager {
  constructor() {
    this.openWindows = [];
    this.activeWindowId = null;
    this.zIndexCounter = 100;
    this.workspace = null;
    this.taskbarCenter = null;
    this.startMenuOpen = false;
    this.useGlassWindows = true;
    this._startMenuKeyHandler = (e) => {
      if (e.key === "Escape") this.closeStartMenu();
    };
  }

  getWorkspace() {
    if (!this.workspace) {
      this.workspace = document.getElementById("desktop-content") || document.body;
    }
    return this.workspace;
  }

  getTaskbarCenter() {
    if (!this.taskbarCenter) {
      this.taskbarCenter = document.getElementById("taskbar-center");
    }
    return this.taskbarCenter;
  }

  getIconSvg(id) {
    const app = (window.APPS_REGISTRY || APPS_REGISTRY).find((a) => a.id === id);
    if (app) return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${app.icon}</svg>`;
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"/></svg>';
  }

  open(id, title, htmlContent, opts) {
    opts = opts || {};
    const accessReason = WM.appAccessReason && WM.appAccessReason(opts.appId || id);
    if (accessReason && !opts.accessPlaceholder) return;
    if (typeof window.isAppHidden === "function" && window.isAppHidden(id)) {
      if (window.GBToasts && typeof window.GBToasts.show === "function") {
        window.GBToasts.show("Not available", "This application is not part of this edition.", "info");
      }
      return;
    }
    // #3347 — spreadsheet modules still mirror their state in window-global
    // names (`__LOADED_SHEET`, `SheetVirtualGrid`, worksheet index). A second
    // sheet window overwrites the first one's mirrors and both renderers spin.
    // Keep one sheet window: focus a sheet that is still initializing, and
    // replace it only once it has settled, so closing it cannot race its first
    // render.
    const isSheetId = id === "sheet" || id.indexOf("sheet-") === 0;
    if (isSheetId) {
      const previousSheets = this.openWindows.filter(
        (w) => w.id === "sheet" || w.id.indexOf("sheet-") === 0,
      );
      const previous = previousSheets.find((w) => w.id !== id);
      if (previous) {
        const settled = Date.now() - (previous.openedAt || 0) >= 8000;
        if (!settled) {
          this.focus(previous.id);
          return;
        }
        previousSheets.forEach((w) => this.close(w.id));
      }
    }
    const existingWindow = this.openWindows.find((w) => w.id === id);
    if (existingWindow) {
      if (opts.ownerId) existingWindow.ownerId = opts.ownerId;
      this.focus(id);
      return;
    }
    if (id === "vibe") {
      try {
        localStorage.removeItem("gb.vibe.closed");
      } catch (e) {
      }
    }

    const windowData = {
      id,
      title,
      appId: opts.appId || id,
      accessPlaceholder: opts.accessPlaceholder === true,
      ownerId: opts.ownerId || null,
      noMaximize: opts.noMaximize === true,
      isMinimized: false,
      isMaximized: false,
      isFullscreen: false,
      previousState: null,
      floatingState: null,
      openedAt: Date.now(),
      dirty: false,
      dirtyReason: null,
      closeGuard: null,
      tool: opts.tool === true,
    };
    this.openWindows.push(windowData);

    const workspace = this.getWorkspace();
    const wRect = workspace.getBoundingClientRect();
    const tenPct = Math.max(60, Math.round(wRect.height * 0.10));
    let topBase = tenPct;
    let leftBase = 180;
    const vibeEl = document.getElementById("window-vibe");
    if (vibeEl) {
      const vRect = vibeEl.getBoundingClientRect();
      topBase = Math.max(tenPct, vRect.bottom - wRect.top + 14);
      leftBase = Math.max(180, vRect.left - wRect.left + 12);
    }
    const offset = (this.openWindows.length * 28) % 140;
    const APP_DEFAULT_POSITION = { chat: { top: 24, left: 24 } };
    const defPos = APP_DEFAULT_POSITION[id];
    const top = typeof opts.top === "number"
      ? opts.top
      : defPos ? defPos.top : topBase + offset;
    const left = typeof opts.left === "number"
      ? opts.left
      : defPos ? defPos.left : leftBase + offset;

    const windowEl = document.createElement("div");
    windowEl.id = `window-${id}`;
    windowEl.style.top = `${top}px`;
    windowEl.style.left = `${left}px`;
    windowEl.style.zIndex = this.zIndexCounter++;
    const APP_LAYOUT = {
      settings: "nav",
      admin: "nav",
      drive: "list-detail",
      xrm: "list-detail",
      mail: "split",
      docs: "editor",
      sheet: "grid",
      chat: "chat",
    };
    windowEl.dataset.windowLayout = APP_LAYOUT[id] || (opts.tool ? "tool" : "app");
    // #3669 — the window carries the recorded transport, so app actions and
    // diagnostics read the contract instead of probing the rendered body.
    const transport = typeof WM.appTransportOf === "function" ? WM.appTransportOf(id) : "unknown";
    windowEl.dataset.windowTransport = transport;
    windowEl.setAttribute("data-gb-window-transport", transport);

    if (this.useGlassWindows) {
      windowEl.className = "window-element-glass";
      windowEl.innerHTML = this._glassHeader(id, title, opts) + this._glassBody(id);
    } else {
      windowEl.className = "window-element";
      windowEl.innerHTML = this._legacyHeader(id, title, opts) + this._legacyBody(id);
    }

    if (opts.tool) {
      windowEl.classList.add("window-tool");
      if (opts.popup) windowEl.classList.add("window-popup");
    } else if (!opts.noStatusBar) {
      windowEl.insertAdjacentHTML("beforeend", this._statusBar(id));
    }

    workspace.appendChild(windowEl);
    const appScopeId = this._windowAppId ? this._windowAppId(id) : id;
    windowEl.dataset.windowApp = appScopeId;
    windowEl.setAttribute("data-gb-window-app", appScopeId);
    if (typeof window.ResizeObserver === "function") {
      try {
        windowEl._gbWidthObserver = new window.ResizeObserver(() => this._syncWindowWidthState(id));
        windowEl._gbWidthObserver.observe(windowEl);
      } catch (e) {
        window.gbLogError ? gbLogError(e, "WindowManager.widthObserver") : console.error("WindowManager.widthObserver", e);
      }
    }
    if (window.i18n && typeof window.i18n.translatePage === "function") {
      window.i18n.translatePage(windowEl);
    }
    const APP_DEFAULT_SIZE = {
      chat: { width: 1080, height: 800 },
      timer: { width: 360, height: 300 },
      timeclock: { width: 400, height: 320 },
      calculator: { width: 380, height: 560 },
      clock: { width: 360, height: 300 },
      notepad: { width: 420, height: 320 },
      settings: { width: 1000, height: 720 },
      admin: { width: 1000, height: 720 },
      preview: { width: 780, height: 640 },
      drive: { width: 1180, height: 780 },
      xrm: { width: 1240, height: 820 },
      mail: { width: 1280, height: 800 },
      docs: { width: 1180, height: 800 },
      sheet: { width: 1260, height: 840 },
    };
    const defSize = APP_DEFAULT_SIZE[id];
    // #3661 — windows are positioned inside #desktop-content: clamp every size
    // (default or explicit) to the workspace client box (border/scrollbar
    // inset), not the viewport.
    const wsMargin = 8;
    const wsWidth = Math.max(160, Math.round(workspace.clientWidth || wRect.width || window.innerWidth));
    const wsHeight = Math.max(120, Math.round(workspace.clientHeight || wRect.height || window.innerHeight));
    const maxWidth = Math.max(160, wsWidth - wsMargin * 2);
    const maxHeight = Math.max(120, wsHeight - wsMargin * 2);
    const wantWidth = typeof opts.width === "number"
      ? opts.width
      : defSize ? defSize.width : null;
    const wantHeight = typeof opts.height === "number"
      ? opts.height
      : defSize ? defSize.height : null;
    if (wantWidth !== null) {
      windowEl.style.width = `${Math.min(wantWidth, maxWidth)}px`;
    }
    if (wantHeight !== null) {
      windowEl.style.height = `${Math.min(wantHeight, maxHeight)}px`;
    }
    // Apply the workspace clamp immediately, before the idle settle pass, so
    // the first painted frame already keeps the window inside the workspace.
    if (typeof this._clampWindowIntoView === "function") {
      this._clampWindowIntoView(id);
    }
    if (id === "settings" || id === "admin") {
      windowEl.classList.add("window-settings-modal");
    }
    if (typeof this._statusBarInit === "function") this._statusBarInit(id);
    this._injectBodyContent(id, htmlContent);
    if (typeof this._statusBarInit === "function") this._statusBarInit(id);
    this._addTaskbarDockItem(id);
    this._makeDraggable(windowEl);
    this._makeResizable(windowEl);
    this.focus(id);
    if (!opts.tool) this._trackRecent(id, title);
    const settleLayout = () => {
      this._applyWindowPreference(id);
      // #3661 — the settle pass always ends inside the workspace, after any
      // preference (e.g. maximizing Chat) and after the launch geometry settled.
      this._clampWindowIntoView(id);
    };
    if (typeof window.requestIdleCallback === "function") {
      window.requestIdleCallback(settleLayout, { timeout: 800 });
    } else {
      window.setTimeout(settleLayout, 1);
    }
    document.dispatchEvent(new CustomEvent("gb-window-changed", {
      detail: { action: "open", id, params: Object.assign({}, window.__gbAppParams__ || {}) },
    }));
    if (window.htmx) htmx.process(windowEl);
  }
  }

  WM.WindowManager = WindowManager;

  WM.defineMethods = function (proto, methods) {
    Object.keys(methods).forEach(function (name) {
      Object.defineProperty(proto, name, {
        value: methods[name],
        writable: true,
        configurable: true,
        enumerable: false,
      });
    });
  };
})(window);
