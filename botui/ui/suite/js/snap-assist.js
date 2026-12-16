"use strict";

window.GBSnapAssist = window.GBSnapAssist || {};

(function (mod) {
  const layouts = window.GBSnapLayouts;
  const labels = {
    "top-left": "Top left", top: "Top half", "top-right": "Top right",
    left: "Left half", full: "Fill workspace", right: "Right half",
    "bottom-left": "Bottom left", bottom: "Bottom half", "bottom-right": "Bottom right",
    "third-left": "Left third", "two-thirds": "Two thirds", "third-right": "Right third",
  };
  const edge = 12;
  let picker, anchor, ghost, hoverTimer;

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function label(layout) {
    return t("snap-layout-" + layout, labels[layout]);
  }

  function target(id) {
    const manager = window.WindowManager;
    const el = document.getElementById("window-" + id);
    const obj = manager && manager.openWindows.find((w) => w.id === id);
    return manager && manager.canSnapWindow(obj, el) ? { manager, el, obj } : null;
  }

  function hideGhost() {
    if (ghost) ghost.remove();
    ghost = null;
  }

  function showGhost(id, layout) {
    const win = target(id);
    const rect = win && win.manager.resolveSnapRect(layout, id);
    if (!rect) { hideGhost(); return; }
    if (!ghost) {
      ghost = document.createElement("div");
      ghost.className = "gb-snap-ghost";
      ghost.setAttribute("aria-hidden", "true");
      document.body.appendChild(ghost);
    }
    const bounds = win.manager._snapUsableBounds();
    ghost.style.left = (bounds.originLeft + rect.left) + "px";
    ghost.style.top = (bounds.originTop + rect.top) + "px";
    ghost.style.width = rect.width + "px";
    ghost.style.height = rect.height + "px";
  }

  function announce(win, message) {
    let status = win.el.querySelector(":scope > .gb-snap-status");
    if (!status) {
      status = document.createElement("span");
      status.className = "gb-snap-status sr-only";
      status.setAttribute("role", "status");
      status.setAttribute("aria-live", "polite");
      win.el.appendChild(status);
    }
    setTimeout(() => { status.textContent = message; }, 0);
  }

  function applyLayout(id, layout, dragFloating) {
    const win = target(id);
    if (!win || !win.manager.snapWindow(id, layout, dragFloating)) return false;
    announce(win, t("snap-status-applied", "Layout applied: {layout}", { layout: label(layout) }));
    if (layout === "left" || layout === "right") {
      mod.pendingSide = layout === "left" ? "right" : "left";
    }
    return true;
  }

  function closePicker(restoreFocus) {
    clearTimeout(hoverTimer);
    if (!picker) return;
    if (restoreFocus && anchor.isConnected) anchor.focus();
    anchor.removeAttribute("aria-expanded");
    picker.remove();
    picker = anchor = null;
    hideGhost();
  }

  function openPicker(id, trigger, moveFocus) {
    const win = target(id);
    if (!win) return;
    closePicker(false);
    anchor = trigger;
    anchor.setAttribute("aria-expanded", "true");
    picker = document.createElement("div");
    picker.className = "gb-snap-picker";
    picker.setAttribute("role", "group");
    picker.setAttribute("aria-label", t("snap-title", 'Snap "{app}"', { app: win.obj.title || id }));
    const hint = document.createElement("p");
    hint.className = "gb-snap-picker-title";
    hint.textContent = t("snap-picker-help", "Choose a layout. Press Escape to close.");
    picker.appendChild(hint);
    const grid = document.createElement("div");
    grid.className = "gb-snap-picker-grid";
    picker.appendChild(grid);
    Object.keys(labels).forEach((layout) => {
      if (!layouts[layout]) return;
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label(layout);
      button.disabled = !win.manager.resolveSnapRect(layout, id);
      button.addEventListener("focus", () => showGhost(id, layout));
      button.addEventListener("blur", hideGhost);
      button.addEventListener("pointerenter", () => showGhost(id, layout));
      button.addEventListener("pointerleave", hideGhost);
      button.addEventListener("click", () => {
        if (applyLayout(id, layout)) closePicker(true);
      });
      grid.appendChild(button);
    });
    if (win.obj.snapLayout) {
      const restore = document.createElement("button");
      restore.type = "button";
      restore.textContent = t("snap-restore-window", "Restore floating window");
      restore.addEventListener("click", () => {
        win.manager.restoreWindow(id);
        announce(win, t("snap-status-restored", "Floating window restored."));
        closePicker(true);
      });
      grid.appendChild(restore);
    }
    document.body.appendChild(picker);
    const rect = trigger.getBoundingClientRect();
    picker.style.left = Math.max(0, Math.min(rect.left, window.innerWidth - picker.offsetWidth)) + "px";
    picker.style.top = Math.max(0, Math.min(rect.bottom, window.innerHeight - picker.offsetHeight)) + "px";
    if (moveFocus) (grid.querySelector("button:not(:disabled)") || trigger).focus();
  }

  function layoutForPointer(id, x, y) {
    const win = target(id);
    if (!win) return null;
    const b = win.manager._snapUsableBounds();
    x -= b.originLeft + b.left;
    y -= b.originTop + b.top;
    const horizontal = x < edge ? "left" : x >= b.width - edge ? "right" : "";
    const vertical = y < edge ? "top" : y >= b.height - edge ? "bottom" : "";
    return [vertical, horizontal].filter(Boolean).join("-") || null;
  }

  mod.previewDrag = function (id, x, y) {
    closePicker(false);
    showGhost(id, layoutForPointer(id, x, y));
  };

  mod.finishDrag = function (id, event, dragFloating) {
    hideGhost();
    if (!event) return;
    const layout = layoutForPointer(id, event.clientX, event.clientY);
    if (layout && applyLayout(id, layout, dragFloating)) {
      window.dispatchEvent(new CustomEvent("gb-snap-applied", { detail: { id, layout } }));
    }
  };

  function pickerTrigger(e) {
    return e.target && e.target.closest(".window-dot-fullscreen");
  }

  function openFromTrigger(trigger, focus) {
    const el = trigger.closest(".window-element-glass, .window-element");
    if (el) openPicker(el.id.replace(/^window-/, ""), trigger, focus);
  }

  function onKeyDown(e) {
    if (picker && e.key === "Escape") {
      const focused = picker.contains(document.activeElement) || document.activeElement === anchor;
      if (focused) e.preventDefault();
      closePicker(focused);
      return;
    }
    const trigger = pickerTrigger(e);
    if (trigger && (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10"))) {
      const el = trigger.closest(".window-element-glass, .window-element");
      if (el && target(el.id.replace(/^window-/, ""))) {
        e.preventDefault();
        openFromTrigger(trigger, true);
      }
      return;
    }
    if (e.defaultPrevented || !e.altKey || e.ctrlKey || e.metaKey) return;
    const manager = window.WindowManager;
    if (!manager || !manager.activeWindowId) return;
    const shortcuts = e.shiftKey
      ? { ArrowLeft: "third-left", ArrowRight: "third-right", ArrowUp: "top", ArrowDown: "bottom" }
      : { ArrowLeft: "left", ArrowRight: "right", ArrowUp: "full", ArrowDown: "bottom" };
    const layout = shortcuts[e.key];
    if (layout && applyLayout(manager.activeWindowId, layout)) {
      e.preventDefault();
      closePicker(false);
    }
  }

  mod.init = function () {
    if (mod.initialized) return;
    mod.initialized = true;
    document.addEventListener("mouseover", function (e) {
      const trigger = pickerTrigger(e);
      if (!trigger || picker) return;
      clearTimeout(hoverTimer);
      hoverTimer = setTimeout(() => openFromTrigger(trigger, false), 350);
    });
    document.addEventListener("mouseout", function (e) {
      if (pickerTrigger(e)) clearTimeout(hoverTimer);
    });
    document.addEventListener("contextmenu", function (e) {
      const trigger = pickerTrigger(e);
      const el = trigger && trigger.closest(".window-element-glass, .window-element");
      if (!el || !target(el.id.replace(/^window-/, ""))) return;
      e.preventDefault();
      e.stopPropagation();
      openFromTrigger(trigger, true);
    }, true);
    document.addEventListener("click", function (e) {
      if (!picker || !picker.contains(e.target)) closePicker(false);
    });
    document.addEventListener("keydown", onKeyDown);
    window.addEventListener("resize", function () {
      closePicker(false);
      hideGhost();
    });
  };
})(window.GBSnapAssist);
