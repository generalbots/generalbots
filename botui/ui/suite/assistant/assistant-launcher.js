"use strict";
(function (window) {
  "use strict";
  // #3363 — the Assistant shell is the gbgov front end, not a launcher app by
  // default. Registering it keeps it reachable when a product explicitly opts
  // in (`apps=`/`preview_apps=`) without hard-coding it in the shared registry.
  var APP = {
    id: "assistant",
    title: window.gbT ? window.gbT("assistant-title", "Assistant") : "Assistant",
    category: "ai",
    color: "var(--id-accent)",
    hxGet: "/suite/assistant/assistant.html",
    icon: '<path d="M12 3a9 9 0 1 0 9 9"/><path d="M12 7a5 5 0 1 0 5 5"/><circle cx="12" cy="12" r="1.5"/>',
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
