(function (window) {
  "use strict";
  var WM = window.__GBWindowManager;
  if (!WM) return;
  var WindowManager = WM.WindowManager;
  var APPS_REGISTRY = WM.APPS_REGISTRY;
  var isPreviewId = WM.isPreviewId;

  // #3378 — Preview is internal and contextual: the caller hands it the
  // conversation and the file path it must render. The context aliases are
  // normalized here so every caller (chat link, server command, stored pin
  // migration or another app's file association) reaches the same window.
  function isInternalSurface(appId) {
    return !!(WM.isInternalAppId && WM.isInternalAppId(appId));
  }
  function normalizeContextParams(appId, params) {
    if (appId !== "preview") return params || {};
    var next = Object.assign({}, params || {});
    if (!next.path && next.file) next.path = next.file;
    if (!next.conversation && next.conversation_id) {
      next.conversation = next.conversation_id;
    }
    return next;
  }

  WM.defineMethods(WindowManager.prototype, {
  openDeepLink(appId, params, opts) {
    opts = opts || {};
    // #3555 — every entry point (deep link, restored `?app=` session, pinned
    // item, search result) resolves through the one compatibility table
    // before any window is opened or any request is issued.
    const resolved = WM.resolveAppId ? WM.resolveAppId(appId, params, "deep-link") : null;
    if (resolved) {
      appId = resolved.id;
      params = resolved.params;
    }
    // #3377/#3378/#3424/#3430/#3432 — removed registry ids keep resolving:
    // aliases open the surface that replaced them, and an id with no
    // replacement explains the removal in a normal window.
    const removed = WM.REMOVED_APPS && WM.REMOVED_APPS[appId];
    if (removed) {
      const t = window.gbT ? window.gbT : function (k, f) { return f; };
      this.closeStartMenu();
      this.open(appId, t("app-removed-title", "App removed"), "", { ownerId: opts.ownerId || null });
      const body = document.getElementById(`window-body-${appId}`);
      if (body) {
        this._injectBodyContent(appId,
          '<div class="gb-state gb-state-empty" role="status" aria-live="polite"><p>' +
          t(removed.key, removed.fallback) + "</p>" +
          this._removedActionsHtml(removed, t) + "</div>");
        this._bindRemovedActions(appId, removed, opts);
      }
      return;
    }
    const alias = WM.APP_ALIASES && WM.APP_ALIASES[appId];
    if (alias) {
      const aliasParams = WM.APP_ALIAS_PARAMS && WM.APP_ALIAS_PARAMS[appId];
      params = Object.assign({}, aliasParams || {}, params || {});
      appId = alias;
    }
    params = normalizeContextParams(appId, params);
    // #3378 — an internal surface belongs to the window the user came from.
    // Callers that do not name an owner (toast actions, server links) inherit
    // the active window, so closing Preview returns focus to Chat/Drive/Mail.
    if (isInternalSurface(appId) && (!opts.ownerId || opts.ownerId === appId)) {
      const caller = this.activeWindowId;
      if (caller && caller !== appId) {
        opts = Object.assign({}, opts, { ownerId: caller });
      }
    }
    // #3436 — administrator-only surfaces never open for another account.
    if (typeof WM.isAdminAppId === "function" && WM.isAdminAppId(appId) &&
        !(typeof WM.canSeeAdminApps === "function" && WM.canSeeAdminApps())) {
      this.closeStartMenu();
      this.open(appId, window.gbT ? window.gbT("app-admin-only-title", "Administrator only") : "Administrator only", "", { ownerId: opts.ownerId || null });
      const deniedBody = document.getElementById(`window-body-${appId}`);
      if (deniedBody) {
        const t = window.gbT ? window.gbT : function (k, f) { return f; };
        this._injectBodyContent(appId,
          '<div class="gb-state gb-state-error" role="status" aria-live="polite"><p>' +
          t("app-admin-only-body", "This console is available to administrator accounts only.") + "</p></div>");
      }
      return;
    }
    if (!window.GBPreviewMode.isOn() && isPreviewId(appId)) {
      this.offerPreviewApp(appId, params, opts);
      return;
    }
    const app = (window.APPS_REGISTRY || APPS_REGISTRY).find((a) => a.id === appId);
    const known = APPS_REGISTRY.find((a) => a.id === appId);
    if (!app && known && typeof WM.isAuthWithheldApp === "function" && WM.isAuthWithheldApp(appId)) {
      this._openLoginRequired(appId, known.title || appId, opts);
      return;
    }
    const title = app
      ? window.gbAppTitle
        ? window.gbAppTitle(app)
        : app.title
      : appId;
    const hxGet = app
      ? app.hxGet
      : resolved && resolved.url
        ? resolved.url
        : `/suite/partials/${appId}.html`;
    this.closeStartMenu();
    const forceNew = opts.new === true;
    const targetId = forceNew ? `${appId}-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e4)}` : appId;
    const existed = !forceNew && this.getWindow(targetId) !== null;
    this.open(targetId, title, "", {
      noMaximize: appId === "vibe",
      ownerId: opts.ownerId || null,
    });
    window.__gbAppParams__ = existed
      ? Object.assign({}, window.__gbAppParams__ || {}, params || {})
      : Object.assign({}, params || {});
    if (existed) {
      if (opts.ownerId) {
        const rec = this.openWindows.find((w) => w.id === targetId);
        if (rec) rec.ownerId = opts.ownerId;
      }
      document.dispatchEvent(new CustomEvent("gb:deep-link", {
        detail: { appId: targetId, params: params || {} },
      }));
      return;
    }
    const qs = Object.keys(params || {}).map((k) => `${encodeURIComponent(k)}=${encodeURIComponent(params[k])}`).join("&");
    const sep = hxGet.indexOf("?") === -1 ? "?" : "&";
    fetch(hxGet + sep + (qs ? qs + "&" : "") + "_=" + Date.now()).then((r) => r.text()).then((html) => {
      const body = document.getElementById(`window-body-${targetId}`);
      if (body) this._injectBodyContent(targetId, html);
      document.dispatchEvent(new CustomEvent("gb:deep-link", {
        detail: { appId: targetId, params: params || {} },
      }));
      this._clampWindowIntoView(targetId);
    }).catch(() => {
      const body = document.getElementById(`window-body-${targetId}`);
      if (body) this._injectBodyContent(targetId, `<div style="padding:20px"><h3>${title}</h3><p>Application loading...</p></div>`);
    });
  },

  _openLoginRequired(appId, title, opts) {
    this.closeStartMenu();
    this.open(appId, title, "", { ownerId: (opts && opts.ownerId) || null });
    const body = document.getElementById(`window-body-${appId}`);
    if (!body) return;
    const t = (k, f) => window.gbT ? window.gbT(k, f) : f;
    const url = (window.GB_LOGIN_URL || "/login") + "?return_to=" + encodeURIComponent(window.location.href);
    this._injectBodyContent(appId, '<div style="padding:20px"><p>' +
      t("cloud-appstores-login-first", "Please login first") + '</p><a href="' + url + '">' +
      t("auth-go-to-login", "Go to Login") + '</a></div>');
  },

  // #3555 — a removed app offers a permitted destination (when one exists) and
  // a dismissible explanation. No blank shell, no second request.
  _removedActionsHtml(removed, t) {
    t = t || function (k, f) { return f; };
    const parts = [];
    const target = removed && removed.destination;
    if (target && target.app) {
      const appTitle = t(target.titleKey || "app-chat-name", "Chat");
      const label = target.actionKey
        ? t(target.actionKey, "Plan in Chat")
        : window["gbT"]
          ? window["gbT"]("palette-open-app", "Open {app}", { app: appTitle })
          : "Open " + appTitle;
      parts.push('<button type="button" class="gb-btn gb-btn-primary" data-gb-removed-open="1">' +
        label + "</button>");
    }
    parts.push('<button type="button" class="gb-btn" data-gb-removed-close="1">' +
      t("action-close", "Close") + "</button>");
    return '<p class="gb-state-actions">' + parts.join(" ") + "</p>";
  },

  _bindRemovedActions(appId, removed, opts) {
    const body = document.getElementById(`window-body-${appId}`);
    if (!body || typeof body.querySelector !== "function") return;
    const closeBtn = body.querySelector("[data-gb-removed-close]");
    if (closeBtn) closeBtn.addEventListener("click", () => this.close(appId));
    const target = removed && removed.destination;
    const openBtn = body.querySelector("[data-gb-removed-open]");
    if (openBtn && target && target.app) {
      openBtn.addEventListener("click", (event) => {
        if (event && event.preventDefault) event.preventDefault();
        this.close(appId);
        this.openDeepLink(target.app, target.params || {}, { ownerId: opts.ownerId || null });
        if (appId === "concierge") {
          // #3542 — offer an optional blank planning prompt without sending
          // anything. An existing conversation draft is preserved untouched.
          const prompt = t("concierge-planning-prompt",
            "Help me break down a goal into concrete steps.");
          let tries = 0;
          const seed = () => {
            const input = document.getElementById("messageInput");
            if (input) {
              if (!String(input.value || "").trim()) {
                input.value = prompt;
                input.dispatchEvent(new Event("input", { bubbles: true }));
              }
              input.focus();
              return;
            }
            tries += 1;
            if (tries < 20) window.setTimeout(seed, 250);
          };
          seed();
        }
      });
    }
  },

  offerPreviewApp(appId, params, opts) {
    // #3378 — an internal surface (Preview) is contextual, never a
    // Preview-mode discovery: a stale catalog entry must not turn its deep
    // link into a modal that asks the user to enable Preview mode.
    if (isInternalSurface(appId)) {
      this.openDeepLink(appId, params, opts);
      return;
    }
    const openIt = () => {
      window.GBPreviewMode.set(true);
      if (window.WindowManager && typeof window.WindowManager.refreshAppsCatalog === "function") {
        window.WindowManager.refreshAppsCatalog();
      }
      this.openDeepLink(appId, params, opts);
    };
    const label = appId;
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      window.GBModal.confirm(
        `"${label}" is a preview app. Turn on Preview mode and open it?`,
        "Preview mode",
        openIt,
        function () {}
      );
      return;
    }
    openIt();
  },

  openToolWindow(id, title, hxGet, params, opts) {
    this.closeStartMenu();
    const existed = this.getWindow(id) !== null;
    opts = opts || {};
    this.open(id, title, "", { tool: true, ownerId: opts.ownerId || null, noMaximize: opts.noMaximize === true });
    if (existed) return;
    window.__gbAppParams__ = Object.assign({}, window.__gbAppParams__ || {}, params || {});
    const qs = Object.keys(params || {}).map((k) => `${encodeURIComponent(k)}=${encodeURIComponent(params[k])}`).join("&");
    const sep = hxGet.indexOf("?") === -1 ? "?" : "&";
    fetch(hxGet + sep + (qs ? qs + "&" : "") + "_=" + Date.now())
      .then((r) => r.text())
      .then((html) => {
        const body = document.getElementById(`window-body-${id}`);
        if (body) this._injectBodyContent(id, html);
      })
      .catch(() => {
        const body = document.getElementById(`window-body-${id}`);
        if (body) this._injectBodyContent(id, `<div style="padding:20px"><h3>${title}</h3><p>Tool window failed to load.</p></div>`);
      });
  },

  openToolWindowBody(id, title, opts) {
    opts = opts || {};
    this.closeStartMenu();
    const existed = this.getWindow(id) !== null;
    this.open(id, title, "", {
      tool: true,
      popup: !!opts.popup,
      ownerId: opts.ownerId || null,
      noMaximize: opts.noMaximize === true,
      top: typeof opts.top === "number" ? opts.top : undefined,
      left: typeof opts.left === "number" ? opts.left : undefined,
    });
    const body = document.getElementById(`window-body-${id}`);
    if (!existed && body && opts.htmlContent) {
      this._injectBodyContent(id, opts.htmlContent);
      return body;
    }
    return body;
  },

  // #3422 — the floating tool windows used to be a second confirmation
  // implementation with its own button order, keyboard handling and focus
  // behaviour. Both helpers now delegate to the one shared GBModal contract,
  // keeping their callback signatures for existing callers.
  confirmFloating(title, message, onYes, onNo, yesLabel) {
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      return window.GBModal.confirm(message, {
        title: title || undefined,
        confirmLabel: yesLabel || undefined,
        destructive: true,
        onYes: onYes,
        onNo: onNo,
      });
    }
    window.gbLogError ? window.gbLogError(new Error("GBModal unavailable"), "deeplinks:confirm") : null;
    if (onNo) onNo();
    return Promise.resolve(false);
  },

  promptFloating(title, message, defaultValue, onOk) {
    if (window.GBModal && typeof window.GBModal.prompt === "function") {
      return window.GBModal.prompt(message, defaultValue == null ? "" : String(defaultValue), {
        title: title || undefined,
        onOk: onOk,
      });
    }
    window.gbLogError ? window.gbLogError(new Error("GBModal unavailable"), "deeplinks:prompt") : null;
    if (onOk) onOk(null);
    return Promise.resolve(null);
  },

  openIsolated(appId, params) {
    const app = (window.APPS_REGISTRY || APPS_REGISTRY).find((a) => a.id === appId);
    let url = app ? app.hxGet : `/suite/partials/${appId}.html`;
    const qs = Object.keys(params || {}).map((k) => `${encodeURIComponent(k)}=${encodeURIComponent(params[k])}`).join("&");
    const sep = url.indexOf("?") === -1 ? "?" : "&";
    url = url + sep + (qs ? qs + "&" : "") + "isolated=1";
    window.open(url, "_blank", "noopener");
  },

  getApp(appId) {
    return (window.APPS_REGISTRY || APPS_REGISTRY).find((a) => a.id === appId) || null;
  },

  listWindows() {
    return this.openWindows.slice();
  },

  getWindow(id) {
    return this.openWindows.find((w) => w.id === id) || null;
  },

  minimizeWindow(id) {
    this.toggleMinimize(id);
  },

  maximizeWindow(id) {
    this.toggleMaximize(id);
  },

  focusWindow(id) {
    this.focus(id);
  },

  restoreWindow(id) {
    const obj = this.openWindows.find((w) => w.id === id);
    if (!obj) return;
    if (obj.isMinimized) this.toggleMinimize(id);
    if (obj.isMaximized) this.toggleMaximize(id);
    if (obj.snapLayout) {
      const el = document.getElementById(`window-${id}`);
      if (el && obj.previousState) {
        el.style.left = obj.previousState.left;
        el.style.top = obj.previousState.top;
        el.style.width = obj.previousState.width;
        el.style.height = obj.previousState.height;
        delete obj.snapLayout;
      }
    }
    this._ensureWindowStyles(id);
    this._syncWindowWidthState(id);
    this.focus(id);
  },

  snapWindow(id, layout) {
    const obj = this.openWindows.find((w) => w.id === id);
    if (!obj) return;
    const el = document.getElementById(`window-${id}`);
    if (!el) return;
    const L = {
      left: { x: 0, y: 0, w: 0.5, h: 1 },
      right: { x: 0.5, y: 0, w: 0.5, h: 1 },
      top: { x: 0, y: 0, w: 1, h: 0.5 },
      bottom: { x: 0, y: 0.5, w: 1, h: 0.5 },
      "top-left": { x: 0, y: 0, w: 0.5, h: 0.5 },
      "top-right": { x: 0.5, y: 0, w: 0.5, h: 0.5 },
      "bottom-left": { x: 0, y: 0.5, w: 0.5, h: 0.5 },
      "bottom-right": { x: 0.5, y: 0.5, w: 0.5, h: 0.5 },
      "third-left": { x: 0, y: 0, w: 1 / 3, h: 1 },
      "third-right": { x: 1 / 3, y: 0, w: 2 / 3, h: 1 },
    };
    const l = L[layout];
    if (!l) return;
    if (obj.isMaximized) this.toggleMaximize(id);
    const pad = 4;
    el.style.left = `${l.x * window.innerWidth + pad}px`;
    el.style.top = `${l.y * window.innerHeight + pad}px`;
    el.style.width = `${l.w * window.innerWidth - pad * 2}px`;
    el.style.height = `${l.h * window.innerHeight - pad * 2}px`;
    el.style.borderRadius = "0";
    obj.isMaximized = false;
    obj.snapLayout = layout;
    obj.previousState = { width: el.style.width, height: el.style.height, top: el.style.top, left: el.style.left };
    this.focus(id);
  },
  });
})(window);

(function () {
  document.addEventListener("gb-doc-delta", function (e) {
    var d = (e && e.detail) || {};
    if (!d.app) return;
    if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
      window.WindowManager.openDeepLink(d.app, { delta: JSON.stringify(d), file: d.file, bucket: d.bucket }, { new: false });
    }
  });
})();
