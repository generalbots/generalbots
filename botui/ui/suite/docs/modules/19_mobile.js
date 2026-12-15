"use strict";

(function () {
  var app = document.getElementById("docs-app");
  if (!app) return;

  var main = app.querySelector(".docs-main");
  var toggle = document.getElementById("docsSidebarToggle");
  var close = document.getElementById("docsSidebarClose");
  var backdrop = document.getElementById("docsSidebarBackdrop");

  function setDrawer(open) {
    if (!main) return;
    main.classList.toggle("sidebar-open", open);
    if (toggle) toggle.setAttribute("aria-expanded", open ? "true" : "false");
  }
  if (toggle) toggle.addEventListener("click", function () {
    setDrawer(!main.classList.contains("sidebar-open"));
  });
  if (close) close.addEventListener("click", function () { setDrawer(false); });
  if (backdrop) backdrop.addEventListener("click", function () { setDrawer(false); });
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape" && main && main.classList.contains("sidebar-open")) setDrawer(false);
  });

  var isTouch = (function () {
    try {
      return !!(window.matchMedia && (window.matchMedia("(pointer: coarse)").matches ||
        window.matchMedia("(max-width: 760px)").matches));
    } catch (e) { return false; }
  })();
  if (!isTouch) return;

  var page = app.querySelector("article.docs-doc-view");
  var scroller = document.getElementById("docs-content");

  app.addEventListener("pointerup", function (e) {
    if (e.pointerType !== "touch" || !page || !page.contains(e.target)) return;
    if (window.getSelection && String(window.getSelection())) return;
    if (document.activeElement === page) return;
    page.focus({ preventScroll: true });
  });

  function sheetInset() {
    try {
      var open = app.querySelector(".gb-command-sheet:popover-open");
      return open ? open.getBoundingClientRect().height : 0;
    } catch (e) {
      return 0;
    }
  }

  function revealCaret() {
    if (!page || document.activeElement !== page) return;
    var sel = window.getSelection && window.getSelection();
    var node = sel && sel.rangeCount ? sel.getRangeAt(0).getClientRects()[0] : null;
    if (!node || !scroller) return;
    var box = scroller.getBoundingClientRect();
    var keyboard = parseFloat(getComputedStyle(document.documentElement)
      .getPropertyValue("--gb-vv-bottom")) || 0;
    var safeBottom = box.bottom - keyboard - sheetInset() - 24;
    if (node.bottom > safeBottom) {
      scroller.scrollTop += node.bottom - safeBottom;
    } else if (node.top < box.top + 8) {
      scroller.scrollTop -= box.top + 8 - node.top;
    }
  }

  /* Opening or closing a command sheet changes the usable canvas band; bring
     the caret back into the visible part once the sheet settles. */
  app.addEventListener("toggle", function (e) {
    if (e.target && e.target.classList && e.target.classList.contains("gb-command-sheet")) {
      setTimeout(revealCaret, 30);
    }
  }, true);

  var vv = window.visualViewport;
  if (vv) {
    vv.addEventListener("resize", function () { setTimeout(revealCaret, 60); });
    vv.addEventListener("scroll", function () { setTimeout(revealCaret, 60); });
  }
  document.addEventListener("selectionchange", function () {
    if (document.activeElement === page) setTimeout(revealCaret, 30);
  });
  window.addEventListener("orientationchange", function () {
    setTimeout(revealCaret, 300);
  });
})();
