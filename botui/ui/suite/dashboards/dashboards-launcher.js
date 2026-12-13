"use strict";
(function (window) {
  "use strict";
  // #3363 — Dashboards (saved dashboards + viewers) is outside the shared
  // registry. Register it at runtime, preview gated; the backend answers 403
  // for roles without dashboard access and the page renders that as denied.
  var APP = {
    id: "dashboards",
    title: window.gbT ? window.gbT("nav-dashboards", "Dashboards") : "Dashboards",
    category: "business",
    color: "var(--id-accent)",
    hxGet: "/suite/dashboards/dashboards.html",
    icon: '<rect x="3" y="3" width="8" height="8" rx="1"/><rect x="13" y="3" width="8" height="5" rx="1"/><rect x="13" y="10" width="8" height="11" rx="1"/><rect x="3" y="13" width="8" height="8" rx="1"/>',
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
