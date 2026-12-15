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
  // edge uses the same inset, so the rectangles never overlap and the only
  // space between neighbours is `2 * SNAP_GUTTER`.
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
      // #3661/#3742 — resolve against the desktop workspace, not `innerWidth`
      // and not the wider viewport. `_viewportBounds` already excludes the
      // taskbar and the workspace margins.
      var b = typeof this._viewportBounds === "function" ? this._viewportBounds() : null;
      var width = b && b.width > 0 ? b.width : Math.max(1, window.innerWidth || 1);
      var height = b && b.height > 0 ? b.height : Math.max(1, window.innerHeight || 1);
      // #3742 — `_viewportBounds().height` already excludes the 8px workspace
      // margin on both vertical edges, while its `width` does not. Recover the
      // full height: the 4px snap gutter must be the only inset on every outer
      // edge, otherwise a full-height snap kept 4px at the top but 20px at the
      // bottom and lost 16px of height against the reported rectangle.
      if (b && b.height > 0 && b.margin > 0) height += b.margin * 2;
      return { left: 0, top: 0, width: width, height: height };
    },

    resolveSnapRect(layout) {
      var l = SNAP_LAYOUTS[layout];
      if (!l) return null;
      var bounds = this._snapUsableBounds();
      var g = SNAP_GUTTER;
      return {
        left: Math.round(l.x * bounds.width) + g,
        top: Math.round(l.y * bounds.height) + g,
        width: Math.round(l.w * bounds.width) - g * 2,
        height: Math.round(l.h * bounds.height) - g * 2,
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
      el.style.left = rect.left + "px";
      el.style.top = rect.top + "px";
      el.style.width = rect.width + "px";
      el.style.height = rect.height + "px";
      el.style.borderRadius = "0";
      // #3742 — a clamp on a stale snap may have capped the box; the resolved
      // rectangle is authoritative, or a later widen keeps the old cap.
      el.style.maxWidth = "";
      el.style.maxHeight = "";
    },

    _restoreFloatingState(el, saved) {
      if (!el || !saved) return;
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
      if (!Array.isArray(this.openWindows)) return;
      var self = this;
      this.openWindows.forEach(function (obj) {
        if (!obj || !obj.snapLayout || obj.isMaximized || obj.isMinimized) return;
        // #3741 — a parked compact window keeps the sheet rect until the split
        // returns; reflowing the snap now would reveal it behind the active app.
        if (self._compactLayout && self._compactLayout.ids.indexOf(obj.id) !== -1) return;
        var el = document.getElementById("window-" + obj.id);
        if (!el) return;
        var rect = self.resolveSnapRect(obj.snapLayout);
        if (rect) self._applySnapRect(el, rect);
        if (typeof self._syncWindowWidthState === "function") {
          self._syncWindowWidthState(obj.id);
        }
      });
    },
  });

  // #3742 — keep a snapped rectangle authoritative. The generic clamp would
  // shrink it against the inner margins and reopen a gutter on every resize.
  // Wrap instead of editing 03_window_chrome.js so the compact/sheet work
  // stays independent; the sheet path still runs at phone width.
  var clampWindowIntoView = WindowManager.prototype._clampWindowIntoView;
  if (typeof clampWindowIntoView === "function") {
    WM.defineMethods(WindowManager.prototype, {
      _clampWindowIntoView(id) {
        if (typeof this._isSheetMode === "function" && !this._isSheetMode()) {
          var wd = Array.isArray(this.openWindows)
            ? this.openWindows.find(function (w) { return w && w.id === id && w.snapLayout; })
            : null;
          // #3661 — the snap stays authoritative only while it is inside the
          // workspace. A stale/viewport-sized snap still gets the real clamp.
          if (wd && this._snapInsideWorkspace(id)) {
            if (typeof this._syncWindowWidthState === "function") this._syncWindowWidthState(id);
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
