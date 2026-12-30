"use strict";

/* #3680 — resizable Mail folder rail: pointer drag and keyboard resizing,
   persisted per mailbox account through GBMailUI preferences. */
(function (window, document) {
  if (window.GBMailRailResize) return;
  var MIN = 180;
  var MAX = 420;
  var DEFAULT = 224;
  var STEP = 16;

  function clamp(value) {
    var width = Math.round(Number(value) || DEFAULT);
    if (!isFinite(width)) width = DEFAULT;
    return Math.max(MIN, Math.min(MAX, width));
  }

  function layout() {
    return document.querySelector(".mail-layout");
  }

  function handle() {
    return document.getElementById("mail-rail-resizer");
  }

  function applyWidth(width) {
    var root = layout();
    var next = clamp(width);
    if (root && root.style && typeof root.style.setProperty === "function") {
      root.style.setProperty("--mail-rail-width", next + "px");
    }
    var grip = handle();
    if (grip) {
      grip.setAttribute("aria-valuenow", String(next));
      grip.setAttribute("aria-valuetext", String(next));
    }
    return next;
  }

  function saveWidth(width) {
    var next = applyWidth(width);
    if (window.GBMailUI && typeof window.GBMailUI.writePrefs === "function") {
      window.GBMailUI.writePrefs({ railWidth: next });
    }
    return next;
  }

  function applyFromPrefs() {
    var width = DEFAULT;
    if (window.GBMailUI && typeof window.GBMailUI.readPrefs === "function") {
      var prefs = window.GBMailUI.readPrefs() || {};
      if (typeof prefs.railWidth === "number") width = prefs.railWidth;
    }
    return applyWidth(width);
  }

  function bind() {
    var grip = handle();
    var root = layout();
    if (!grip || !root || grip.dataset.railResizeBound === "1") {
      applyFromPrefs();
      return;
    }
    grip.dataset.railResizeBound = "1";
    grip.addEventListener("pointerdown", function (event) {
      if (event.button !== undefined && event.button !== 0) return;
      var rect = root.getBoundingClientRect();
      if (!rect || !rect.width) return;
      event.preventDefault();
      if (grip.setPointerCapture) {
        try { grip.setPointerCapture(event.pointerId); } catch (error) { /* ignore */ }
      }
      var startX = event.clientX;
      var gripRect = grip.getBoundingClientRect ? grip.getBoundingClientRect() : null;
      var startWidth = gripRect && gripRect.left
        ? clamp(gripRect.left - rect.left)
        : clamp(parseFloat(root.style.getPropertyValue("--mail-rail-width")) || DEFAULT);
      function move(moveEvent) {
        applyWidth(startWidth + (moveEvent.clientX - startX));
      }
      function stop() {
        grip.removeEventListener("pointermove", move);
        grip.removeEventListener("pointerup", stop);
        grip.removeEventListener("pointercancel", stop);
        var now = parseInt(grip.getAttribute("aria-valuenow") || "", 10);
        saveWidth(isFinite(now) ? now : startWidth);
      }
      grip.addEventListener("pointermove", move);
      grip.addEventListener("pointerup", stop);
      grip.addEventListener("pointercancel", stop);
    });
    grip.addEventListener("keydown", function (event) {
      var current = clamp(parseInt(grip.getAttribute("aria-valuenow") || "", 10) || applyFromPrefs());
      var next = null;
      if (event.key === "ArrowLeft" || event.key === "ArrowDown") next = current - STEP;
      else if (event.key === "ArrowRight" || event.key === "ArrowUp") next = current + STEP;
      else if (event.key === "Home") next = MIN;
      else if (event.key === "End") next = MAX;
      else return;
      event.preventDefault();
      saveWidth(next);
    });
    applyFromPrefs();
  }

  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    if (target && (target.id === "accounts-list" || target.id === "mailTplSlot1")) bind();
  });
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }

  window.GBMailRailResize = {
    MIN: MIN,
    MAX: MAX,
    DEFAULT: DEFAULT,
    clamp: clamp,
    applyWidth: applyWidth,
    saveWidth: saveWidth,
    applyFromPrefs: applyFromPrefs,
    bind: bind
  };
})(window, document);
