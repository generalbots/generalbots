"use strict";
(function (window, document) {
  // #3363 — below 768px the attendant layout is a single column and the queue
  // rail becomes an off-canvas drawer. The empty conversation panel used to
  // expose zero visible controls: the queue was off-canvas and nothing on the
  // chat side could bring it back. This module owns the drawer (toggle button,
  // backdrop, Escape, aria state) and closes it once a conversation opens.
  var LAYOUT = ".attendant-layout";
  var OPEN_CLASS = "attendant-queue-open";

  function layout() {
    return document.querySelector(LAYOUT);
  }

  function toggleButton() {
    return document.getElementById("attendantQueueToggle");
  }

  function isOpen() {
    var root = layout();
    return !!root && root.classList.contains(OPEN_CLASS);
  }

  function backdrop() {
    var root = layout();
    if (!root) return null;
    var shade = root.querySelector(".attendant-queue-backdrop");
    if (shade) return shade;
    shade = document.createElement("div");
    shade.className = "attendant-queue-backdrop";
    shade.addEventListener("click", function () { setOpen(false); });
    root.appendChild(shade);
    return shade;
  }

  function visibleFocusable(root) {
    var sidebar = root.querySelector(".queue-sidebar");
    if (!sidebar) return null;
    var candidates = sidebar.querySelectorAll(
      ".conversation-item, button, a[href], input, select, textarea, [tabindex]:not([tabindex='-1'])"
    );
    for (var i = 0; i < candidates.length; i += 1) {
      var el = candidates[i];
      if (!el || el.disabled || el.hidden) continue;
      if (el.closest && el.closest("[hidden], [aria-hidden='true']")) continue;
      if (el.getClientRects && !el.getClientRects().length) continue;
      var style = window.getComputedStyle ? window.getComputedStyle(el) : null;
      if (style && (style.display === "none" || style.visibility === "hidden")) continue;
      return el;
    }
    return sidebar;
  }

  function setOpen(open) {
    var root = layout();
    var button = toggleButton();
    if (!root) return;
    var sidebar = root.querySelector(".queue-sidebar");
    if (sidebar && sidebar.style) {
      // Keep the slide animation but drop visibility from the transition so
      // focus can move into the queue immediately after the open class lands.
      sidebar.style.transitionProperty = open ? "transform" : "";
    }
    root.classList.toggle(OPEN_CLASS, open);
    if (sidebar && sidebar.style) {
      sidebar.style.visibility = open ? "visible" : "";
    }
    if (open) backdrop();
    var shade = root.querySelector(".attendant-queue-backdrop");
    if (shade) shade.hidden = !open;
    if (button) button.setAttribute("aria-expanded", open ? "true" : "false");
    if (open) {
      var first = visibleFocusable(root);
      if (first) {
        if (first.focus) first.focus();
        if (document.activeElement !== first && first.setAttribute) {
          first.setAttribute("tabindex", "-1");
          if (first.focus) first.focus();
        }
      }
    } else if (button) {
      button.focus();
    }
  }

  window.AttendantQueueToggle = function (force) {
    var open = typeof force === "boolean" ? force : !isOpen();
    setOpen(open);
    return open;
  };

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (target && target.closest && target.closest("#attendantOpenQueue, #attendantQueueToggle")) {
      event.preventDefault();
      window.AttendantQueueToggle(true);
      return;
    }
    if (target && target.closest && target.closest(".conversation-item")) {
      setOpen(false);
    }
  });

  document.addEventListener("keydown", function (event) {
    if (!isOpen()) return;
    if (event.key === "Escape" || event.key === "Esc") {
      event.preventDefault();
      setOpen(false);
    }
  });

  function closeOnDesktop() {
    if (window.matchMedia && window.matchMedia("(min-width: 993px)").matches && isOpen()) {
      setOpen(false);
    }
  }
  window.addEventListener("resize", closeOnDesktop);
})(window, document);
