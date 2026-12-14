"use strict";


window.GBSnapAssist = window.GBSnapAssist || {};

(function (mod) {
  function T(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  var ghost = null;
  var dragState = null;
  var EDGE = 12;  

  var WM = window.__GBWindowManager || {};
  // #3742 — the canonical table lives in window-manager/03b_snap_geometry.js
  // so keyboard, picker, preview and drag cannot drift apart.
  var LAYOUTS = WM.SNAP_LAYOUTS || window.GBSnapLayouts || {};

  function wm() {
    return window.WindowManager || null;
  }

  function compactMode(manager) {
    return !!(manager && typeof manager._isCompactLayout === "function" &&
      manager._isCompactLayout());
  }


  var picker = null;

  function snapBtn(layout, label) {
    var text = esc(T("snap-layout-" + layout, label));
    return '<button type="button" data-layout="' + layout + '" title="' + text +
      '" aria-label="' + text + '"></button>';
  }

  function openPicker(id, anchorEl) {
    if (compactMode(wm())) return;
    closePicker();
    var app = (window.APPS_REGISTRY || []).find(function (a) { return a.id === id; });
    var title = app ? app.title : id;
    picker = document.createElement("div");
    picker.className = "gb-snap-picker";
    picker.setAttribute("role", "menu");
    picker.innerHTML =
      '<div class="gb-snap-picker-title">' +
      esc(T("snap-title", 'Snap "' + title + '"', { app: title })) + '</div>' +
      '<div class="gb-snap-picker-grid">' +
      snapBtn("top-left", "Top left") +
      snapBtn("top", "Top half") +
      snapBtn("top-right", "Top right") +
      snapBtn("left", "Left half") +
      snapBtn("full", "Maximize") +
      snapBtn("right", "Right half") +
      snapBtn("bottom-left", "Bottom left") +
      snapBtn("bottom", "Bottom half") +
      snapBtn("bottom-right", "Bottom right") +
      snapBtn("third-left", "Left third") +
      snapBtn("two-thirds", "Two thirds") +
      snapBtn("third-right", "Right third") +
      "</div>";
    var rect = anchorEl.getBoundingClientRect();
    picker.style.left = Math.min(rect.left, window.innerWidth - 220) + "px";
    picker.style.top = rect.bottom + 6 + "px";

    picker.addEventListener("click", function (e) {
      var btn = e.target.closest("button[data-layout]");
      if (!btn) return;
      applyLayout(id, btn.getAttribute("data-layout"));
      closePicker();
    });
    document.addEventListener("click", closePicker, { once: true });
    document.body.appendChild(picker);
  }

  function closePicker() {
    if (picker) { picker.remove(); picker = null; }
  }

  function applyLayout(id, layout) {
    var manager = wm();
    if (!manager || !LAYOUTS[layout]) return;
    if (compactMode(manager)) return;
    var obj = manager.openWindows.find(function (w) { return w.id === id; });
    if (!obj) return;
    var el = document.getElementById("window-" + id);
    if (!el) return;
    if (layout === "full") {
      if (!obj.isMaximized) manager.toggleMaximize(id);
      return;
    }
    manager.snapWindow(id, layout);
    if (layout === "left" || layout === "right") {
      mod.pendingSide = layout === "left" ? "right" : "left";
    }
  }


  function showGhost(layout) {
    hideGhost();
    ghost = document.createElement("div");
    ghost.className = "gb-snap-ghost";
    ghost.setAttribute("data-layout", layout);
    applyGhostGeometry(layout);
    document.body.appendChild(ghost);
  }

  function applyGhostGeometry(layout) {
    if (!ghost) return;
    var manager = wm();
    var rect = manager && typeof manager.resolveSnapRect === "function"
      ? manager.resolveSnapRect(layout)
      : null;
    if (!rect) {
      var l = LAYOUTS[layout];
      if (!l) return;
      var pad = 4;
      rect = {
        left: l.x * window.innerWidth + pad,
        top: l.y * window.innerHeight + pad,
        width: l.w * window.innerWidth - pad * 2,
        height: l.h * window.innerHeight - pad * 2,
      };
    }
    var originLeft = 0, originTop = 0;
    if (manager && typeof manager._viewportBounds === "function") {
      var b = manager._viewportBounds();
      if (b && b.workspaceRect) {
        originLeft = b.workspaceRect.left || 0;
        originTop = b.workspaceRect.top || 0;
      }
    }
    ghost.style.left = (rect.left + originLeft) + "px";
    ghost.style.top = (rect.top + originTop) + "px";
    ghost.style.width = rect.width + "px";
    ghost.style.height = rect.height + "px";
  }

  function hideGhost() {
    if (ghost) { ghost.remove(); ghost = null; }
  }

  function layoutForPointer(x, y) {
    var w = window.innerWidth, h = window.innerHeight;
    var res = [];
    if (x < EDGE) res.push("left");
    if (x > w - EDGE) res.push("right");
    if (y < EDGE) res.push("top");
    if (y > h - EDGE) res.push("bottom");
    if (res.length === 0) return null;
    var primary = res[0];
    if (res.length === 2) {
      var a = res[0], b = res[1];
      var map = {
        "left,top": "top-left", "top,left": "top-left",
        "right,top": "top-right", "top,right": "top-right",
        "left,bottom": "bottom-left", "bottom,left": "bottom-left",
        "right,bottom": "bottom-right", "bottom,right": "bottom-right",
      };
      return map[primary + "," + res[1]] || primary;
    }
    return primary;
  }

  function beginDrag(id, el) {
    var manager = wm();
    if (compactMode(manager)) return;
    var obj = manager.openWindows.find(function (w) { return w.id === id; });
    if (obj && obj.snapLayout) {
      manager.restoreWindow(id);
    }
    dragState = { id: id, x: 0, y: 0 };
    document.addEventListener("pointermove", onDragMove);
    document.addEventListener("pointerup", onDragUp);
  }

  function onDragMove(e) {
    if (!dragState) return;
    dragState.x = e.clientX;
    dragState.y = e.clientY;
    var layout = layoutForPointer(e.clientX, e.clientY);
    if (layout) {
      showGhost(layout);
    } else {
      hideGhost();
    }
  }

  function onDragUp() {
    if (!dragState) return;
    var layout = layoutForPointer(dragState.x, dragState.y);
    if (layout) {
      var manager = wm();
      if (manager && typeof manager.snapWindow === "function") {
        // #3742 — the same resolver snapshots the floating rectangle before
        // mutating it, so Restore returns the dragged rectangle.
        manager.snapWindow(dragState.id, layout);
        if (layout === "left" || layout === "right") {
          mod.pendingSide = layout === "left" ? "right" : "left";
        }
        window.dispatchEvent(new CustomEvent("gb-snap-applied", { detail: { id: dragState.id, layout: layout } }));
      }
    }
    hideGhost();
    dragState = null;
    document.removeEventListener("pointermove", onDragMove);
    document.removeEventListener("pointerup", onDragUp);
  }


  function onKeyDown(e) {
    if (!e.altKey || e.ctrlKey || e.metaKey) return;
    var manager = wm();
    if (!manager || !manager.activeWindowId) return;
    if (compactMode(manager)) return;
    var key = e.key;
    var shift = e.shiftKey;
    var layout = null;

    if (key === "ArrowLeft") layout = shift ? "third-left" : "left";
    else if (key === "ArrowRight") layout = shift ? "third-right" : "right";
    else if (key === "ArrowUp") layout = shift ? "top" : "full";
    else if (key === "ArrowDown") layout = "bottom";

    if (!layout) return;
    e.preventDefault();
    applyLayout(manager.activeWindowId, layout);
  }


  mod.init = function () {
    if (mod.initialized) return;
    mod.initialized = true;

    document.addEventListener("mouseover", function (e) {
      var dot = e.target.closest(".window-dot-fullscreen");
      if (!dot) return;
      var header = dot.closest(".window-header-glass");
      if (!header) return;
      var el = header.closest("[id^=window-]");
      if (!el) return;
      var id = el.id.replace("window-", "");
      clearTimeout(mod.__hoverTimer);
      mod.__hoverTimer = setTimeout(function () { openPicker(id, dot); }, 350);
    });
    document.addEventListener("mouseout", function (e) {
      if (e.target.closest(".window-dot-fullscreen")) {
        clearTimeout(mod.__hoverTimer);
      }
    });
    document.addEventListener("click", function (e) {
      if (!e.target.closest(".window-dot-fullscreen")) return;
      clearTimeout(mod.__hoverTimer);
      closePicker();
    });

    document.addEventListener("pointerdown", function (e) {
      var header = e.target.closest(".window-header-glass") || e.target.closest(".window-header");
      if (!header) return;
      if (e.target.closest(".window-dot") || e.target.closest("button")) return;
      var el = header.closest("[id^=window-]");
      if (!el) return;
      var id = el.id.replace("window-", "");
      var obj = wm().openWindows.find(function (w) { return w.id === id; });
      if (obj && !obj.isMaximized) {
        beginDrag(id, el);
      }
    });

    document.addEventListener("keydown", onKeyDown);
    window.addEventListener("resize", function () {
      if (ghost) applyGhostGeometry(ghost.getAttribute("data-layout"));
    });
  };
})(window.GBSnapAssist);
