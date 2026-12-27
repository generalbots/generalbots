
(function () {
  "use strict";

  function setActiveNav(element) {
    document.querySelectorAll(".monitoring-nav .nav-item").forEach((item) => {
      item.classList.remove("active");
    });
    element.classList.add("active");

    const title = element.querySelector(
      "span:not(.alert-badge):not(.health-indicator)",
    ).textContent;
    document.getElementById("page-title").textContent = title;
  }

  function updateTimeRange(range) {
    localStorage.setItem("monitoring-time-range", range);

    htmx.trigger("#monitoring-content", "refresh");
  }

  function refreshMonitoring(evt) {
    htmx.trigger("#monitoring-content", "refresh");

    const btn = evt && evt.currentTarget;
    if (!btn) return;
    btn.classList.add("active");
    setTimeout(() => btn.classList.remove("active"), 500);
  }

  if (typeof window.monitoringModuleInitialized === "undefined") {
    window.monitoringModuleInitialized = true;
    var autoRefresh = true;
  }

  function toggleAutoRefresh() {
    autoRefresh = !autoRefresh;
    const btn = document.getElementById("auto-refresh-btn");
    btn.classList.toggle("active", autoRefresh);

    if (autoRefresh) {
      htmx.trigger("#monitoring-content", "refresh");
    }
  }

  function exportData() {
    const timeRange = document.getElementById("time-range").value;
    window.GBOpen.external(`/api/monitoring/export?range=${timeRange}`);
  }

  (function(){ var __cb = function () {
    const savedRange = localStorage.getItem("monitoring-time-range");
    if (savedRange) {
      const timeRangeEl = document.getElementById("time-range");
      if (timeRangeEl) timeRangeEl.value = savedRange;
    }

    const autoRefreshBtn = document.getElementById("auto-refresh-btn");
    if (autoRefreshBtn) autoRefreshBtn.classList.toggle("active", autoRefresh);
  }; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();

  document.body.addEventListener("htmx:beforeRequest", function (evt) {
    if (evt.target.id === "monitoring-content") {
      const label = window.gbT ? window.gbT("monitoring-loading-data", "Loading monitoring data...") : "Loading monitoring data...";
      evt.target.setAttribute("aria-busy", "true");
      evt.target.innerHTML =
        '<div class="loading-state" role="status" aria-live="polite"><div class="spinner" aria-hidden="true"></div><p>' + label + "</p></div>";
    }
  });

  document.body.addEventListener("htmx:afterSwap", function (evt) {
    if (evt.target && evt.target.id === "monitoring-content") {
      evt.target.setAttribute("aria-busy", "false");
    }
  });

  function initViewToggle() {
    var toggleBtn = document.getElementById("view-toggle");
    if (toggleBtn && !toggleBtn.hasAttribute("data-monitoring-bound")) {
      toggleBtn.setAttribute("data-monitoring-bound", "");
      toggleBtn.addEventListener("click", function () {
        var liveView = document.getElementById("live-view");
        var gridView = document.getElementById("grid-view");

        if (liveView && gridView) {
          var showGrid = liveView.style.display !== "none";
          liveView.style.display = showGrid ? "none" : "flex";
          gridView.style.display = showGrid ? "grid" : "none";
          toggleBtn.setAttribute("aria-pressed", String(showGrid));
        }
      });
    }
  }

  function updateServiceStatusDots(event) {
    if (event.detail.target.id === "service-status-container") {
      try {
        var data = JSON.parse(event.detail.target.textContent);
        Object.entries(data).forEach(function (entry) {
          var service = entry[0];
          var status = entry[1];
          var dot = document.querySelector('[data-status="' + service + '"]');
          if (dot) {
            dot.classList.remove("running", "warning", "stopped");
            dot.classList.add(status);
          }
        });
      } catch (e) {
      }
    }
  }

  function isEditableTarget(target) {
    if (!target || target.nodeType !== 1) return false;
    var tag = String(target.tagName || "").toUpperCase();
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
    if (target.isContentEditable === true) return true;
    if (typeof target.closest === "function") {
      if (target.closest("[contenteditable]:not([contenteditable='false'])")) return true;
      if (target.closest(".monaco-editor, .xterm, .ace_editor")) return true;
    }
    return false;
  }

  function monitoringWindowActive() {
    var wm = window.WindowManager;
    var roots = document.querySelectorAll("[data-gb-app='monitoring'], .monitoring-container, #monitoring-content");
    if (wm) {
      var activeId = wm.activeWindowId;
      if (!activeId) return false;
      var body = document.getElementById("window-body-" + activeId);
      if (!body) return false;
      return Array.prototype.some.call(roots, function (root) { return body.contains(root); });
    }
    return roots.length > 0;
  }

  function handleKeyboardShortcuts(e) {
    if (e.defaultPrevented || isEditableTarget(e.target)) {
      return;
    }
    if (!monitoringWindowActive()) return;

    if (e.key === "r" && !e.ctrlKey && !e.metaKey && !e.altKey) {
      if (typeof htmx !== "undefined") {
        htmx.trigger("#monitoring-content", "refresh");
      }
    }
    if (e.key === "v" && !e.ctrlKey && !e.metaKey && !e.altKey) {
      var toggleBtn = document.getElementById("view-toggle");
      if (toggleBtn) {
        toggleBtn.click();
      }
    }
    if (e.key === "p" && !e.ctrlKey && !e.metaKey && !e.altKey) {
      var pauseBtn = document.getElementById("monitoring-pause-updates");
      if (pauseBtn) pauseBtn.click();
    }
  }

  var keyboardBound = false;
  var serviceListenerBound = false;

  function initViewTabs() {
    var tabs = document.querySelectorAll(".monitoring-view-tab");
    Array.prototype.forEach.call(tabs, function (tab) {
      if (tab.hasAttribute("data-monitoring-tab-bound")) return;
      tab.setAttribute("data-monitoring-tab-bound", "");
      tab.addEventListener("click", function () {
        Array.prototype.forEach.call(tabs, function (other) {
          var active = other === tab;
          other.classList.toggle("active", active);
          other.setAttribute("aria-pressed", String(active));
        });
        var title = document.getElementById("page-title");
        if (title) title.textContent = tab.textContent.trim();
        var toggleBtn = document.getElementById("view-toggle");
        if (toggleBtn) toggleBtn.hidden = tab.getAttribute("data-monitoring-tab") !== "overview";
      });
    });
  }

  function initMonitoring() {
    initViewToggle();
    initViewTabs();
    if (!serviceListenerBound) {
      serviceListenerBound = true;
      document.body.addEventListener("htmx:afterSwap", updateServiceStatusDots);
    }
    if (!keyboardBound) {
      keyboardBound = true;
      document.addEventListener("keydown", handleKeyboardShortcuts);
    }
  }

  window.setActiveNav = setActiveNav;
  window.updateTimeRange = updateTimeRange;
  window.refreshMonitoring = refreshMonitoring;
  window.toggleAutoRefresh = toggleAutoRefresh;
  window.exportData = exportData;

  if (document.readyState === "loading") {
    (function(){ var __cb = initMonitoring; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
  } else {
    initMonitoring();
  }

  document.body.addEventListener("htmx:afterSwap", function (evt) {
    if (evt.detail.target && evt.detail.target.id === "main-content") {
      if (document.querySelector(".monitoring-container")) {
        initMonitoring();
      }
    }
  });
})();
