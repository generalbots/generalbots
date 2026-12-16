(function (window) {
  "use strict";
  var WM = window.__GBWindowManager;
  if (!WM) return;
  var WindowManager = WM.WindowManager;

  // #3742 — one canonical table for every snap entry point (keyboard, picker,
  // drag preview and drag drop). Each preset must resolve to its own
  // rectangle:
  //   third-left  = 0 .. 1/3
  //   third-right = 2/3 .. 1
  //   two-thirds  = 1/3 .. 1
  // `snap-assist.js` reads `window.GBSnapLayouts` instead of keeping a copy.
  var SNAP_LAYOUTS = {
    left: { x: 0, y: 0, w: 1 / 2, h: 1 },
    right: { x: 1 / 2, y: 0, w: 1 / 2, h: 1 },
    top: { x: 0, y: 0, w: 1, h: 1 / 2 },
    bottom: { x: 0, y: 1 / 2, w: 1, h: 1 / 2 },
    "top-left": { x: 0, y: 0, w: 1 / 2, h: 1 / 2 },
    "top-right": { x: 1 / 2, y: 0, w: 1 / 2, h: 1 / 2 },
    "bottom-left": { x: 0, y: 1 / 2, w: 1 / 2, h: 1 / 2 },
    "bottom-right": { x: 1 / 2, y: 1 / 2, w: 1 / 2, h: 1 / 2 },
    "third-left": { x: 0, y: 0, w: 1 / 3, h: 1 },
    "two-thirds": { x: 1 / 3, y: 0, w: 2 / 3, h: 1 },
    "third-right": { x: 2 / 3, y: 0, w: 1 / 3, h: 1 },
    full: { x: 0, y: 0, w: 1, h: 1 },
  };

  // The intentional gutter between two adjacent snapped windows. The outer
  // edge uses the same inset. Adjacent slots that fit their minimum sizes
  // have exactly `2 * SNAP_GUTTER` between them.
  var SNAP_GUTTER = 4;

  WM.SNAP_LAYOUTS = SNAP_LAYOUTS;
  WM.SNAP_GUTTER = SNAP_GUTTER;
  window.GBSnapLayouts = SNAP_LAYOUTS;

  WM.defineMethods(WindowManager.prototype, {
    snapLayout(name) {
      return Object.prototype.hasOwnProperty.call(SNAP_LAYOUTS, name)
        ? SNAP_LAYOUTS[name]
        : null;
    },

    _snapUsableBounds() {
      var b = this._viewportBounds();
      return b.snapBounds;
    },

    _snapModeAvailable() {
      return !(this._isSheetMode && this._isSheetMode()) &&
        !(this._isCompactLayout && this._isCompactLayout());
    },

    canSnapWindow(obj, el) {
      return this._snapModeAvailable() && !!obj && !!el &&
        !obj.isMinimized && !obj.noMaximize && !obj.isFullscreen && !obj.tool &&
        !(this.isFullscreen && this.isFullscreen(obj.id)) &&
        !el.classList.contains("window-popup") &&
        !el.classList.contains("window-settings-modal");
    },

    resolveSnapRect(layout, id) {
      var preset = this.snapLayout(layout);
      if (!preset) return null;
      var bounds = this._snapUsableBounds();
      var g = SNAP_GUTTER;
      var el = id && document.getElementById("window-" + id);
      var app = id && (this._windowAppId ? this._windowAppId(id) : id);
      var minimums = WM.LAYOUT_LIMITS && WM.LAYOUT_LIMITS.appMinimums;
      var minimum = (minimums && minimums[app]) || {};
      var style = el && window.getComputedStyle && window.getComputedStyle(el);
      var minWidth = Math.ceil(Math.max(320, minimum.width || 0, parseFloat(style && style.minWidth) || 0));
      var minHeight = Math.ceil(Math.max(240, minimum.height || 0, parseFloat(style && style.minHeight) || 0));
      var width = Math.floor(bounds.width);
      var height = Math.floor(bounds.height);
      if (width - 2 * g < minWidth || height - 2 * g < minHeight) return null;

      // Round shared edges once so adjacent presets keep the same gutter
      // on odd-sized workspaces. If a slot is too small, grow inward.
      var x1 = Math.round(preset.x * width) + g;
      var y1 = Math.round(preset.y * height) + g;
      var x2 = Math.round((preset.x + preset.w) * width) - g;
      var y2 = Math.round((preset.y + preset.h) * height) - g;
      var w = Math.max(minWidth, x2 - x1);
      var h = Math.max(minHeight, y2 - y1);
      if (layout === "third-right" && w >= width - Math.round(width / 3) - 2 * g) {
        return null;
      }
      return {
        left: bounds.left + (preset.x > 0 ? x2 - w : x1),
        top: bounds.top + (preset.y > 0 ? y2 - h : y1),
        width: w,
        height: h,
      };
    },

    _readFloatingState(el) {
      return {
        left: el.style.left || "",
        top: el.style.top || "",
        width: el.style.width || "",
        height: el.style.height || "",
        borderRadius: el.style.borderRadius || "",
      };
    },

    _applySnapRect(el, rect) {
      if (!el || !rect) return;
      this._clearDesktopWindowBounds?.(el);
      el.style.left = rect.left + "px";
      el.style.top = rect.top + "px";
      el.style.width = rect.width + "px";
      el.style.height = rect.height + "px";
      el.style.borderRadius = "0";
      el.classList.add("gb-window-snapped");
      // #3742 — a clamp on a stale snap may have capped the box; the resolved
      // rectangle is authoritative, or a later widen keeps the old cap.
      el.style.maxWidth = "";
      el.style.maxHeight = "";
    },

    _restoreFloatingState(el, saved) {
      if (!el) return;
      this._clearDesktopWindowBounds?.(el);
      el.classList.remove("gb-window-snapped");
      if (!saved) { el.style.borderRadius = ""; return; }
      el.style.left = saved.left;
      el.style.top = saved.top;
      el.style.width = saved.width;
      el.style.height = saved.height;
      el.style.borderRadius = saved.borderRadius || "";
      // The floating rectangle is authoritative too; drop caps left by a clamp.
      el.style.maxWidth = "";
      el.style.maxHeight = "";
    },

    _reflowSnappedWindows() {
      if (!this._snapModeAvailable()) return;
      this.openWindows.forEach((obj) => {
        if (!obj.snapLayout || obj.isMaximized || obj.isMinimized || obj.isFullscreen) return;
        var el = document.getElementById("window-" + obj.id);
        if (el && el.classList.contains("gb-window-sheet") && clampWindowIntoView) {
          clampWindowIntoView.call(this, obj.id);
        }
        var rect = this.resolveSnapRect(obj.snapLayout, obj.id);
        if (el && rect) {
          this._applySnapRect(el, rect);
          this._syncWindowWidthState(obj.id);
        }
      });
    },
  });

  var clampWindowIntoView = WindowManager.prototype._clampWindowIntoView;
  if (typeof clampWindowIntoView === "function") {
    WM.defineMethods(WindowManager.prototype, {
      _clampWindowIntoView(id) {
        var obj = this.openWindows.find((w) => w.id === id);
        var el = document.getElementById("window-" + id);
        if (obj && el && this._snapModeAvailable()) {
          if (obj.restoreSnapOnDesktop) {
            clampWindowIntoView.call(this, id);
            this._restoreFloatingState(el, obj.floatingState);
            obj.restoreSnapOnDesktop = false;
            obj.floatingState = null;
          } else if (obj.snapLayout && !obj.isMaximized &&
              !el.classList.contains("gb-window-sheet") && this._snapInsideWorkspace(id)) {
            this._syncWindowWidthState(id);
            return;
          }
        }
        return clampWindowIntoView.call(this, id);
      },

      _snapInsideWorkspace(id) {
        var el = document.getElementById("window-" + id);
        if (!el || typeof el.getBoundingClientRect !== "function") return true;
        var ws = typeof this.getWorkspace === "function" ? this.getWorkspace() : null;
        var wsRect = ws && typeof ws.getBoundingClientRect === "function" ? ws.getBoundingClientRect() : null;
        if (!wsRect) return true;
        var rect = el.getBoundingClientRect();
        return rect.left >= wsRect.left && rect.top >= wsRect.top &&
          rect.right <= wsRect.right && rect.bottom <= wsRect.bottom;
      },
    });
  }
})(window);
