"use strict";
(function (window) {
  "use strict";
  // #3363 — Biometry lives outside the shared window-manager registry (the
  // 75-entry list is owned elsewhere). This module registers it at runtime,
  // the same way events-launcher.js does, so the entry can be removed without
  // editing that shared file. Identity/KYC is a restricted surface: it stays
  // preview-gated, and the page plus the API repeat the admin check.
  var APP = {
    id: "biometry",
    title: window.gbT ? window.gbT("biometry-title", "Biometry") : "Biometry",
    category: "business",
    color: "var(--id-accent)",
    hxGet: "/suite/biometry/biometry.html",
    icon: '<path d="M12 2a10 10 0 1 0 10 10"/><path d="M12 6a6 6 0 1 0 6 6"/><circle cx="12" cy="12" r="2"/><path d="M12 2v4M20 12h2"/>',
    enabled: true,
    preview: true,
    launcher_visibility: "preview"
  };

  function ensure() {
    var list = window.APPS_REGISTRY;
    if (!Array.isArray(list)) return;
    for (var i = 0; i < list.length; i += 1) {
      if (list[i] && list[i].id === APP.id) return;
    }
    list.push(APP);
  }

  ensure();
  window.addEventListener("gb-apps-catalog-loaded", ensure);
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", ensure, { once: true });
  } else {
    ensure();
  }
  window.setTimeout(ensure, 50);
})(window);
