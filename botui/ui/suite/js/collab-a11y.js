"use strict";
(function (window) {
  var LIVE_ID = "gb-aria-live";
  var live = null;

  function ensureLive() {
    if (live && live.parentNode) return live;
    live = document.getElementById(LIVE_ID);
    if (!live) {
      live = document.createElement("div");
      live.id = LIVE_ID;
      live.setAttribute("role", "status");
      live.setAttribute("aria-live", "polite");
      live.setAttribute("aria-atomic", "true");
      live.style.cssText =
        "position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);" +
        "clip-path:inset(50%);white-space:nowrap;";
      document.body.appendChild(live);
    }
    return live;
  }

  function announce(text, assertive) {
    var region = ensureLive();
    region.setAttribute("aria-live", assertive ? "assertive" : "polite");
    region.textContent = "";
    window.setTimeout(function () { region.textContent = String(text); }, 30);
  }

  document.addEventListener("keydown", function (e) {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    var wasOpen = !!(document.querySelector(".gbc-open, .gba-open, .gbv-open, .gbs-open") ||
      (window.GBCollabFollow && document.querySelector("#gb-follow-panel") &&
       document.querySelector("#gb-follow-panel").style.display === "block"));
    if (!wasOpen) return;
    if (window.GBCollabComments) window.GBCollabComments.close();
    if (window.GBCollabActivity) window.GBCollabActivity.close();
    if (window.GBCollabVersions) window.GBCollabVersions.close();
    if (window.GBCollabFollow) window.GBCollabFollow.hide();
    e.stopPropagation();
  });

  window.GBCollabA11y = { announce: announce, ensureLive: ensureLive };
})(window);
