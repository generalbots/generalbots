"use strict";
(function () {
  // #3363 — below 768px the settings rail is an off-canvas drawer. The nav
  // click below used to stopPropagation() in the capture phase, so the
  // sidebar's own "close on navigate" handler never ran; the drawer stayed
  // open over the panel and the only visible control was underneath the
  // overlay. This module owns the drawer: it opens/closes with aria state,
  // closes on navigate, on Escape and on overlay click, and returns focus.
  var COMPACT = "(max-width: 768px)";
  var lastFocused = null;

  function mediaCompact() {
    return window.matchMedia ? window.matchMedia(COMPACT).matches : window.innerWidth <= 768;
  }

  function sidebar() {
    return document.getElementById("settings-sidebar") ||
      document.querySelector(".settings-sidebar");
  }

  function overlay() {
    return document.getElementById("sidebar-overlay");
  }

  function toggleButton() {
    return document.getElementById("mobile-menu-toggle");
  }

  function isOpen() {
    var rail = sidebar();
    return !!rail && rail.classList.contains("open");
  }

  // #3658 — inside the shared frame the compact select is the only navigation,
  // so the legacy off-canvas drawer never opens a second one.
  function frameActive() {
    return !!(document.querySelector && document.querySelector(".settings-layout.gb-frame"));
  }

  function setState(open) {
    var rail = sidebar();
    var shade = overlay();
    var toggle = toggleButton();
    var compact = mediaCompact();
    if (rail) {
      rail.classList.toggle("open", open);
      // Desktop keeps the rail in the accessibility tree; compact keeps it
      // hidden from assistive tech until the drawer is opened.
      if (!compact) rail.removeAttribute("aria-hidden");
      else rail.setAttribute("aria-hidden", open ? "false" : "true");
    }
    if (shade) shade.classList.toggle("show", open);
    if (toggle) toggle.setAttribute("aria-expanded", open ? "true" : "false");
    document.body.classList.toggle("gb-settings-drawer-open", open);
  }

  function open() {
    if (frameActive() || !mediaCompact()) return;
    lastFocused = document.activeElement;
    setState(true);
    var rail = sidebar();
    var first = rail && rail.querySelector(".nav-item, button, [href]");
    if (first) first.focus();
  }

  function close(restoreFocus) {
    setState(false);
    var target = restoreFocus === false ? null : (lastFocused || toggleButton());
    lastFocused = null;
    if (target && typeof target.focus === "function") target.focus();
  }

  function toggle() {
    if (isOpen()) close();
    else open();
  }

  window.GBSettingsDrawer = { open: open, close: close, toggle: toggle, isOpen: isOpen };
  if (typeof window.toggleSettingsSidebar !== "function") {
    window.toggleSettingsSidebar = toggle;
  }

  function focusSection(section) {
    var heading = document.querySelector("#" + section + "-section h1, #" + section + "-section h2");
    if (!heading) return;
    if (!heading.hasAttribute("tabindex")) heading.setAttribute("tabindex", "-1");
    heading.focus({ preventScroll: true });
  }

  function activate(section, anchor) {
    if (!section) return;
    var target = document.getElementById(section + "-section");
    // #3363 — entries that open a window (About) have no section; never blank
    // the panel or move the active marker for a target that is not mounted.
    if (!target) return;
    var sections = document.querySelectorAll(".settings-section");
    for (var i = 0; i < sections.length; i++) {
      sections[i].classList.remove("active");
    }
    target.classList.add("active");
    var items = document.querySelectorAll(".settings-nav .nav-item");
    for (var j = 0; j < items.length; j++) {
      items[j].classList.remove("active");
      items[j].removeAttribute("aria-current");
    }
    if (anchor) {
      anchor.classList.add("active");
      anchor.setAttribute("aria-current", "page");
    } else {
      var match = document.querySelector('.settings-nav a[href="#' + section + '"]');
      if (match) {
        match.classList.add("active");
        match.setAttribute("aria-current", "page");
      }
    }
    if (/\/settings(\/|$)/.test(window.location.pathname)) {
      try {
        history.replaceState(null, "", "#" + section);
      } catch (e) {
      }
    }
    if (section === "os" && typeof window.loadOsPanel === "function") {
      try { window.loadOsPanel(); } catch (e) {   }
    }
    if (typeof window.GBSettingsOnSection === "function") {
      try { window.GBSettingsOnSection(section); } catch (e) {   }
    }
    runSectionLoader(section);
    if (mediaCompact()) {
      close(false);
      focusSection(section);
    }
  }

  // #3363 — the capture listener above stops the inline onclick, so the extra
  // loader each nav item used to call (Site Builder, OS pages, Updates, Network,
  // Shared Links) never ran and the panel stayed on its placeholder. Run the
  // same entry points from the one navigation path.
  function runSectionLoader(section) {
    var byName = {
      network: "loadNetworkSettings",
      "ai-accounts": "loadAiAccounts",
      "shared-links": "loadSharedLinks"
    };
    var loader = byName[section];
    if (loader && typeof window[loader] === "function") {
      try { window[loader](); } catch (e) {   }
    }
    if (section === "weba" && window.GBWebaBuilder &&
        typeof window.GBWebaBuilder.refresh === "function") {
      try { window.GBWebaBuilder.refresh(); } catch (e) {   }
    }
    if (section === "sample" && window.GBSettingsSample &&
        typeof window.GBSettingsSample.activate === "function") {
      try { window.GBSettingsSample.activate(); } catch (e) {   }
    }
    if (section === "file-associations" && window.GBFileAssociations &&
        typeof window.GBFileAssociations.activate === "function") {
      try { window.GBFileAssociations.activate(); } catch (e) {   }
    }
    if (section === "updates" && window.GBUpdate &&
        typeof window.GBUpdate.renderSettings === "function") {
      try { window.GBUpdate.renderSettings(); } catch (e) {   }
    }
    if (section.indexOf("os-") === 0 &&
        typeof window.loadOsAppliancePage === "function") {
      try { window.loadOsAppliancePage(section); } catch (e) {   }
    }
  }

  function onClick(event) {
    var anchor = event.target && event.target.closest
      ? event.target.closest(".settings-nav a[href^='#']")
      : null;
    if (!anchor) return;
    var section = (anchor.getAttribute("href") || "").slice(1);
    if (!section) return;
    // #3363 — About opens its own window instead of a settings section. Let the
    // anchor's inline handler run (no preventDefault) and only close the
    // compact drawer, otherwise the capture handler swallowed the click.
    if (anchor.hasAttribute("data-nav-window")) {
      if (mediaCompact() && isOpen()) close(false);
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    activate(section, anchor);
  }

  document.addEventListener("click", onClick, true);

  document.addEventListener("keydown", function (event) {
    if (!isOpen()) return;
    if (event.key === "Escape" || event.key === "Esc") {
      event.preventDefault();
      close();
      return;
    }
    // Keep focus inside the drawer while it is open.
    if (event.key !== "Tab") return;
    var rail = sidebar();
    if (!rail) return;
    var focusable = rail.querySelectorAll('a[href], button:not([disabled]), [tabindex]:not([tabindex="-1"])');
    if (!focusable.length) return;
    var first = focusable[0];
    var last = focusable[focusable.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  });

  if (window.matchMedia) {
    var query = window.matchMedia(COMPACT);
    var onChange = function () {
      // Entering compact must start closed and hidden from assistive tech;
      // leaving compact restores the rail with no aria-hidden attribute.
      setState(false);
    };
    if (typeof query.addEventListener === "function") query.addEventListener("change", onChange);
    else if (typeof query.addListener === "function") query.addListener(onChange);
  }

  // The settings sidebar is swapped in by htmx after this module runs, so the
  // compact aria-hidden/aria-expanded pair is applied when the rail appears.
  function syncDrawerState() {
    var rail = sidebar();
    if (!rail || rail.dataset.gbDrawerReady === "1") return;
    rail.dataset.gbDrawerReady = "1";
    setState(false);
  }

  document.addEventListener("htmx:afterSwap", syncDrawerState);
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", syncDrawerState);
  } else {
    syncDrawerState();
  }

  function initFromHash() {
    if (!/\/settings(\/|$)/.test(window.location.pathname)) return;
    var section = (window.location.hash || "").slice(1);
    if (!section) {
      try {
        section = new URLSearchParams(window.location.search || "").get("section") || "";
      } catch (e) { section = ""; }
    }
    if (!section) return;
    if (!document.getElementById(section + "-section")) return;
    activate(section, null);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", initFromHash);
  } else {
    initFromHash();
  }

  window.GBSettingsActivateSection = activate;
})();
