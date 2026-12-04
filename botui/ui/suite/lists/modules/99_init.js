"use strict";
(function () {
  function boot() {
    if (window.GBSegments && typeof window.GBSegments.init === "function") {
      window.GBSegments.init();
    }
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }
  document.addEventListener("htmx:afterSwap", boot);
})();
