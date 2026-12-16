"use strict";

/*
 * #4133 — the Files tab is the deck catalogue of THIS Slides window.
 *
 * Slides, Sheets and Docs live in one desktop document and all expose a Files
 * sidebar. The old tab handler matched every `.sidebar-content` in the page,
 * the restore hook clicked the first matching tab (often the Sheet window's)
 * and the Files panel shared the global `#sidebar-files` id, so a Sheet save
 * could paint "My Sheets" and the last workbook over the deck list. The panel
 * now has its own id and every lookup is scoped to the Slides window. Opening
 * Files always asks for the deck list again, so a list left by an earlier
 * open cannot survive.
 */
(function () {
  // Re-injecting slides.html (window closed and reopened) runs this file
  // again. Keep the one listener set; every lookup is dynamic, so it already
  // follows the current window.
  if (window.GBSlidesFiles && window.GBSlidesFiles.initSidebar) {
    window.initSidebar = window.GBSlidesFiles.initSidebar;
    return;
  }

  var LIST_URL = "/suite/slides/fragments/presentation-list";
  var PANEL_SELECTOR = '[data-sidebar-content="files"]';
  var DECK_MARKERS = ".sl-sidebar, .sl-metadata-card, .sl-empty";
  var requestSeq = 0;

  function slidesRoot() {
    return document.getElementById("slides-app");
  }

  function windowHost() {
    var root = slidesRoot();
    if (!root) return null;
    if (root.closest) {
      var host = root.closest('[id^="window-body-"]');
      if (host) return host;
    }
    return root.parentNode || root;
  }

  function filesPanel() {
    var host = windowHost();
    if (!host || typeof host.querySelector !== "function") return null;
    var panel = host.querySelector(PANEL_SELECTOR);
    if (!panel || panel.isConnected === false) return null;
    return panel;
  }

  function isDeckCatalogue(panel) {
    if (!panel) return false;
    if (!panel.children || panel.children.length === 0) return true;
    return !!(panel.querySelector && panel.querySelector(DECK_MARKERS));
  }

  function clearForeign(panel) {
    if (!panel || isDeckCatalogue(panel)) return false;
    panel.innerHTML = "";
    return true;
  }

  function refresh() {
    var panel = filesPanel();
    if (!panel) return false;
    clearForeign(panel);
    // One owner per window: only the newest activation may paint the panel, so
    // a delayed reply from an earlier open cannot resurrect its list.
    requestSeq += 1;
    var seq = requestSeq;
    fetch(LIST_URL, { credentials: "same-origin" }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.text();
    }).then(function (html) {
      if (seq !== requestSeq || filesPanel() !== panel) return;
      panel.innerHTML = html;
      if (window.htmx && typeof window.htmx.process === "function") window.htmx.process(panel);
    }).catch(function (error) {
      if (seq !== requestSeq) return;
      if (window.gbLogError) window.gbLogError(error, "slidesFiles");
    });
    return true;
  }

  function selectTab(tab) {
    var host = windowHost();
    if (!host || !tab || (host.contains && !host.contains(tab))) return;
    var which = tab.dataset ? tab.dataset.sidebarTab : "";
    Array.prototype.forEach.call(host.querySelectorAll(".sidebar-tab"), function (button) {
      button.classList.toggle("active", button === tab);
      if (button.style) {
        button.style.background = button === tab ? "var(--id-surface-alt)" : "var(--id-surface-solid)";
        button.style.color = button === tab ? "var(--id-text)" : "var(--id-muted)";
      }
    });
    Array.prototype.forEach.call(host.querySelectorAll(".sidebar-content"), function (content) {
      content.style.display = content.dataset.sidebarContent === which ? "flex" : "none";
    });
    try { sessionStorage.setItem(TAB_KEY(), which); } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "slidesSidebar");
    }
    if (which === "files") refresh();
  }

  function TAB_KEY() {
    return window.SIDEBAR_TAB_KEY || "slides_sidebar_tab";
  }

  function initSidebar() {
    var saved = null;
    try { saved = sessionStorage.getItem(TAB_KEY()); } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "initSidebar");
    }
    if (!saved) return;
    var host = windowHost();
    if (!host || typeof host.querySelector !== "function") return;
    var button = host.querySelector('[data-sidebar-tab="' + saved + '"]');
    if (button) button.click();
  }

  function install() {
    document.addEventListener("click", function (event) {
      var tab = event.target && event.target.closest
        ? event.target.closest("[data-sidebar-tab]")
        : null;
      if (tab) selectTab(tab);
    });
  }

  window.GBSlidesFiles = {
    panel: filesPanel,
    isDeckCatalogue: isDeckCatalogue,
    refresh: refresh,
    initSidebar: initSidebar
  };
  window.initSidebar = initSidebar;
  install();
})();
