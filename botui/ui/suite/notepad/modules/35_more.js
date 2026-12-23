"use strict";

/*
 * Notepad compact commands (#3684).
 * Between the phone breakpoint and the desktop the secondary actions move
 * into one labelled More menu instead of stretching the command bar. Menu
 * items invoke the same buttons, so their handlers, disabled state and
 * localized labels stay authoritative.
 */
(function () {
  var SECONDARY = ["gb-notepad-rewrite", "gb-notepad-rename", "gb-notepad-duplicate",
    "gb-notepad-recovery-open", "gb-notepad-del"];
  var host = document.currentScript && document.currentScript.closest('[id^="window-body-"]');
  var root = (host || document).querySelector("#gb-notepad-root");
  var bar = root && root.querySelector(".gb-notepad-bar");
  var anchor = bar && bar.querySelector("#gb-notepad-rewrite");
  if (!root || !bar || !anchor || bar.querySelector("#gb-notepad-more")) return;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  var more = document.createElement("button");
  more.type = "button";
  more.id = "gb-notepad-more";
  more.className = "gb-notepad-btn gb-notepad-more";
  more.setAttribute("aria-haspopup", "menu");
  more.setAttribute("aria-expanded", "false");
  more.setAttribute("aria-controls", "gb-notepad-more-menu");
  more.textContent = t("notepad-more", "More");

  var menu = document.createElement("div");
  menu.id = "gb-notepad-more-menu";
  menu.className = "gb-notepad-more-menu";
  menu.setAttribute("role", "menu");
  menu.setAttribute("aria-label", t("notepad-more", "More"));
  menu.hidden = true;

  function items() {
    return Array.prototype.slice.call(menu.querySelectorAll('[role="menuitem"]:not(:disabled)'));
  }

  function outside(event) {
    if (!menu.contains(event.target) && event.target !== more) close(false);
  }

  function close(focusBack) {
    document.removeEventListener("pointerdown", outside, true);
    document.removeEventListener("focusin", outside, true);
    menu.hidden = true;
    more.setAttribute("aria-expanded", "false");
    if (focusBack) more.focus();
  }

  function open() {
    menu.textContent = "";
    SECONDARY.forEach(function (id) {
      var source = bar.querySelector("#" + id);
      if (!source) return;
      var item = document.createElement("button");
      item.type = "button";
      item.setAttribute("role", "menuitem");
      item.className = "gb-notepad-more-item" + (source.classList.contains("warn") ? " warn" : "");
      item.textContent = source.textContent.trim();
      item.tabIndex = -1;
      item.disabled = source.disabled;
      item.addEventListener("click", function () {
        close(true);
        source.click();
      });
      menu.appendChild(item);
    });
    menu.hidden = false;
    // Touch browsers can blur the current item before delivering a tap without
    // focusing its destination. Dismiss only on a known outside target.
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("focusin", outside, true);
    more.setAttribute("aria-expanded", "true");
    var first = items()[0];
    if (first) first.focus(); else close(true);
  }

  more.addEventListener("click", function (event) {
    event.preventDefault();
    event.stopPropagation();
    if (menu.hidden) open(); else close(true);
  });

  menu.addEventListener("keydown", function (event) {
    var list = items();
    var at = list.indexOf(document.activeElement);
    if (event.key === "Escape") { event.preventDefault(); close(true); return; }
    if (!list.length) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      var next = event.key === "ArrowDown" ? at + 1 : at - 1;
      list[(next + list.length) % list.length].focus();
    } else if (event.key === "Home") { event.preventDefault(); list[0].focus(); }
    else if (event.key === "End") { event.preventDefault(); list[list.length - 1].focus(); }
  });

  bar.insertBefore(more, anchor);
  bar.appendChild(menu);
})();
