"use strict";
/*
 * #3659 — Slides adapter for the shared toolbar overflow module.
 */
(function () {
  function init() {
    if (!window.GBToolbarOverflow) return;
    window.GBToolbarOverflow.init({
      roots: ".slides-toolbar-row, .slides-toolbar .toolbar-center",
      commandSelector: "button, select, input, .sl-color, label, [role='button']",
      moreKey: "slides-overflow-more",
      moreFallback: "More commands",
      emptyKey: "slides-overflow-empty",
      emptyFallback: "No hidden commands",
      ensurePosition: true
    });
  }
  window.slidesInitToolbarOverflow = init;
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
  setTimeout(init, 300);
  setTimeout(init, 1200);
})();
