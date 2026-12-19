(function (window) {
  "use strict";
  var WM = window.__GBWindowManager;
  if (!WM) return;
  var WindowManager = WM.WindowManager;

  WM.defineMethods(WindowManager.prototype, {
  focus(id) {
    this.activeWindowId = id;
    const el = document.getElementById(`window-${id}`);
    if (el) {
      el.style.zIndex = this.zIndexCounter++;
      el.classList.add("window-focused");
    }
    this.openWindows.forEach((w) => {
      if (w.id !== id) {
        const other = document.getElementById(`window-${w.id}`);
        if (other) other.classList.remove("window-focused");
      }
    });

    const obj = this.openWindows.find((w) => w.id === id);
    if (obj) document.title = `${obj.title} - General Bots`;
    if (el) this._syncResizeGrip(el);
    this._updateDockActive();
    document.dispatchEvent(new CustomEvent("gb-window-focus", { detail: obj || { id } }));
  },

  _updateDockActive() {
    const center = this.getTaskbarCenter();
    if (!center) return;
    center.querySelectorAll(".taskbar-dock-item").forEach((item) => item.classList.remove("active"));
    if (this.activeWindowId) {
      const active = document.getElementById(`dock-item-${this.activeWindowId}`);
      if (active) active.classList.add("active");
    }
  },

  close(id, opts) {
    const host = document.getElementById(`window-${id}`);
    const app = host && host.querySelector && host.querySelector("[data-gb-app]");
    // Editors may need to finish an in-flight write before losing their DOM.
    // A second click must not enqueue another save or close a reopened window.
    if (app && typeof app.gbBeforeClose === "function"
        && (!opts || opts.approvedWindow !== host)) {
      if (host.gbClosing) return host.gbClosing;
      const focused = document.activeElement;
      if (focused && host.contains(focused)) focused.blur();
      host.inert = true;
      host.gbClosing = Promise.resolve().then(() => app.gbBeforeClose())
        .then(ok => {
          if (ok === true && document.getElementById(`window-${id}`) === host) {
            return this.close(id, Object.assign({}, opts, { approvedWindow: host }));
          }
        })
        .catch(error => console.warn("Could not close editor", error))
        .finally(() => { host.inert = false; delete host.gbClosing; });
      return host.gbClosing;
    }
    // #3379 — every close goes through the shared guard (see
    // 04b_close_all.js). `_closeNow` is the raw teardown and only runs once
    // the guard allows it; without 04b loaded it keeps the old behaviour.
    if (typeof this._requestClose === "function") return this._requestClose(id, opts);
    this._closeNow(id, opts);
  },

  _closeNow(id, opts) {
    opts = opts || {};
    if (this._systemMenuId === id && typeof this.closeSystemMenu === "function") this.closeSystemMenu(false);
    const closing = this.openWindows.find((w) => w.id === id) || null;
    // #3378 — a contextual window (Preview) belongs to the app that opened it;
    // closing it returns focus to that caller instead of dropping the user on
    // an unfocused desktop. Forced child teardown (a parent closing) skips it.
    const ownerId = closing && closing.ownerId;
    if (id === "vibe" && this.getWindow(id)) {
      try {
        localStorage.setItem("gb.vibe.closed", "1");
      } catch (e) {
      }
    }
    const children = this.openWindows
      .filter((w) => w.ownerId === id)
      .map((w) => w.id);
    children.forEach((childId) => this._closeNow(childId, { force: true }));

    const el = document.getElementById(`window-${id}`);
    if (el && typeof this.exitFullscreen === "function" && this.isFullscreen(id)) {
      this.exitFullscreen(id);
    }
    if (el) {
      if (el._gbWidthObserver) {
        el._gbWidthObserver.disconnect();
        el._gbWidthObserver = null;
      }
      if (this.useGlassWindows && !opts.immediate) {
        el.classList.add("closing");
        setTimeout(() => el.remove(), 200);
      } else {
        el.remove();
      }
    }
    const dockEl = document.getElementById(`dock-item-${id}`);
    if (dockEl) dockEl.remove();
    this.openWindows = this.openWindows.filter((w) => w.id !== id);
    if (this.activeWindowId === id) {
      this.activeWindowId = null;
      this._updateDockActive();
      if (this.openWindows.length === 0) {
        document.title = window.gbT
          ? window.gbT("desktop-document-title", "General Bots Desktop")
          : "General Bots Desktop";
      }
    }
    if (!opts.force && ownerId && ownerId !== id && this.getWindow(ownerId)) {
      this.focus(ownerId);
    }
    document.dispatchEvent(new CustomEvent("gb-window-close", { detail: { id } }));
    document.dispatchEvent(new CustomEvent("gb-window-changed", { detail: { action: "close", id } }));
  },

  toggleMinimize(id) {
    const obj = this.openWindows.find((w) => w.id === id);
    if (!obj) return;
    const el = document.getElementById(`window-${id}`);
    if (!el) return;
    if (typeof this.isFullscreen === "function" && this.isFullscreen(id)) {
      this.exitFullscreen(id);
    }
    if (obj.isMinimized) {
      el.style.display = "flex";
      obj.isMinimized = false;
      if (obj.snapLayout) this._reflowSnappedWindows?.();
      this.focus(id);
    } else {
      el.style.display = "none";
      obj.isMinimized = true;
      if (this.activeWindowId === id) {
        this.activeWindowId = null;
        this._updateDockActive();
      }
    }
  },

  toggleMaximize(id) {
    const obj = this.openWindows.find((w) => w.id === id);
    if (!obj || obj.noMaximize) return;
    const el = document.getElementById(`window-${id}`);
    if (!el) return;
    if (obj.isMaximized) {
      el.style.width = obj.previousState.width;
      el.style.height = obj.previousState.height;
      el.style.top = obj.previousState.top;
      el.style.left = obj.previousState.left;
      el.style.borderRadius = obj.previousState.borderRadius || "";
      el.classList.remove("window-maximized-target");
      obj.isMaximized = false;
      const anyMaximized = this.openWindows.some((w) => w.isMaximized);
      if (!anyMaximized) document.body.classList.remove("window-maximized");
      // #3661 — `previousState` was clamped for the viewport it was captured
      // in. Leaving maximized mode on a smaller workspace must not restore the
      // window off the right/bottom edge (title bar controls stay reachable).
      if (typeof this._clampWindowIntoView === "function") {
        this._clampWindowIntoView(id);
      }
    } else {
      obj.previousState = { width: el.style.width, height: el.style.height, top: el.style.top, left: el.style.left, borderRadius: el.style.borderRadius };
      el.style.width = "100%";
      el.style.height = "100%";
      el.style.top = "0";
      el.style.left = "0";
      el.style.borderRadius = "0";
      el.classList.add("window-maximized-target");
      obj.isMaximized = true;
      document.body.classList.add("window-maximized");
    }
    this._saveWindowPreference(id, obj.isMaximized);
    this._syncWindowWidthState(id);
    this.focus(id);
  },

  _baseAppId(id) {
    return String(id || "").split("-")[0];
  },

  _windowPreferences() {
    try {
      return gbStoreGet("gb.window.prefs.v1", {}) || {};
    } catch (e) {
      return {};
    }
  },

  _saveWindowPreference(id, maximized) {
    const base = this._baseAppId(id);
    try {
      const prefs = this._windowPreferences();
      prefs[base] = Object.assign({}, prefs[base], { maximized: !!maximized });
      localStorage.setItem("gb.window.prefs.v1", JSON.stringify(prefs));
    } catch (e) {
    }
  },

  _applyWindowPreference(id) {
    const obj = this.openWindows.find((w) => w.id === id);
    if (!obj || obj.isMaximized) return;
    const base = this._baseAppId(id);
    const prefs = this._windowPreferences();
    const known = prefs[base] && typeof prefs[base].maximized === "boolean";
    const wantMax = known ? prefs[base].maximized : base === "chat";
    if (wantMax) this.toggleMaximize(id);
  },

  _suppressGestureClick() {
    const block = (e) => {
      e.preventDefault();
      e.stopPropagation();
    };
    const remove = () => {
      clearTimeout(timer);
      document.removeEventListener("click", block, true);
      document.removeEventListener("dblclick", block, true);
    };
    const timer = setTimeout(remove, 250);
    document.addEventListener("click", block, true);
    document.addEventListener("dblclick", block, true);
  },

  _syncResizeGrip(el) {
    const grip = el.querySelector(":scope > .window-resize-grip");
    if (!grip) return;
    const id = el.id.replace("window-", "");
    const wd = this.openWindows.find((w) => w.id === id);
    const show = !this._isSheetMode()
      && !el.classList.contains("window-settings-modal")
      && !el.classList.contains("window-popup")
      && !(this.isFullscreen && this.isFullscreen(id))
      && !(wd && wd.isMaximized && !wd.noMaximize);
    grip.style.display = show ? "" : "none";
    grip.setAttribute("aria-hidden", show ? "false" : "true");
    grip.setAttribute("tabindex", show ? "0" : "-1");
  },

  _systemMenuEl(id) {
    return document.getElementById("window-system-menu-" + id);
  },

  closeSystemMenu(restoreFocus) {
    const openId = this._systemMenuId;
    const menu = openId ? this._systemMenuEl(openId) : document.querySelector(".window-system-menu");
    if (menu && menu.parentNode) menu.parentNode.removeChild(menu);
    if (openId) {
      const trigger = document.querySelector('.window-header-lead[data-system-menu-window="' + openId + '"]');
      if (trigger) trigger.setAttribute("aria-expanded", "false");
    }
    document.querySelectorAll(".window-header-lead[aria-expanded='true']").forEach((t) => t.setAttribute("aria-expanded", "false"));
    this._systemMenuId = null;
    this._systemMenuTrigger = null;
    if (this._systemMenuDocHandler) {
      document.removeEventListener("click", this._systemMenuDocHandler, true);
      this._systemMenuDocHandler = null;
    }
    if (this._systemMenuKeyHandler) {
      document.removeEventListener("keydown", this._systemMenuKeyHandler, true);
      this._systemMenuKeyHandler = null;
    }
    if (this._systemMenuBlurHandler) {
      window.removeEventListener("blur", this._systemMenuBlurHandler);
      this._systemMenuBlurHandler = null;
    }
    if (this._systemMenuFocusOutHandler) {
      document.removeEventListener("blur", this._systemMenuFocusOutHandler, true);
      this._systemMenuFocusOutHandler = null;
    }
    if (restoreFocus && this._systemMenuReturnFocus && typeof this._systemMenuReturnFocus.focus === "function") {
      try { this._systemMenuReturnFocus.focus(); } catch (_e) { }
    }
    this._systemMenuReturnFocus = null;
  },

  _systemMenuAction(id, action) {
    this.closeSystemMenu(false);
    if (action === "minimize") this.toggleMinimize(id);
    else if (action === "maximize") this.toggleMaximize(id);
    else if (action === "close") this.close(id);
  },

  openSystemMenu(id, trigger) {
    this.closeSystemMenu(false);
    const obj = this.openWindows.find((w) => w.id === id);
    if (!obj) return;
    if (trigger && trigger.setAttribute) {
      trigger.setAttribute("data-system-menu-window", id);
      trigger.setAttribute("aria-expanded", "true");
    }
    const menu = document.createElement("div");
    menu.id = "window-system-menu-" + id;
    menu.className = "window-system-menu";
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-label", window.gbT ? window.gbT("window-menu", "Window menu") : "Window menu");
    menu.setAttribute("data-window-id", id);
    const rect = trigger && trigger.getBoundingClientRect ? trigger.getBoundingClientRect() : null;
    const left = rect && rect.left ? Math.round(rect.left) : 12;
    const top = rect && rect.bottom ? Math.round(rect.bottom + 2) : 40;
    menu.style.position = "fixed";
    menu.style.left = left + "px";
    menu.style.top = top + "px";
    const items = [];
    items.push({ action: "minimize", key: obj.isMinimized ? "window-restore" : "window-minimize", fallback: obj.isMinimized ? "Restore" : "Minimize" });
    if (!obj.noMaximize && !obj.tool) {
      const maxed = obj.isMaximized;
      items.push({ action: "maximize", key: maxed ? "window-restore" : "window-maximize", fallback: maxed ? "Restore" : "Maximize" });
    }
    items.push({ action: "close", key: "window-close", fallback: "Close", danger: true });
    items.forEach((item) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "window-system-menu-item" + (item.danger ? " window-system-menu-danger" : "");
      btn.setAttribute("role", "menuitem");
      btn.setAttribute("data-system-action", item.action);
      btn.textContent = window.gbT ? window.gbT(item.key, item.fallback) : item.fallback;
      btn.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
        this._systemMenuAction(id, item.action);
      });
      menu.appendChild(btn);
    });
    document.body.appendChild(menu);
    this._systemMenuId = id;
    this._systemMenuTrigger = trigger || null;
    this._systemMenuReturnFocus = trigger || null;
    const first = menu.querySelector("button");
    if (first && typeof first.focus === "function") {
      try { first.focus(); } catch (_e) { }
    }
    this._systemMenuDocHandler = (e) => {
      const target = e && e.target;
      if (menu.contains && target && menu.contains(target)) return;
      if (target && target.closest && (target.closest(".window-system-menu") || target.closest(".window-header-lead"))) return;
      this.closeSystemMenu(false);
    };
    this._systemMenuKeyHandler = (e) => {
      if (!e) return;
      if (e.key === "Escape" || e.key === "Esc") {
        e.preventDefault();
        e.stopPropagation();
        this.closeSystemMenu(true);
        return;
      }
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      const buttons = Array.from(menu.querySelectorAll("button"));
      if (!buttons.length) return;
      const idx = buttons.indexOf(document.activeElement);
      const next = e.key === "ArrowDown" ? (idx + 1) % buttons.length : (idx - 1 + buttons.length) % buttons.length;
      e.preventDefault();
      buttons[next].focus();
    };
    this._systemMenuBlurHandler = () => this.closeSystemMenu(false);
    this._systemMenuFocusOutHandler = (e) => {
      const next = e && e.relatedTarget;
      if (next && menu.contains && menu.contains(next)) return;
      if (next && trigger && (next === trigger || (trigger.contains && trigger.contains(next)))) return;
      this.closeSystemMenu(false);
    };
    document.addEventListener("click", this._systemMenuDocHandler, true);
    document.addEventListener("keydown", this._systemMenuKeyHandler, true);
    window.addEventListener("blur", this._systemMenuBlurHandler);
    document.addEventListener("blur", this._systemMenuFocusOutHandler, true);
  },

  toggleSystemMenu(id, trigger, event) {
    if (event) {
      if (event.__gbSystemMenuHandled) return;
      event.__gbSystemMenuHandled = true;
      if (typeof event.stopPropagation === "function") event.stopPropagation();
      if (typeof event.preventDefault === "function") event.preventDefault();
      if (Number(event.detail) > 1) {
        this.handleSystemMenuDoubleClick(id, trigger);
        return;
      }
    }
    if (this._systemMenuId === id && this._systemMenuEl(id)) {
      this.closeSystemMenu(true);
      return;
    }
    this.openSystemMenu(id, trigger);
  },

  handleSystemMenuDoubleClick(id, trigger) {
    if (!this._systemMenuEl(id)) this.openSystemMenu(id, trigger);
  },

  _bindSystemMenuTrigger(header) {
    const trigger = header && header.querySelector ? header.querySelector(".window-header-lead") : null;
    if (!trigger || typeof trigger.addEventListener !== "function") return;
    trigger.addEventListener("click", (e) => {
      if (e && e.__gbSystemMenuHandled) return;
      const host = trigger.closest && trigger.closest(".window-element-glass, .window-element");
      const id = String(trigger.getAttribute("data-system-menu-window") || "").trim()
        || (host ? String(host.id || "").replace(/^window-/, "") : "");
      if (!id) return;
      this.toggleSystemMenu(id, trigger, e);
    });
    trigger.addEventListener("dblclick", (e) => {
      if (e && typeof e.preventDefault === "function") e.preventDefault();
      if (e && typeof e.stopPropagation === "function") e.stopPropagation();
      const host = trigger.closest && trigger.closest(".window-element-glass, .window-element");
      const id = String(trigger.getAttribute("data-system-menu-window") || "").trim()
        || (host ? String(host.id || "").replace(/^window-/, "") : "");
      if (id) this.handleSystemMenuDoubleClick(id, trigger);
    });
    trigger.addEventListener("keydown", (e) => {
      if (!e) return;
      if (e.key === "Escape") { e.preventDefault(); this.closeSystemMenu(true); return; }
      if (e.key !== "Enter" && e.key !== " ") return;
      e.preventDefault();
      const host = trigger.closest && trigger.closest(".window-element-glass, .window-element");
      const id = String(trigger.getAttribute("data-system-menu-window") || "").trim()
        || (host ? String(host.id || "").replace(/^window-/, "") : "");
      if (id) this.toggleSystemMenu(id, trigger, e);
    });
  },

  _makeDraggable(el) {
    const header = el.querySelector(".window-header-glass") || el.querySelector(".window-header");
    if (!header) return;
    this._bindSystemMenuTrigger(header);
    let dragging = false, pointerId = null, startX = 0, startY = 0;
    let initialLeft = 0, initialTop = 0, moved = false, previousUserSelect = "", dragFloating;

    const endDrag = () => {
      if (!dragging) return;
      dragging = false;
      document.body.style.userSelect = previousUserSelect;
      if (pointerId != null) {
        try { header.releasePointerCapture(pointerId); } catch (_e) { window.gbLogError ? gbLogError(_e, "endDrag") : console.error("endDrag", _e); }
      }
      pointerId = null;
      document.removeEventListener("pointermove", onMove);
      document.removeEventListener("pointerup", onUp);
      document.removeEventListener("pointercancel", onUp);
      if (moved) this._suppressGestureClick();
      moved = false;
    };

    const onDown = (e) => {
      if (e.pointerType === "mouse" && e.button !== 0) return;
      if (e.target.closest(".window-dot") || e.target.closest("button") || e.target.closest(".window-resize-grip") || e.target.closest(".window-header-lead")) return;
      const id = el.id.replace("window-", "");
      this.focus(id);
      if (this._isSheetMode() || (this._isCompactLayout && this._isCompactLayout())) return;
      if (this.isFullscreen && this.isFullscreen(id)) return;
      const wd = this.openWindows.find((w) => w.id === id);
      if (wd && wd.isMaximized && !wd.noMaximize) this.toggleMaximize(id);
      dragging = true;
      dragFloating = null;
      moved = false;
      pointerId = e.pointerId;
      startX = e.clientX;
      startY = e.clientY;
      initialLeft = parseInt(el.style.left || "0", 10) || 0;
      initialTop = parseInt(el.style.top || "0", 10) || 0;
      previousUserSelect = document.body.style.userSelect;
      document.body.style.userSelect = "none";
      try { header.setPointerCapture(e.pointerId); } catch (_e) { window.gbLogError ? gbLogError(_e, "onDown") : console.error("onDown", _e); }
      document.addEventListener("pointermove", onMove);
      document.addEventListener("pointerup", onUp);
      document.addEventListener("pointercancel", onUp);
    };

    const onMove = (e) => {
      if (!dragging || e.pointerId !== pointerId) return;
      if (this._isSheetMode() || (this._isCompactLayout && this._isCompactLayout())) {
        endDrag();
        window.GBSnapAssist?.finishDrag(el.id.replace("window-", ""));
        return;
      }
      const dx = e.clientX - startX;
      const dy = e.clientY - startY;
      if (!moved && (Math.abs(dx) > 3 || Math.abs(dy) > 3)) {
        moved = true;
        const id = el.id.replace("window-", "");
        const wd = this.openWindows.find((w) => w.id === id);
        if (wd && wd.snapLayout) {
          dragFloating = wd.floatingState;
          this.restoreWindow(id);
          initialLeft = parseFloat(el.style.left) || 0;
          initialTop = parseFloat(el.style.top) || 0;
        }
      }
      if (!moved) return;
      el.style.left = `${Math.max(-200, initialLeft + dx)}px`;
      el.style.top = `${Math.max(0, initialTop + dy)}px`;
      window.GBSnapAssist?.previewDrag(el.id.replace("window-", ""), e.clientX, e.clientY);
    };

    const onUp = (e) => {
      if (e && pointerId != null && e.pointerId !== pointerId) return;
      const drop = moved && e && e.type === "pointerup" ? e : null;
      endDrag();
      window.GBSnapAssist?.finishDrag(el.id.replace("window-", ""), drop, dragFloating);
    };

    header.style.touchAction = "none";
    header.addEventListener("pointerdown", onDown);
    header.addEventListener("dblclick", (e) => {
      if (e.target.closest(".window-dot") || e.target.closest("button") || e.target.closest(".window-header-lead") || e.target.closest(".window-system-menu")) return;
      if (this._isSheetMode()) return;
      const id = el.id.replace("window-", "");
      if (this.isFullscreen && this.isFullscreen(id)) return;
      const wd = this.openWindows.find((w) => w.id === id);
      if (wd && !wd.noMaximize) this.toggleMaximize(id);
    });
    el.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "mouse" && e.button !== 0) return;
      this.focus(el.id.replace("window-", ""));
    }, true);
  },

  _makeResizable(el) {
    if (el.classList.contains("window-popup")) {
      el.style.resize = "none";
      el.style.overflow = "hidden";
      return;
    }
    el.style.resize = "none";
    el.style.overflow = "hidden";
    let grip = el.querySelector(":scope > .window-resize-grip");
    if (!grip) {
      grip = document.createElement("div");
      grip.className = "window-resize-grip";
      grip.setAttribute("role", "button");
      grip.setAttribute("tabindex", "0");
      grip.setAttribute("data-i18n-aria-label", "window-resize-grip");
      grip.setAttribute("aria-label", window.gbT
        ? window.gbT("window-resize-grip", "Resize window")
        : "Resize window");
      el.appendChild(grip);
    }
    this._syncResizeGrip(el);

    let resizing = false, pointerId = null, startX = 0, startY = 0;
    let startW = 0, startH = 0, moved = false, previousUserSelect = "";
    const id = el.id.replace("window-", "");

    const canResize = () => {
      if (this._isSheetMode()) return false;
      if (el.classList.contains("window-settings-modal")) return false;
      if (this.isFullscreen && this.isFullscreen(id)) return false;
      const wd = this.openWindows.find((w) => w.id === id);
      return !(wd && wd.isMaximized && !wd.noMaximize);
    };

    const endResize = () => {
      if (!resizing) return;
      resizing = false;
      document.body.style.userSelect = previousUserSelect;
      if (pointerId != null) {
        try { grip.releasePointerCapture(pointerId); } catch (_e) { window.gbLogError ? gbLogError(_e, "endResize") : console.error("endResize", _e); }
      }
      pointerId = null;
      document.removeEventListener("pointermove", onResizeMove);
      document.removeEventListener("pointerup", onResizeUp);
      document.removeEventListener("pointercancel", onResizeUp);
      if (moved) this._suppressGestureClick();
      moved = false;
      this._clampWindowIntoView(id);
    };

    const onResizeMove = (e) => {
      if (!resizing || e.pointerId !== pointerId) return;
      if (!canResize()) { endResize(); return; }
      const b = this._viewportBounds();
      const left = parseInt(el.style.left || "0", 10) || 0;
      const top = parseInt(el.style.top || "0", 10) || 0;
      const maxW = Math.max(320, b.width - b.margin * 2 - left);
      const maxH = Math.max(200, b.bottom - top - b.margin);
      const w = Math.min(Math.max(320, startW + e.clientX - startX), maxW);
      const h = Math.min(Math.max(200, startH + e.clientY - startY), maxH);
      if (Math.abs(w - startW) > 3 || Math.abs(h - startH) > 3) moved = true;
      el.style.width = `${Math.floor(w)}px`;
      el.style.height = `${Math.floor(h)}px`;
    };

    const onResizeUp = (e) => {
      if (e && pointerId != null && e.pointerId !== pointerId) return;
      endResize();
    };

    grip.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "mouse" && e.button !== 0) return;
      if (!canResize()) return;
      e.preventDefault();
      e.stopPropagation();
      this.focus(id);
      resizing = true;
      moved = false;
      pointerId = e.pointerId;
      startX = e.clientX;
      startY = e.clientY;
      const rect = el.getBoundingClientRect();
      startW = rect.width;
      startH = rect.height;
      previousUserSelect = document.body.style.userSelect;
      document.body.style.userSelect = "none";
      try { grip.setPointerCapture(e.pointerId); } catch (_e) { window.gbLogError ? gbLogError(_e, "onResizeUp") : console.error("onResizeUp", _e); }
      document.addEventListener("pointermove", onResizeMove);
      document.addEventListener("pointerup", onResizeUp);
      document.addEventListener("pointercancel", onResizeUp);
    });

    grip.addEventListener("keydown", (e) => {
      if (e.altKey || !canResize()) return;
      const step = e.shiftKey ? 48 : 16;
      const delta = { ArrowRight: [step, 0], ArrowLeft: [-step, 0], ArrowDown: [0, step], ArrowUp: [0, -step] }[e.key];
      if (!delta) return;
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const b = this._viewportBounds();
      const left = parseInt(el.style.left || "0", 10) || 0;
      const top = parseInt(el.style.top || "0", 10) || 0;
      const maxW = Math.max(320, b.width - b.margin * 2 - left);
      const maxH = Math.max(200, b.bottom - top - b.margin);
      const w = Math.min(Math.max(320, rect.width + delta[0]), maxW);
      const h = Math.min(Math.max(200, rect.height + delta[1]), maxH);
      el.style.width = `${Math.floor(w)}px`;
      el.style.height = `${Math.floor(h)}px`;
      this._clampWindowIntoView(id);
    });
  },

  });
})(window);
