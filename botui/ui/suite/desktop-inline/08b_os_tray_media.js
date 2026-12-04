(function () {
  "use strict";
  function showMediaGrant(payload) {
    var el = document.getElementById("trayMedia");
    if (!el) return;
    var detail = (payload && (payload.detail || payload)) || {};
    var origin = String(detail.origin || "an app").slice(0, 120);
    var kinds = [];
    if (detail.audio) kinds.push("microphone");
    if (detail.video) kinds.push("camera");
    var what = kinds.length ? kinds.join(" and ") : "microphone or camera";
    var label = what + " in use by " + origin;
    el.hidden = false;
    el.classList.add("is-recording");
    el.title = label;
    el.setAttribute("aria-label", label);
    var live = document.getElementById("osTrayLiveStatus");
    if (live) live.textContent = label;
  }

  function installMediaIndicator() {
    document.addEventListener("gb-media-grant", function (e) { showMediaGrant(e); });
    try {
      var tauri = window.GBTAURI || window.__TAURI_INTERNALS__;
      var listen = tauri && tauri.event && tauri.event.listen;
      if (typeof listen === "function") {
        listen("gb-media-grant", function (e) { showMediaGrant(e && e.payload); });
      }
    } catch (ignore) {   }
  }

  installMediaIndicator();
})();
