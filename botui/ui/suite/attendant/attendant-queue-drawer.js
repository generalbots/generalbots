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

  function setOpen(open) {
    var root = layout();
    var button = toggleButton();
    if (!root) return;
    root.classList.toggle(OPEN_CLASS, open);
    if (open) backdrop();
    var shade = root.querySelector(".attendant-queue-backdrop");
    if (shade) shade.hidden = !open;
    if (button) button.setAttribute("aria-expanded", open ? "true" : "false");
    if (open) {
      var first = root.querySelector(".queue-sidebar .conversation-item, .queue-sidebar button, .queue-sidebar a");
      if (first) first.focus();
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
    if (window.matchMedia && window.matchMedia("(min-width: 769px)").matches && isOpen()) {
      setOpen(false);
    }
  }
  window.addEventListener("resize", closeOnDesktop);
})(window, document);
