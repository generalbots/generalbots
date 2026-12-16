"use strict";
(function () {
  var O = window.GBSlidesOutline;
  var MENU_ID = "slides-review-menu";
  var TRIGGER_ID = "slides-review-btn";
  var MENU_WIDTH = 190;
  var GAP = 4;
  var VIEWPORT_MARGIN = 8;

  var ITEMS = [
    { key: "slides-outline-menu-outline", fallback: "Outline", run: function () { window.GBSlidesOutlineView.open(); } },
    { key: "slides-outline-fr-title", fallback: "Find and replace", run: function () { window.GBSlidesFindReplace.open(); } },
    { key: "slides-outline-sections-title", fallback: "Sections", run: function () { window.GBSlidesSections.open(); } },
    { key: "slides-outline-bulk-title", fallback: "Bulk slide actions", run: function () { window.GBSlidesBulk.open(); } },
    { key: "slides-outline-notes-title", fallback: "Notes workspace", run: function () { window.GBSlidesNotes.open(); } },
    { key: "slides-outline-a11y-title", fallback: "Accessibility", run: function () { window.GBSlidesAccessibility.open(); } },
    { key: "slides-outline-props-title-dialog", fallback: "Deck properties", run: function () { window.GBSlidesProperties.open(); } }
  ];

  function triggerFor(menu) {
    var scope = scopeOf(menu);
    if (scope && typeof scope.querySelector === "function") {
      return scope.querySelector("#" + TRIGGER_ID);
    }
    return document.getElementById(TRIGGER_ID);
  }

  /* Slides can be open in more than one desktop window; ids repeat, so every
     lookup stays inside the window that owns the menu. */
  function scopeOf(node) {
    if (!node || typeof node.closest !== "function") return null;
    return node.closest('[id^="window-body-slides"]') || node.closest(".slides-app");
  }

  function liveMenus() {
    return document.querySelectorAll("#" + MENU_ID);
  }

  function closeMenu(menu) {
    menu.setAttribute("hidden", "");
    var trigger = triggerFor(menu);
    if (trigger) trigger.setAttribute("aria-expanded", "false");
  }

  /* #3880 — the toolbar rows scroll horizontally (slides.css) and clip their
     overflow vertically, so an absolutely positioned menu nested inside them
     painted zero rows and lost every elementFromPoint. The menu is now a
     viewport-fixed layer hosted outside the toolbar; both axes are clamped to
     the viewport so the whole menu stays visible at every width. */
  function menuSize(menu) {
    if (typeof menu.getBoundingClientRect === "function") {
      var rect = menu.getBoundingClientRect();
      if (rect && rect.width > 0) return { width: rect.width, height: rect.height };
    }
    return { width: menu.offsetWidth || MENU_WIDTH, height: menu.offsetHeight || 0 };
  }

  function place(menu, trigger) {
    if (!trigger || typeof trigger.getBoundingClientRect !== "function") return;
    var anchor = trigger.getBoundingClientRect();
    if (!anchor || !isFinite(anchor.right)) return;
    var size = menuSize(menu);
    var width = size.width || MENU_WIDTH;
    var viewportWidth = window.innerWidth || 0;
    var viewportHeight = window.innerHeight || 0;
    var left = anchor.right - width;
    if (viewportWidth > 0) {
      left = Math.min(Math.max(VIEWPORT_MARGIN, left), viewportWidth - width - VIEWPORT_MARGIN);
    }
    var top = anchor.bottom + GAP;
    if (viewportHeight > 0 && size.height > 0 && top + size.height > viewportHeight - VIEWPORT_MARGIN) {
      top = Math.max(VIEWPORT_MARGIN, anchor.top - size.height - GAP);
    }
    menu.style.left = Math.max(0, Math.round(left)) + "px";
    menu.style.top = Math.max(0, Math.round(top)) + "px";
  }

  function reposition() {
    liveMenus().forEach(function (menu) {
      if (menu.hasAttribute("hidden")) return;
      place(menu, triggerFor(menu));
    });
  }

  function menuHost() {
    var scope = O.scope();
    if (scope && scope.nodeType === 1) return scope;
    return document.body || document.documentElement;
  }

  function openMenu(menu) {
    menu.removeAttribute("hidden");
    var trigger = triggerFor(menu);
    if (trigger) trigger.setAttribute("aria-expanded", "true");
    place(menu, trigger);
    var first = menu.querySelector("button");
    if (first) first.focus();
  }

  /* One document-level guard for every mounted menu. Builds can happen again
     after an HTMX swap; the handler always resolves live menus by id and keeps
     each one inside its own Slides window. */
  function bindGlobal() {
    if (window.__slidesReviewBound) return;
    window.__slidesReviewBound = true;
    document.addEventListener("click", function (event) {
      var target = event.target;
      liveMenus().forEach(function (menu) {
        if (menu.hasAttribute("hidden")) return;
        if (menu.contains(target)) return;
        var trigger = triggerFor(menu);
        if (trigger && (trigger === target || trigger.contains(target))) return;
        closeMenu(menu);
      });
    });
    document.addEventListener("keydown", function (event) {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      var scope = scopeOf(event.target);
      liveMenus().forEach(function (menu) {
        if (menu.hasAttribute("hidden")) return;
        if (scope && scopeOf(menu) !== scope) return;
        event.preventDefault();
        closeMenu(menu);
        var trigger = triggerFor(menu);
        if (trigger) trigger.focus();
      });
    });
    document.addEventListener("scroll", reposition, true);
    if (typeof window.addEventListener === "function") {
      window.addEventListener("resize", reposition);
    }
  }

  function build() {
    var scope = O.scope();
    var toolbar = O.$(".slides-toolbar-row-main .toolbar-right", scope);
    if (!toolbar || O.$("#" + MENU_ID, scope)) return;
    var wrap = O.el("div", "slides-review-wrap");
    var trigger = O.el("button", "btn-icon slides-review-btn",
      O.t("slides-outline-menu", "Review"), "slides-outline-menu");
    trigger.type = "button";
    trigger.id = TRIGGER_ID;
    trigger.setAttribute("aria-haspopup", "true");
    trigger.setAttribute("aria-expanded", "false");
    trigger.setAttribute("aria-label", O.t("slides-outline-menu-aria", "Open review tools"));
    trigger.setAttribute("data-i18n-aria-label", "slides-outline-menu-aria");
    var menu = O.el("div", "slides-review-menu");
    menu.id = MENU_ID;
    menu.setAttribute("role", "menu");
    menu.setAttribute("hidden", "");
    ITEMS.forEach(function (spec) {
      var item = O.el("button", "slides-review-item", O.t(spec.key, spec.fallback), spec.key);
      item.type = "button";
      item.setAttribute("role", "menuitem");
      item.addEventListener("click", function () {
        closeMenu(menu);
        O.closePanels();
        spec.run();
      });
      menu.appendChild(item);
    });
    trigger.addEventListener("click", function (event) {
      event.stopPropagation();
      if (menu.hasAttribute("hidden")) openMenu(menu); else closeMenu(menu);
    });
    menu.addEventListener("keydown", function (event) {
      var items = O.$$("button", menu);
      var index = items.indexOf(document.activeElement);
      if (event.key === "Escape") { event.preventDefault(); closeMenu(menu); trigger.focus(); }
      else if (event.key === "ArrowDown") { event.preventDefault(); items[(index + 1) % items.length].focus(); }
      else if (event.key === "ArrowUp") { event.preventDefault(); items[(index - 1 + items.length) % items.length].focus(); }
    });
    wrap.appendChild(trigger);
    toolbar.insertBefore(wrap, toolbar.firstChild);
    menuHost().appendChild(menu);
    bindGlobal();
  }

  function restore() {
    if (window.GBSlidesSections) window.GBSlidesSections.annotate();
    if (window.GBSlidesBulk) window.GBSlidesBulk.restore();
  }

  window.GBSlidesReview = {
    outline: function () { return window.GBSlidesOutlineView.open(); },
    find: function () { return window.GBSlidesFindReplace.open(); },
    sections: function () { return window.GBSlidesSections.open(); },
    bulk: function () { return window.GBSlidesBulk.open(); },
    notes: function () { return window.GBSlidesNotes.open(); },
    accessibility: function () { return window.GBSlidesAccessibility.open(); },
    properties: function () { return window.GBSlidesProperties.open(); }
  };

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", build);
  else build();
  document.addEventListener("htmx:afterSwap", function () { window.setTimeout(restore, 0); });
})();
