"use strict";
/*
 * #3659 — Docs adapter for the shared toolbar overflow module.
 */
(function () {
  function init() {
    if (!window.GBToolbarOverflow) return;
    window.GBToolbarOverflow.init({
      roots: ".docs-toolbar-row, .docs-toolbar .toolbar-center",
      commandSelector: "button, select, input, .docs-color, [role='button']",
      moreKey: "docs-overflow-more",
      moreFallback: "More commands",
      emptyKey: "docs-overflow-empty",
      emptyFallback: "No hidden commands"
    });
  }
  window.docsInitToolbarOverflow = init;
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
  setTimeout(init, 300);
})();
