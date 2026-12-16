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
    const accessReason = WM.appAccessReason && WM.appAccessReason(appId);
    if (accessReason) {
      const known = APPS_REGISTRY.find((a) => a.id === appId);
      this._openAccessDenied(appId, known ? known.title : appId, opts, accessReason);
      return;
    }
    if (!window.GBPreviewMode.isOn() && isPreviewId(appId)) {
      this.offerPreviewApp(appId, params, opts);
      return;
    }
    const app = (window.APPS_REGISTRY || APPS_REGISTRY).find((a) => a.id === appId);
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
      appId,
      ownerId: opts.ownerId || null,
    });
    window.__gbAppParams__ = existed
      ? Object.assign({}, window.__gbAppParams__ || {}, params || {})
      : Object.assign({}, params || {});
    if (existed) {
      const rec = this.openWindows.find((w) => w.id === targetId);
      // #4152 — a deep link to an app that is already open must bring it back.
      // A minimized window kept its display:none, so selecting it from the
      // sidebar closed the drawer and left an empty workspace.
      if (rec && rec.isMinimized) this.toggleMinimize(targetId);
      if (opts.ownerId && rec) rec.ownerId = opts.ownerId;
      if (this._compactLayout && this._compactLayout.ids.indexOf(targetId) !== -1 &&
          this._compactLayout.activeId !== targetId &&
          typeof this._activateCompactWindow === "function") {
        this._activateCompactWindow(targetId);
      } else {
        // Parked/hidden by a desktop or workspace tab, but not minimized: the
        // focus pass above does not paint it, so make the host visible again.
        const host = document.getElementById(`window-${targetId}`);
        if (host && host.style.display === "none" &&
            !host.classList.contains("gb-window-parked")) {
          host.style.display = "";
        }
      }
      document.dispatchEvent(new CustomEvent("gb:deep-link", {
        detail: { appId: targetId, params: params || {} },
      }));
      return;
    }
    const record = this.openWindows.find((entry) => entry.id === targetId);
    const stillAllowed = () => this.openWindows.includes(record) && !(WM.appAccessReason && WM.appAccessReason(appId));
    const qs = Object.keys(params || {}).map((k) => `${encodeURIComponent(k)}=${encodeURIComponent(params[k])}`).join("&");
    const sep = hxGet.indexOf("?") === -1 ? "?" : "&";
    // #4152 — a failed app launch used to leave the window saying "Application
    // loading..." forever. It now paints a retry state that reloads the same
    // surface without closing the shell.
    const paintLaunchRetry = () => {
      if (!stillAllowed()) return;
      const body = document.getElementById(`window-body-${targetId}`);
      if (!body) return;
      const t = window.gbT || function (key, fallback) { return fallback; };
      this._injectBodyContent(targetId,
        '<div class="gb-state gb-state-error" role="status" aria-live="polite">' +
        "<p>" + t("gb-state-error-desc", "The request failed. Check your connection and try again.") + "</p>" +
        '<p class="gb-state-actions"><button type="button" class="gb-btn gb-btn-primary" ' +
        'data-gb-launch-retry="1">' + t("action-retry", "Retry") + "</button></p></div>");
      const retry = body.querySelector("[data-gb-launch-retry]");
      if (retry) retry.addEventListener("click", load);
    };
    const load = () => {
      fetch(hxGet + sep + (qs ? qs + "&" : "") + "_=" + Date.now()).then((r) => {
        if (!r || r.ok === false) throw new Error("application launch failed");
        return r.text();
      }).then((html) => {
        if (!stillAllowed()) return;
        const body = document.getElementById(`window-body-${targetId}`);
        if (body) this._injectBodyContent(targetId, html);
        document.dispatchEvent(new CustomEvent("gb:deep-link", {
          detail: { appId: targetId, params: params || {} },
        }));
        this._clampWindowIntoView(targetId);
      }).catch(() => {
        paintLaunchRetry();
      });
    };
    load();
  },

  _openAccessDenied(appId, title, opts, reason) {
    if (reason === "login") return this._openLoginRequired(appId, title, opts);
    this.closeStartMenu();
    const t = window.gbT || function (_, fallback) { return fallback; };
    this.open(appId, t("app-admin-only-title", "Administrator only"), "", {
      ownerId: opts.ownerId || null,
      accessPlaceholder: true,
    });
    const body = document.getElementById(`window-body-${appId}`);
    if (body) this._injectBodyContent(appId,
      '<div class="gb-state gb-state-error" role="status" aria-live="polite"><p>' +
      t("app-admin-only-body", "This console is available to administrator accounts only.") + "</p></div>");
  },

  _openLoginRequired(appId, title, opts) {
    this.closeStartMenu();
    this.open(appId, title, "", { ownerId: (opts && opts.ownerId) || null, accessPlaceholder: true });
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
        if (target.handoff === "goal" && window.GBEntityChat &&
            typeof window.GBEntityChat.planGoal === "function") {
          // #3542 — the shared handoff inserts an editable draft, keeps the
          // existing one and never calls the retired planner or sends a turn.
          window.GBEntityChat.planGoal();
          return;
        }
        this.openDeepLink(target.app, target.params || {}, { ownerId: opts.ownerId || null });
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
    window.GBOpen.external(url);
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
      if (el && this._snapModeAvailable() && !el.classList.contains("gb-window-sheet")) {
        this._restoreFloatingState(el, obj.floatingState);
        obj.floatingState = null;
      } else {
        obj.restoreSnapOnDesktop = true;
      }
      obj.snapLayout = null;
    }
    // #3661 — a restored rectangle was clamped for the viewport it was saved
    // in. After a shrink (or a wider display) it can exceed the usable
    // workspace, so the restore always ends with the workspace clamp.
    if (typeof this._clampWindowIntoView === "function") {
      this._clampWindowIntoView(id);
    }
    this._ensureWindowStyles(id);
    this._syncWindowWidthState(id);
    this.focus(id);
  },

  snapWindow(id, layout, dragFloating) {
    const obj = this.openWindows.find((w) => w.id === id);
    const el = document.getElementById(`window-${id}`);
    if (!this.canSnapWindow(obj, el)) return false;
    const rect = this.resolveSnapRect(layout, id);
    if (!rect) return false;
    if (obj.isMaximized) this.toggleMaximize(id);
    if (obj.restoreSnapOnDesktop || el.classList.contains("gb-window-sheet")) {
      this._clampWindowIntoView(id);
    }
    if (!obj.floatingState) obj.floatingState = dragFloating || this._readFloatingState(el);
    this._applySnapRect(el, rect);
    obj.snapLayout = layout;
    this._syncWindowWidthState(id);
    this.focus(id);
    return true;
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
