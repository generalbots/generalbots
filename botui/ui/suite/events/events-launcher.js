"use strict";
(function (window) {
  "use strict";
  var APP = {
    id: "events",
    title: window.gbT ? window.gbT("events-title", "Events") : "Events",
    category: "system",
    color: "var(--id-accent)",
    hxGet: "/suite/events/events.html",
    icon: '<path d="M22 12h-4l-3 9L9 3l-3 9H2"/>',
    enabled: true,
    preview: false,
    launcher_visibility: "always"
  };

  function ensure() {
    var registry = window.APPS_REGISTRY;
    if (!Array.isArray(registry)) return;
    for (var i = 0; i < registry.length; i += 1) {
      if (registry[i] && registry[i].id === APP.id) return;
    }
    registry.push(APP);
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
