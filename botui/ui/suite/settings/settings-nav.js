"use strict";
(function () {
  function activate(section, anchor) {
    if (!section) return;
    var sections = document.querySelectorAll(".settings-section");
    for (var i = 0; i < sections.length; i++) {
      sections[i].classList.remove("active");
    }
    var target = document.getElementById(section + "-section");
    if (target) target.classList.add("active");
    var items = document.querySelectorAll(".settings-nav .nav-item");
    for (var j = 0; j < items.length; j++) {
      items[j].classList.remove("active");
    }
    if (anchor) {
      anchor.classList.add("active");
    } else {
      var match = document.querySelector('.settings-nav a[href="#' + section + '"]');
      if (match) match.classList.add("active");
    }
    if (/\/settings(\/|$)/.test(window.location.pathname)) {
      try {
        history.replaceState(null, "", "#" + section);
      } catch (e) {
      }
    }
    if (section === "os" && typeof window.loadOsPanel === "function") {
      try { window.loadOsPanel(); } catch (e) {   }
    }
    if (typeof window.GBSettingsOnSection === "function") {
      try { window.GBSettingsOnSection(section); } catch (e) {   }
    }
  }

  function onClick(event) {
    var anchor = event.target && event.target.closest
      ? event.target.closest(".settings-nav a[href^='#']")
      : null;
    if (!anchor) return;
    var section = (anchor.getAttribute("href") || "").slice(1);
    if (!section) return;
    event.preventDefault();
    event.stopPropagation();
    activate(section, anchor);
  }

  document.addEventListener("click", onClick, true);

  function initFromHash() {
    if (!/\/settings(\/|$)/.test(window.location.pathname)) return;
    var section = (window.location.hash || "").slice(1);
    if (!section) return;
    if (!document.getElementById(section + "-section")) return;
    activate(section, null);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", initFromHash);
  } else {
    initFromHash();
  }

  window.GBSettingsActivateSection = activate;
})();
