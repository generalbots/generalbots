(function (window) {
  "use strict";
  var WM = window.__GBWindowManager;
  if (!WM) return;
  var WindowManager = WM.WindowManager;

  if (typeof window.APPS_REGISTRY === "undefined") window.APPS_REGISTRY = WM.APPS_REGISTRY;
  window.GBPreviewMode = WM.GBPreviewMode;
  window.refreshAppsCatalog = WM.refreshAppsCatalog;

window.WindowManager = new WindowManager();
window.openDeepLink = (appId, params, opts) => window.WindowManager.openDeepLink(appId, params, opts);

function initSnapAssist() {
  if (window.GBSnapAssist && typeof window.GBSnapAssist.init === "function") {
    window.GBSnapAssist.init();
  }
}
if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", initSnapAssist, { once: true });
} else {
  initSnapAssist();
}


(function initViewportShellSync() {
  var reclampTimer = 0;

  function syncChromeBottom() {
    var tb = document.getElementById("taskbar") || document.querySelector(".toolbar-v15");
    var h = 30;
    if (tb) {
      var rect = tb.getBoundingClientRect();
      if (rect && rect.height) h = Math.round(rect.height);
    }
    try {
      document.documentElement.style.setProperty("--gb-chrome-bottom", h + "px");
    } catch (_e) {
    }
  }

  function clampAllWindows() {
    var wm = window.WindowManager;
    if (!wm || !Array.isArray(wm.openWindows)) return;
    // #3742 — snapped windows keep their fraction and are re-resolved against
    // the new usable bounds; they are not clamped like floating windows.
    if (typeof wm._reflowSnappedWindows === "function") wm._reflowSnappedWindows();
    wm.openWindows.forEach(function (w) {
      if (!w || !w.id) return;
      if (w.snapLayout && wm._snapModeAvailable() && wm.resolveSnapRect(w.snapLayout, w.id)) return;
      if (wm.isFullscreen && wm.isFullscreen(w.id)) return;
      if (typeof wm._clampWindowIntoView === "function") wm._clampWindowIntoView(w.id);
    });
  }

  function keepFocusedVisible() {
    try {
      var ae = document.activeElement;
      if (!ae || ae === document.body || ae === document.documentElement) return;
      var tag = (ae.tagName || "").toLowerCase();
      if (tag !== "input" && tag !== "textarea" && tag !== "select" && !ae.isContentEditable) return;
      if (typeof ae.scrollIntoView === "function") {
        ae.scrollIntoView({ block: "nearest", inline: "nearest" });
      }
    } catch (_e) {
    }
  }

  function applyViewportChange() {
    syncChromeBottom();
    var wm = window.WindowManager;
    // #3741 — decide single-app vs split before the per-window clamp pass, so
    // a parked window is never measured or reflowed as if it were visible.
    if (wm && typeof wm._syncCompactLayout === "function") wm._syncCompactLayout();
    clampAllWindows();
    keepFocusedVisible();
  }

  function onViewportChange() {
    applyViewportChange();
    if (reclampTimer) clearTimeout(reclampTimer);
    reclampTimer = setTimeout(function () {
      reclampTimer = 0;
      applyViewportChange();
    }, 200);
  }

  function bindViewportSync() {
    applyViewportChange();
    window.addEventListener("resize", onViewportChange, { passive: true });
    window.addEventListener("orientationchange", onViewportChange, { passive: true });
    if (window.visualViewport) {
      window.visualViewport.addEventListener("resize", onViewportChange, { passive: true });
      window.visualViewport.addEventListener("scroll", onViewportChange, { passive: true });
    }
    var tb = document.getElementById("taskbar") || document.querySelector(".toolbar-v15");
    if (tb && typeof ResizeObserver === "function") {
      try {
        new ResizeObserver(onViewportChange).observe(tb);
      } catch (_e) {
      }
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bindViewportSync, { once: true });
  } else {
    bindViewportSync();
  }
})();

const SIDEBAR_STATE_KEY = "gb.chatSidebar.collapsed";

window.toggleChatSidebar = function () {
  const sidebar = document.getElementById("chatSidebar");
  if (!sidebar) return;
  if (window.MobileNav && window.matchMedia &&
      window.matchMedia("(max-width: 768px)").matches) {
    window.MobileNav.toggle();
    return;
  }
  const collapsed = sidebar.classList.toggle("collapsed");
  const sidebarToggle = sidebar.querySelector(".chat-sidebar-toggle");
  if (sidebarToggle) {
    sidebarToggle.setAttribute("aria-expanded", collapsed ? "false" : "true");
  }
  try {
    localStorage.setItem(SIDEBAR_STATE_KEY, collapsed ? "1" : "0");
  } catch (e) {
  }
  try {
    localStorage.setItem("gb-show-sidebar", "true");
  } catch (e) { window.gbLogError ? gbLogError(e, "toggleChatSidebar") : console.error("toggleChatSidebar", e); }
  document.body.classList.remove("sidebar-hidden");
  window.dispatchEvent(new CustomEvent("gb-sidebar-visibility-changed", {
    detail: { show: true },
  }));
};

function restoreChatSidebar() {
  const sidebar = document.getElementById("chatSidebar");
  if (!sidebar) return;
  let collapsed = "1";
  try {
    collapsed = localStorage.getItem(SIDEBAR_STATE_KEY) || "1";
  } catch (e) {
  }
  sidebar.classList.toggle("collapsed", collapsed !== "0");
  const restoredToggle = sidebar.querySelector(".chat-sidebar-toggle");
  if (restoredToggle) {
    restoredToggle.setAttribute("aria-expanded", collapsed !== "0" ? "false" : "true");
  }
  let sidebarVisible = "true";
  try {
    sidebarVisible = localStorage.getItem("gb-show-sidebar") || "true";
  } catch (e) {
  }
  document.body.classList.toggle("sidebar-hidden", sidebarVisible === "false");
}
if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", function () {
    restoreChatSidebar();
    restoreCompactMode();
    hookChatSidebarAfterSwap();
    hookCompactModeAfterSwap();
  });
} else {
  restoreChatSidebar();
  restoreCompactMode();
  hookChatSidebarAfterSwap();
  hookCompactModeAfterSwap();
}
function hookChatSidebarAfterSwap() {
  if (window.htmx && document.body) {
    document.body.addEventListener("htmx:afterSwap", restoreChatSidebar);
    return;
  }
  if (document.readyState !== "loading") document.addEventListener("DOMContentLoaded", hookChatSidebarAfterSwap);
}

function restoreCompactMode() {
  let compact = "false";
  try {
    compact = localStorage.getItem("gb-compact-mode") || "false";
  } catch (e) {
  }
  document.documentElement.classList.toggle("compact-mode", compact === "true");
  document.body.classList.toggle("compact-mode", compact === "true");
}

function hookCompactModeAfterSwap() {
  if (window.htmx && document.body) {
    document.body.addEventListener("htmx:afterSwap", restoreCompactMode);
    return;
  }
  if (document.readyState !== "loading") document.addEventListener("DOMContentLoaded", hookCompactModeAfterSwap);
}
window.addEventListener("gb-compact-mode-changed", function (e) {
  var enabled = !!(e && e.detail && e.detail.compact);
  document.documentElement.classList.toggle("compact-mode", enabled);
  document.body.classList.toggle("compact-mode", enabled);
});

})(window);
