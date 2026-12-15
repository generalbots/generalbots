"use strict";

// #3808 — geometry for the portalled structured dialogs. Kept separate from
// 38_structured_core.js so the dialog core stays below the file-size limit.
(function () {
  function rect(node) {
    const bounds = node && typeof node.getBoundingClientRect === "function" ? node.getBoundingClientRect() : null;
    return bounds && bounds.width > 0 && bounds.height > 0 ? bounds : null;
  }

  function owningWindow(restore) {
    let win = restore && typeof restore.closest === "function"
      ? restore.closest(".window-element, .window-element-glass")
      : null;
    if (win) return win;
    let instance = null;
    try {
      const defaults = window.SheetDefaults;
      if (defaults && typeof defaults.getActiveSheetInstance === "function") {
        instance = defaults.getActiveSheetInstance();
      }
    } catch (_) {   }
    const host = (instance && instance.body)
      || document.getElementById("window-body-sheet")
      || document.getElementById("sheet-content");
    return host && typeof host.closest === "function"
      ? host.closest(".window-element, .window-element-glass") : null;
  }

  function paddingOf(node) {
    let style = null;
    try {
      style = typeof window.getComputedStyle === "function" ? window.getComputedStyle(node) : null;
    } catch (_) {
      style = null;
    }
    const read = (name) => (style ? parseFloat(style[name]) || 0 : 0);
    return { left: read("paddingLeft"), top: read("paddingTop"), right: read("paddingRight"), bottom: read("paddingBottom") };
  }

  function workspaceRegion() {
    const workspace = document.getElementById("desktop-content");
    const bounds = rect(workspace);
    if (!bounds) return null;
    const pad = paddingOf(workspace);
    const left = bounds.left + (workspace.clientLeft || 0) + pad.left;
    const top = bounds.top + (workspace.clientTop || 0) + pad.top;
    const width = (workspace.clientWidth || bounds.width) - pad.left - pad.right;
    const height = (workspace.clientHeight || bounds.height) - pad.top - pad.bottom;
    return { left: left, top: top, right: left + width, bottom: top + height };
  }

  // The workspace reserves the taskbar strip through its bottom padding, so
  // its client box already stops above the taskbar. Intersecting the dialog
  // with the taskbar itself collapsed the layer to a 30px strip in UAT.
  function region(owner) {
    const vv = window.visualViewport;
    const vw = vv && vv.width ? vv.width : window.innerWidth;
    const vh = vv && vv.height ? vv.height : window.innerHeight;
    const vx = vv && typeof vv.offsetLeft === "number" ? vv.offsetLeft : 0;
    const vy = vv && typeof vv.offsetTop === "number" ? vv.offsetTop : 0;
    if (!(vw > 0) || !(vh > 0)) return null;
    const viewport = { left: vx, top: vy, right: vx + vw, bottom: vy + vh };
    const box = Object.assign({}, viewport);
    function clip(next) {
      if (!next) return;
      box.left = Math.max(box.left, next.left); box.top = Math.max(box.top, next.top);
      box.right = Math.min(box.right, next.right); box.bottom = Math.min(box.bottom, next.bottom);
    }
    const workspace = workspaceRegion();
    clip(workspace);
    const fallback = Object.assign({}, box);
    const target = owner || owningWindow(null);
    if (target) clip(rect(target.querySelector(".window-body-glass, .window-body") || target));
    if (box.right - box.left < 240 || box.bottom - box.top < 240) {
      const usable = fallback.right > fallback.left && fallback.bottom > fallback.top ? fallback : viewport;
      box.left = usable.left; box.top = usable.top;
      box.right = usable.right; box.bottom = usable.bottom;
    }
    return { left: box.left, top: box.top, width: box.right - box.left, height: box.bottom - box.top };
  }

  window.SheetStructuredGeometry = { owningWindow: owningWindow, region: region };
})();
