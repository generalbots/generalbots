(function (window) {
  "use strict";
  var WM = window.__GBWindowManager;
  if (!WM) return;
  var WindowManager = WM.WindowManager;
  var APPS_REGISTRY = WM.APPS_REGISTRY;
  const desktopBounds = new WeakMap();

  // #4628 — replacing a window body detaches htmx request targets. Abort the
  // old DOM's in-flight requests before the swap and ignore late responses.
  function abortWindowHtmxRequests(scope) {
    if (!window.htmx || !scope) return;
    var active = [];
    if (scope.classList && scope.classList.contains("htmx-request")) active.push(scope);
    if (scope.querySelectorAll) {
      Array.prototype.push.apply(active, scope.querySelectorAll(".htmx-request"));
    }
    active.forEach(function (el) {
      try { window.htmx.trigger(el, "htmx:abort"); } catch (_) {}
    });
  }

  function isLiveTarget(target) {
    if (!target) return false;
    if (typeof target.isConnected === "boolean") return target.isConnected;
    return !!(document.body && document.body.contains(target));
  }

  if (typeof document !== "undefined" && !document.__gbWindowHtmxGuard) {
    document.__gbWindowHtmxGuard = true;
    document.addEventListener("htmx:beforeSwap", function (event) {
      var detail = event.detail || {};
      if (!isLiveTarget(detail.target)) detail.shouldSwap = false;
    });
  }

  function escapeText(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[ch];
    });
  }

  function appIcon(id) {
    var registry = window.APPS_REGISTRY || APPS_REGISTRY;
    if (!registry || typeof registry.find !== "function") return "";
    var app = registry.find(function (entry) { return entry && entry.id === id; });
    if (!app) return "";
    return '<span class="window-header-icon" aria-hidden="true">' +
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
      'stroke-linecap="round" stroke-linejoin="round">' + (app.icon || "") + "</svg></span>";
  }

  var chromeWork = [], chromeWorkQueued = false;
  var chromeBootFlipped = false, chromeCursor = 0, CHROME_CHUNK = 8;
  function scheduleChromeWork() {
    if (chromeWorkQueued) return;
    chromeWorkQueued = true;
    if (typeof window.requestIdleCallback === "function") window.requestIdleCallback(drainChromeWork, { timeout: 800 });
    else window.requestAnimationFrame(drainChromeWork);
  }
  function drainChromeWork() {
    chromeWorkQueued = false;
    if (!chromeBootFlipped) {
      chromeBootFlipped = true;
      document.documentElement.classList.add("gb-chrome-idle-ready");
      if (chromeWork.length) scheduleChromeWork();
      return;
    }
    var jobs = chromeWork;
    var end = Math.min(jobs.length, chromeCursor + CHROME_CHUNK);
    for (; chromeCursor < end; chromeCursor += 1) jobs[chromeCursor]();
    if (chromeCursor >= jobs.length) {
      chromeWork = [];
      chromeCursor = 0;
    } else {
      scheduleChromeWork();
    }
  }
  function queueChromeWork(job) {
    chromeWork.push(job);
    scheduleChromeWork();
  }

  WM.defineMethods(WindowManager.prototype, {

  _windowAppId(id) {
    return (typeof this._baseAppId === "function" ? this._baseAppId(id) : String(id || "").split("-")[0]) || String(id || "");
  },

  _setWindowStyleState(body, state) {
    if (!body) return;
    if (body.dataset) body.dataset.windowStyleState = state;
    body.setAttribute("data-gb-window-style", state);
    const appId = (body.dataset && body.dataset.windowApp) || body.getAttribute("data-gb-window-app") || "";
    document.dispatchEvent(new CustomEvent("gb-window-style", {
      detail: {
        appId: appId,
        state: state,
        windowId: (body.dataset && body.dataset.windowId) || body.id || "",
      },
    }));
  },

  _syncWindowWidthState(id) {
    const el = document.getElementById(`window-${id}`);
    if (!el) return;
    const rect = typeof el.getBoundingClientRect === "function" ? el.getBoundingClientRect() : null;
    const width = (rect && rect.width) || el.offsetWidth || 0;
    const narrow = width > 0 && width < 720;
    el.classList.toggle("gb-window-narrow", narrow);
    if (el.dataset) el.dataset.windowWidth = narrow ? "narrow" : "wide";
    el.setAttribute("data-gb-window-width", narrow ? "narrow" : "wide");
    const body = typeof el.querySelector === "function"
      ? (el.querySelector(".window-body-glass") || el.querySelector(".window-body"))
      : null;
    if (!body) return;
    body.classList.toggle("gb-window-narrow", narrow);
    if (body.dataset) body.dataset.windowWidth = narrow ? "narrow" : "wide";
    body.setAttribute("data-gb-window-width", narrow ? "narrow" : "wide");
  },

  _ensureWindowStyles(id) {
    const body = document.getElementById(`window-body-${id}`);
    if (!body || body.classList.contains("gb-window-ready")) return;
    this._revealWhenReady(body);
  },

  _viewportBounds() {
    const margin = 8;
    const vv = window.visualViewport;
    const vw = Math.max(160, window.innerWidth);
    const vh = (vv && vv.height) ? vv.height : window.innerHeight;
    const offsetTop = (vv && vv.offsetTop) ? vv.offsetTop : 0;
    const ws = typeof this.getWorkspace === "function" ? this.getWorkspace() : null;
    const wsRect = ws && typeof ws.getBoundingClientRect === "function"
      ? ws.getBoundingClientRect() : null;
    let left = 0, top = 0, right = vw, bottom = offsetTop + vh;
    if (wsRect && wsRect.width > 0 && wsRect.height > 0) {
      left = wsRect.left + (ws.clientLeft || 0);
      top = wsRect.top + (ws.clientTop || 0);
      right = Math.min(left + (ws.clientWidth || wsRect.width), vw);
      bottom = Math.min(top + (ws.clientHeight || wsRect.height), bottom);
    }
    const taskbar = document.getElementById("taskbar")
      || (typeof document.querySelector === "function" ? document.querySelector(".toolbar-v15") : null);
    const tb = taskbar && taskbar.getBoundingClientRect && taskbar.getBoundingClientRect();
    if (tb && tb.top > 0) bottom = Math.min(bottom, tb.top);

    const visibleTop = Math.max(top, offsetTop);
    const visibleLeft = Math.max(0, left);
    const width = Math.max(0, right - left);
    const height = Math.max(120, bottom - visibleTop - margin * 2);
    return {
      margin, offsetTop, width, height, top: margin, bottom: margin + height, workspaceRect: wsRect,
      snapBounds: {
        left: visibleLeft - left, top: visibleTop - top,
        width: Math.max(0, right - visibleLeft), height: Math.max(0, bottom - visibleTop),
        originLeft: left, originTop: top,
      },
    };
  },

  _clearDesktopWindowBounds(el) { desktopBounds.delete(el); },

  _isSheetMode() {
    return window.innerWidth < 768;
  },

  _clampWindowIntoView(id) {
    const win = document.getElementById(`window-${id}`);
    if (!win) return;
    if (typeof this._syncResizeGrip === "function") this._syncResizeGrip(win);
    if (win.classList.contains("window-maximized-target")) return;
    const b = this._viewportBounds();

    if (this._isSheetMode()) {
      if (!desktopBounds.has(win)) {
        const { left, top, width, height } = win.style;
        desktopBounds.set(win, { left, top, width, height });
      }
      win.classList.add("gb-window-sheet");
      const sheetWidth = Math.max(160, b.width - b.margin * 2);
      win.style.left = `${b.margin}px`;
      win.style.top = `${b.top}px`;
      win.style.width = `${sheetWidth}px`;
      win.style.height = `${Math.floor(b.height)}px`;
      win.style.maxWidth = `${sheetWidth}px`;
      win.style.maxHeight = `${Math.floor(b.height)}px`;
      this._syncWindowWidthState(id);
      return;
    }
    win.classList.remove("gb-window-sheet");
    if (desktopBounds.has(win)) {
      Object.assign(win.style, desktopBounds.get(win));
      desktopBounds.delete(win);
    }
    win.style.maxWidth = "";
    win.style.maxHeight = "";

    const rect = win.getBoundingClientRect();
    const curTop = parseFloat(win.style.top || "0") || 0;
    const curLeft = parseFloat(win.style.left || "0") || 0;
    // #3661 — use transform-free layout metrics. `getBoundingClientRect` still
    // includes winOpenIn's scale(0.98)/translate when the idle settle runs
    // during the open animation, so a 1216px window measured ~1192px and its
    // left landed at 20 instead of 8. offsetWidth/Height and the workspace-
    // relative style offset are the real geometry.
    const layoutW = win.offsetWidth || rect.width;
    const layoutH = win.offsetHeight || rect.height;
    const availW = Math.max(160, b.width - b.margin * 2);
    const clampH = layoutH > b.height ? Math.floor(b.height) : null;
    const clampW = layoutW > availW ? Math.floor(availW) : null;
    const finalH = clampH === null ? layoutH : clampH;
    const finalW = clampW === null ? layoutW : clampW;
    let targetLeft = curLeft;
    let targetTop = curTop;
    if (curLeft < b.margin) targetLeft = b.margin;
    if (curLeft + finalW > b.width - b.margin) targetLeft = b.width - b.margin - finalW;
    if (curTop < b.margin) targetTop = b.margin;
    if (curTop + finalH > b.margin + b.height) targetTop = b.margin + b.height - finalH;
    targetLeft = Math.max(b.margin, targetLeft);
    targetTop = Math.max(b.margin, targetTop);
    const left = targetLeft;
    const top = targetTop;

    if (clampH !== null) {
      win.style.height = `${clampH}px`;
      win.style.maxHeight = `${clampH}px`;
    }
    if (clampW !== null) {
      win.style.width = `${clampW}px`;
      win.style.maxWidth = `${clampW}px`;
    }
    win.style.top = `${Math.max(b.margin, top)}px`;
    win.style.left = `${Math.max(b.margin, left)}px`;
    this._syncWindowWidthState(id);
  },

  // #2341 — universal per-app sanity affordance.
  _sanityButton(id) {
    const label = window.gbT ? window.gbT("app-actions", "App actions") : "App actions";
    return `<button type="button" class="window-sanity-btn" data-app-id="${id}" ` +
      `title="${label}" aria-label="${label}" data-i18n-title="app-actions" ` +
      `data-i18n-aria-label="app-actions" aria-haspopup="menu" aria-expanded="false" ` +
      `onclick="window.GBAppActions && window.GBAppActions.open('${id}', this)">` +
      `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">` +
      `<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.88l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.88-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.11-1.56 1.7 1.7 0 0 0-1.88.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.88 1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.09A1.7 1.7 0 0 0 4.65 8.6a1.7 1.7 0 0 0-.34-1.88l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.88.34H9a1.7 1.7 0 0 0 1.03-1.56V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.88-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.88V9a1.7 1.7 0 0 0 1.56 1.03H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1.03z"/></svg>` +
      `</button>`;
  },

  _chatButton(id) {
    const label = window.gbT ? window.gbT("open-chat", "Open Chat") : "Open Chat";
    if (this._windowAppId(id) === "chat") return "";
    return `<button type="button" class="window-chat-btn" data-app-id="${id}" ` +
      `title="${escapeText(label)}" aria-label="${escapeText(label)}" data-i18n-title="open-chat" data-i18n-aria-label="open-chat" ` +
      `onclick="(window.GBEntityChat && window.GBEntityChat.activate ? window.GBEntityChat.activate('${id}') : (window.WindowManager && window.WindowManager.openDeepLink && window.WindowManager.openDeepLink('chat', {})))">` +
      `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">` +
      `<path d="M21 11.5a8.4 8.4 0 0 1-9 8.5 9.7 9.7 0 0 1-4.1-.9L3 21l1.6-4.1A8.2 8.2 0 0 1 3 11.5 8.5 8.5 0 0 1 12 3a8.5 8.5 0 0 1 9 8.5Z"/>` +
      `</svg><span class="window-chat-btn-label">Chat</span></button>`;
  },

  _glassHeader(id, title, opts) {
    const fullscreen = opts && opts.noMaximize !== true
      ? `<div class="window-dot window-dot-fullscreen" role="button" tabindex="0" title="Fullscreen" data-i18n-title="window-fullscreen" aria-label="Fullscreen" data-i18n-aria-label="window-fullscreen" aria-pressed="false" aria-keyshortcuts="Shift+F10" onclick="window.WindowManager.toggleFullscreen('${id}')"></div>`
      : "";
    const safeTitle = escapeText(title);
    return `<div class="window-header-glass">
      <div class="window-header-lead window-system-menu-trigger" data-system-menu-window="${id}" role="button" tabindex="0" aria-haspopup="menu" aria-expanded="false" title="Window menu" data-i18n-title="window-menu" aria-label="Window menu" data-i18n-aria-label="window-menu" onclick="event.stopPropagation(); window.WindowManager.toggleSystemMenu('${id}', this, event)" onkeydown="if(event.key==='Enter'||event.key===' '){event.preventDefault();event.stopPropagation();window.WindowManager.toggleSystemMenu('${id}', this, event);}else if(event.key==='Escape'){event.preventDefault();window.WindowManager.closeSystemMenu(true);}" ondblclick="event.preventDefault(); event.stopPropagation(); window.WindowManager.handleSystemMenuDoubleClick('${id}', this);">${appIcon(id)}</div>
      <div class="window-title" title="${safeTitle}">${safeTitle}</div>
      <div class="window-dot-controls">
        ${this._chatButton(id)}
        ${this._sanityButton(id)}
        <div class="window-dot window-dot-minimize" role="button" tabindex="0" title="Minimize" data-i18n-title="window-minimize" aria-label="Minimize" data-i18n-aria-label="window-minimize" onclick="window.WindowManager.toggleMinimize('${id}')"></div>
        ${fullscreen}
        <div class="window-dot window-dot-close" role="button" tabindex="0" title="Close" data-i18n-title="window-close" aria-label="Close" data-i18n-aria-label="window-close" onclick="window.WindowManager.close('${id}')"></div>
      </div>
    </div>`;
  },

  _glassBody(id) {
    return `<div id="window-body-${id}" class="window-body-glass"></div>`;
  },

  _legacyHeader(id, title, opts) {
    const safeTitle = escapeText(title);
    const fullscreen = opts && opts.noMaximize !== true
      ? `<button class="btn-fullscreen hover:text-gray-600" title="Fullscreen" data-i18n-title="window-fullscreen" aria-label="Fullscreen" data-i18n-aria-label="window-fullscreen" aria-pressed="false" aria-keyshortcuts="Shift+F10" onclick="window.WindowManager.toggleFullscreen('${id}')"><svg class="icon-enter" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg><svg class="icon-exit" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" y1="10" x2="21" y2="3"/><line x1="3" y1="21" x2="10" y2="14"/></svg></button>`
      : "";
    return `<div class="window-header"><div class="font-mono text-xs font-bold text-brand-600 tracking-wide">${safeTitle}</div><div class="flex space-x-3 text-gray-400">${this._chatButton(id)}${this._sanityButton(id)}<button class="btn-minimize hover:text-gray-600" onclick="window.WindowManager.toggleMinimize('${id}')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="5" y1="12" x2="19" y2="12"/></svg></button>${fullscreen}<button class="btn-close hover:text-red-500" onclick="window.WindowManager.close('${id}')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg></button></div></div>`;
  },

  _legacyBody(id) {
    return `<div id="window-body-${id}" class="window-body relative flex-1 overflow-y-auto"></div>`;
  },

  _statusBar(id) {
    const title = ((this.openWindows.find((w) => w.id === id)) || {}).title || "";
    const statusText = window.gbT ? window.gbT("status-ready", "Ready") : "Ready";
    const safeTitle = String(title).replace(/[&<>"']/g, (ch) => ({
      "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
    })[ch]);
    return `<div class="window-statusbar" data-window-id="${id}" data-state="ready" role="group" aria-label="Window status">
      <span class="window-statusbar-status" data-state="ready" role="status" aria-live="polite" tabindex="0" data-help="status-ready" data-i18n="status-ready" data-i18n-title="status-ready" data-i18n-aria-label="status-ready" data-tooltip="${statusText}" title="${statusText}">${statusText}</span>
      <span class="window-statusbar-progress" role="progressbar" aria-label="Progress" aria-valuemin="0" aria-valuemax="100" hidden>
        <span class="window-statusbar-progress-track" aria-hidden="true"><span class="window-statusbar-progress-fill"></span></span>
        <span class="window-statusbar-progress-label"></span>
      </span>
      <span class="window-statusbar-metrics" hidden></span>
      <span class="window-statusbar-selection" hidden></span>
      <span class="window-statusbar-help" role="status" aria-live="polite" hidden></span>
      <span class="window-statusbar-spacer"></span>
      <span class="window-statusbar-connection" hidden></span>
      <span class="window-statusbar-title" title="${safeTitle}">${safeTitle}</span>
    </div>`;
  },

  _injectBodyContent(id, htmlContent) {
    const body = document.getElementById(`window-body-${id}`);
    if (!body) return;
    const appId = this._windowAppId(id);
    body.dataset.windowId = id;
    body.dataset.windowApp = appId;
    body.setAttribute("data-gb-window-app", appId);
    body.classList.add("gb-window-surface");
    body.dataset.gbWindowFirstFrame = "reserved";
    this._setWindowStyleState(body, "loading");
    const win = document.getElementById(`window-${id}`);
    if (win) {
      if (win.dataset) win.dataset.windowApp = appId;
      win.setAttribute("data-gb-window-app", appId);
    }
    const html = (htmlContent == null) ? "" : String(htmlContent);
    const tempDiv = document.createElement("div");
    tempDiv.innerHTML = html;
    const scripts = Array.from(tempDiv.querySelectorAll("script")).map((s) => {
      const clone = document.createElement("script");
      Array.from(s.attributes).forEach((a) => clone.setAttribute(a.name, a.value));
      clone.textContent = s.textContent;
      if (clone.hasAttribute("src")) clone.async = false;
      s.remove();
      return clone;
    });
    body.classList.remove("gb-window-ready");
    abortWindowHtmxRequests(body);
    body.innerHTML =
      '<div class="gb-window-loading" role="status" aria-label="Loading app" data-i18n-aria-label="window-loading">' +
      '<div class="gb-window-loading-spinner"></div></div>' +
      '<div class="gb-window-content"></div>';
    const content = body.querySelector(".gb-window-content");
    content.innerHTML = tempDiv.innerHTML;
    // Obscura leaves stylesheet links parsed through innerHTML inert. Keep
    // the app's cascade order and lifetime by activating them in place.
    content.querySelectorAll('link[rel="stylesheet"][href]').forEach((link) => {
      if (link.sheet) return;
      const active = document.createElement("link");
      for (const attr of Array.from(link.attributes)) {
        active.setAttribute(attr.name, attr.value);
      }
      link.replaceWith(active);
    });
    const VENDOR = /(xterm|vendor\/|amd-loader|monaco|@|three\.)/;
    window.__gbLoadedScripts = window.__gbLoadedScripts || {};
    scripts.forEach((s) => {
      const src = s.getAttribute("src");
      if (src && VENDOR.test(src)) {
        if (window.__gbLoadedScripts[src]) return;
        window.__gbLoadedScripts[src] = true;
      }
      content.appendChild(s);
    });
    if (window.htmx && isLiveTarget(content)) htmx.process(content);
    if (window.i18n && typeof window.i18n.translatePage === "function") {
      window.i18n.translatePage(content);
    }
    this._revealWhenReady(body);
  },

  _revealWhenReady(body) {
    const links = Array.from(body.querySelectorAll('link[rel="stylesheet"]'));
    const mark = (state) => this._setWindowStyleState(body, state);
    const reclampAfterReveal = () => {
      const wid = body.dataset && body.dataset.windowId;
      if (!wid || !this._clampWindowIntoView) return;
      if (typeof window.requestIdleCallback === "function") {
        window.requestIdleCallback(() => this._clampWindowIntoView(wid), { timeout: 800 });
      } else {
        window.setTimeout(() => this._clampWindowIntoView(wid), 1);
      }
    };
    if (!links.length) {
      queueChromeWork(function () {
        body.classList.add("gb-window-ready");
        body.dataset.gbWindowFirstFrame = "ready";
        document.dispatchEvent(new CustomEvent("gb:window-first-frame", { detail: { windowId: body.dataset.windowId, appId: body.dataset.windowApp } }));
        mark("ready");
        reclampAfterReveal();
      });
      return;
    }
    const sheetReady = (link) => {
      try {
        return !!(link.sheet && link.sheet.cssRules && link.sheet.cssRules.length);
      } catch (e) {
        return false;  
      }
    };
    let remaining = links.length;
    let failed = 0;
    let timedOut = false;
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      body.classList.add("gb-window-ready");
      body.dataset.gbWindowFirstFrame = "ready";
      document.dispatchEvent(new CustomEvent("gb:window-first-frame", { detail: { windowId: body.dataset.windowId, appId: body.dataset.windowApp } }));
      mark(failed ? "failed" : (timedOut && remaining > 0 ? "timed-out" : "ready"));
      reclampAfterReveal();
    };
    const onOne = (ok) => {
      if (!ok) failed += 1;
      remaining -= 1;
      if (remaining <= 0) queueChromeWork(finish);
    };
    const timer = setTimeout(function () {
      timedOut = true;
      queueChromeWork(finish);
    }, 3000);
    links.forEach((link) => {
      if (sheetReady(link)) {
        onOne(true);
        return;
      }
      link.addEventListener("load", () => onOne(true));
      link.addEventListener("error", () => onOne(false));
    });
  },

  _addTaskbarDockItem(id) {
    queueChromeWork(() => {
      const center = this.getTaskbarCenter();
      if (!center) return;
      const app = (window.APPS_REGISTRY || APPS_REGISTRY).find((a) => a.id === id);
      const title = app ? (window.gbAppTitle ? window.gbAppTitle(app) : app.title) : id;
      const icon = this.getIconSvg(id);
      const dockItem = document.createElement("div");
      dockItem.id = `dock-item-${id}`;
      dockItem.className = "taskbar-dock-item";
      dockItem.title = title;
      dockItem.onclick = () => this.toggleMinimize(id);
      dockItem.innerHTML = icon;
      center.appendChild(dockItem);
    });
  },

  _trackRecent(id, title) {
    if (id === "vibe" || String(id).indexOf("vibe-") === 0) return;
    try {
      let recent = gbStoreGet("gb-recent-apps", []);
      recent = recent.filter((r) => r.id !== id);
      recent.unshift({ id, title, ts: Date.now() });
      recent = recent.slice(0, 10);
      localStorage.setItem("gb-recent-apps", JSON.stringify(recent));
    } catch (e) { window.gbLogError ? gbLogError(e, "_trackRecent") : console.error("_trackRecent", e); }
  },

  getRecentApps() {
    try {
      const recent = gbStoreGet("gb-recent-apps", []);
      const registry = window.APPS_REGISTRY || APPS_REGISTRY;
      const resolved = recent
        .filter((r) => r && r.id !== "vibe" && String(r.id).indexOf("vibe-") !== 0)
        .map((r) => registry.find((a) => a.id === r.id))
        .filter(Boolean);
      if (resolved.length !== recent.length) {
        try {
          localStorage.setItem("gb-recent-apps", JSON.stringify(
            recent.filter((r) => resolved.some((a) => a.id === (r && r.id)))
          ));
        } catch (e) { window.gbLogError ? gbLogError(e, "getRecentApps") : console.error("getRecentApps", e); }
      }
      return resolved;
    } catch (e) {
      return [];
    }
  },

  });
})(window);
