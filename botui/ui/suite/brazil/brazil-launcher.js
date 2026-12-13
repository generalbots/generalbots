"use strict";
(function (window) {
  "use strict";
  // #3363 — Brazilian tax compliance ships as a self-registering launcher so
  // the shared registry stays untouched. Regional/regulatory surface: preview
  // gated, and the page repeats the availability check.
  var APP = {
    id: "brazil",
    title: window.gbT ? window.gbT("brazil-title", "Brazilian tax compliance") : "Brazilian tax compliance",
    category: "business",
    color: "var(--id-accent)",
    hxGet: "/suite/brazil/brazil.html",
    icon: '<path d="M12 2l10 10-10 10L2 12z"/><circle cx="12" cy="12" r="3"/>',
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
