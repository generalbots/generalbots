"use strict";

// The lock screen is a desktop/ISO-only OS semantic. The web build must rely
// on the server-side auth gate instead: a client-side overlay backed by
// sessionStorage is trivially editable in DevTools and offers no protection.
(function () {
  function isOsEdition() {
    var cfg = window.productConfig || {};
    var declared = String(cfg.edition || "").toLowerCase();
    if (declared === "cloud" || declared === "desktop" || declared === "os") {
      return declared !== "cloud";
    }
    if (cfg.shell_mode === true || cfg.no_security === true) return true;
    // A Tauri shim is also present in the web shell, so it is NOT a valid
    // desktop signal. Fail closed: without an explicit OS product config the
    // page is a browser build and must use the server-side auth gate.
    return false;
  }

  function t(key, fallback) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback);
    if (typeof window._t === "function") {
      var value = window._t(key, fallback);
      if (value && value !== key) return value;
    }
    return fallback;
  }

  function wire() {
    if (!isOsEdition() || document.getElementById("trayLock")) return;
    var right = document.querySelector(".taskbar-right");
    if (!right) return;
    var clock = document.getElementById("taskbarClock");
    var button = document.createElement("button");
    button.className = "tray-btn";
    button.id = "trayLock";
    button.type = "button";
    button.title = t("taskbar-lock", "Lock screen");
    button.setAttribute("aria-label", t("taskbar-lock", "Lock screen"));
    button.setAttribute("data-i18n-title", "taskbar-lock");
    button.setAttribute("data-i18n-aria-label", "taskbar-lock");
    button.addEventListener("click", function () {
      if (window.LockScreen) window.LockScreen.lock();
    });
    var svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("fill", "none");
    svg.setAttribute("stroke", "currentColor");
    svg.setAttribute("stroke-width", "2");
    svg.setAttribute("width", "16");
    svg.setAttribute("height", "16");
    svg.setAttribute("aria-hidden", "true");
    ["M7 11V7a5 5 0 0 1 10 0v4"].forEach(function (path) {
      var node = document.createElementNS("http://www.w3.org/2000/svg", "path");
      node.setAttribute("d", path);
      svg.appendChild(node);
    });
    var rect = document.createElementNS("http://www.w3.org/2000/svg", "rect");
    rect.setAttribute("x", "3");
    rect.setAttribute("y", "11");
    rect.setAttribute("width", "18");
    rect.setAttribute("height", "11");
    rect.setAttribute("rx", "2");
    svg.insertBefore(rect, svg.firstChild);
    button.appendChild(svg);
    right.insertBefore(button, clock || null);
  }

  window.GBOSLock = { isOsEdition: isOsEdition, wire: wire };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", wire, { once: true });
  } else {
    wire();
  }
})();
