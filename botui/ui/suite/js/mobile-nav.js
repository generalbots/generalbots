"use strict";

const MobileNav = (() => {
  const BREAKPOINT = 768;
  const BACKDROP_ID = "gbRailBackdrop";
  const BUTTON_ID = "gbRailButton";
  const RAIL_ACTIVATION =
    ".gb-side-app-tile, .chat-sidebar-collapsed-icon[data-app], #sidebarNewChatBtn, .chat-sidebar-conv-open";
  let initialized = false;

  function compact() {
    return window.matchMedia
      ? window.matchMedia("(max-width: " + BREAKPOINT + "px)").matches
      : window.innerWidth <= BREAKPOINT;
  }

  function label() {
    return window.gbT ? window.gbT("sidebar-toggle", "Toggle sidebar") : "Toggle sidebar";
  }

  function rail() {
    return document.getElementById("chatSidebar");
  }

  function isOpen() {
    return document.body.classList.contains("gb-rail-open");
  }

  function open() {
    const sidebar = rail();
    if (!sidebar) return;
    document.body.classList.add("gb-rail-open");
    if (!document.getElementById(BACKDROP_ID)) {
      const backdrop = document.createElement("div");
      backdrop.id = BACKDROP_ID;
      backdrop.className = "gb-rail-backdrop";
      backdrop.addEventListener("click", close);
      document.body.appendChild(backdrop);
    }
    try {
      history.pushState({ gbRail: "open" }, "");
    } catch (e) {
      console.warn("mobile nav: could not push history state", e);
    }
    const first = sidebar.querySelector("a, button, [tabindex]");
    if (first) first.focus();
  }

  function close(opts) {
    document.body.classList.remove("gb-rail-open");
    const backdrop = document.getElementById(BACKDROP_ID);
    if (backdrop) backdrop.remove();
    if (opts && opts.focus === false) return;
    const button = document.getElementById(BUTTON_ID);
    if (button) button.focus();
  }

  function toggle() {
    if (isOpen()) close();
    else open();
  }

  function ensureButton() {
    if (!compact()) {
      removeButton();
      return;
    }
    if (document.getElementById(BUTTON_ID) || !rail()) return;
    const button = document.createElement("button");
    button.id = BUTTON_ID;
    button.type = "button";
    button.className = "gb-rail-button";
    button.setAttribute("aria-controls", "chatSidebar");
    button.setAttribute("aria-expanded", "false");
    button.setAttribute("aria-label", label());
    button.setAttribute("data-i18n-aria-label", "sidebar-toggle");
    button.innerHTML =
      '<svg viewBox="0 0 24 24" width="22" height="22" fill="none" ' +
      'stroke="currentColor" stroke-width="2" stroke-linecap="round" ' +
      'aria-hidden="true"><line x1="3" y1="6" x2="21" y2="6"/>' +
      '<line x1="3" y1="12" x2="21" y2="12"/><line x1="3" y1="18" x2="21" y2="18"/></svg>';
    button.addEventListener("click", function (event) {
      event.preventDefault();
      event.stopPropagation();
      toggle();
    });
    document.body.appendChild(button);
  }

  function removeButton() {
    const button = document.getElementById(BUTTON_ID);
    if (button) button.remove();
    if (!compact()) close();
  }

  function syncExpanded() {
    const button = document.getElementById(BUTTON_ID);
    if (button) button.setAttribute("aria-expanded", isOpen() ? "true" : "false");
  }

  function init() {
    if (initialized || typeof document === "undefined") return;
    initialized = true;
    ensureButton();

    window.addEventListener("resize", function () {
      ensureButton();
      syncExpanded();
    });

    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && isOpen()) {
        history.back();
      }
    });

    // #4152 — selecting an app in the rail must close the drawer that opened
    // it; otherwise the new window is painted underneath the rail and the
    // workspace looks empty. Focus stays on the app, not on the rail button.
    document.addEventListener("click", function (event) {
      if (!isOpen()) return;
      const target = event.target;
      if (!target || typeof target.closest !== "function") return;
      if (target.closest(RAIL_ACTIVATION)) close({ focus: false });
    });

    window.addEventListener("popstate", function () {
      if (isOpen()) {
        document.body.classList.remove("gb-rail-open");
        const backdrop = document.getElementById(BACKDROP_ID);
        if (backdrop) backdrop.remove();
      }
      syncExpanded();
    });

    const observer = new MutationObserver(syncExpanded);
    observer.observe(document.body, { attributes: true, attributeFilter: ["class"] });
  }

  if (typeof document !== "undefined") {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", init);
    } else {
      init();
    }
  }

  return { init: init, open: open, close: close, toggle: toggle, isOpen: isOpen };
})();

window.MobileNav = MobileNav;
