"use strict";

/* #4204 — keyboard access for the pivot dialog: Escape closes, Tab stays in
 * the modal, and focus returns to the opener after the dialog is removed. */
(function () {
  var lastFocus = null;
  var modalWasOpen = false;
  function modal() {
    return typeof document.getElementById === "function" ? document.getElementById("pivot-modal") : null;
  }
  function focusables(root) {
    if (!root || !root.querySelectorAll) return [];
    return Array.prototype.slice.call(root.querySelectorAll(
      "button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex='0']"))
      .filter(function (element) { return !element.hidden && element.offsetParent !== null; });
  }
  function close(box) {
    var button = box && box.querySelector ? box.querySelector("[data-pivot-close]") : null;
    if (button && typeof button.click === "function") { button.click(); return; }
    if (box && box.parentNode) box.parentNode.removeChild(box);
  }
  function onKey(event) {
    var box = modal();
    if (!box || box.isConnected === false) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      close(box);
      return;
    }
    if (event.key !== "Tab") return;
    var list = focusables(box);
    if (!list.length) return;
    var first = list[0];
    var last = list[list.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }
  function onFocus(event) {
    var box = modal();
    var target = event && event.target;
    if (!box || (target && box.contains && box.contains(target))) return;
    if (target && typeof target.focus === "function") lastFocus = target;
  }
  function sync() {
    var box = modal();
    if (box && !modalWasOpen) {
      modalWasOpen = true;
      var first = (box.querySelector && box.querySelector("#pivot-source-range")) || focusables(box)[0];
      if (first && typeof first.focus === "function") first.focus();
    } else if (!box && modalWasOpen) {
      modalWasOpen = false;
      if (lastFocus && lastFocus.isConnected !== false && typeof lastFocus.focus === "function") lastFocus.focus();
      lastFocus = null;
    }
  }
  document.addEventListener("keydown", onKey, true);
  document.addEventListener("focusin", onFocus, true);
  if (typeof MutationObserver === "function" && document.body && document.body.nodeType === 1) {
    new MutationObserver(sync).observe(document.body, { childList: true, subtree: true });
  }
  window.SheetPivotA11y = { sync: sync, focusables: focusables };
})();
