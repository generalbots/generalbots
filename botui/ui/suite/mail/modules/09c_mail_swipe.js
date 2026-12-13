"use strict";

/*
 * Mail row focus and swipe (#3481).
 *
 * A left swipe on a conversation arms Archive while the finger is moving and
 * runs the same command on release, so touch has a shortcut without a hidden
 * menu. Rows are delegated from the list container: a swap of #mail-list
 * needs no rebinding and cannot leave a stale handler on a removed node.
 */
(function (window, document) {
  if (window.GBMailSwipe) return;

  var startX = 0;
  var startY = 0;
  var armedRow = null;

  function triage() {
    return window.GBMailTriage || null;
  }

  function rows() {
    return Array.prototype.slice.call(document.querySelectorAll("#mail-list .mail-item"));
  }

  function bindRows() {
    var api = triage();
    if (!api) return;
    rows().forEach(function (row) {
      row.dataset.mailTriageBound = "1";
      if (row.dataset.mailFocusBound) return;
      row.dataset.mailFocusBound = "1";
      row.addEventListener("focus", function () {
        rows().forEach(function (other) {
          if (other !== row) other.classList.remove("mail-focused");
        });
        row.classList.add("mail-focused");
      });
    });
  }

  function reset() {
    if (armedRow) armedRow.classList.remove("mail-swipe-armed");
    armedRow = null;
    startX = 0;
    startY = 0;
  }

  function bind() {
    var list = document.getElementById("mail-list");
    if (!list || list.dataset.mailSwipeBound) return;
    list.dataset.mailSwipeBound = "1";
    list.addEventListener("pointerdown", function (event) {
      if (event.pointerType === "mouse") return;
      var row = event.target.closest ? event.target.closest(".mail-item") : null;
      if (!row) return;
      armedRow = row;
      startX = event.clientX;
      startY = event.clientY;
    });
    list.addEventListener("pointermove", function (event) {
      if (!armedRow) return;
      var dx = event.clientX - startX;
      var dy = Math.abs(event.clientY - startY);
      if (dy > 40) return;
      armedRow.classList.toggle("mail-swipe-armed", dx < -60);
    });
    list.addEventListener("pointerup", function () {
      var api = triage();
      if (armedRow && armedRow.classList.contains("mail-swipe-armed") && api) {
        var id = armedRow.getAttribute("data-thread-id") || armedRow.getAttribute("data-message-id");
        api.archiveIds(id ? [id] : [], api.scopeOf(armedRow));
      }
      reset();
    });
    list.addEventListener("pointercancel", reset);
  }

  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    if (target && target.id === "mail-list") {
      bind();
      bindRows();
    }
  });
  document.addEventListener("DOMContentLoaded", function () {
    bind();
    bindRows();
    var api = triage();
    if (api) api.state.onRowsBound = bindRows;
  });
  if (document.readyState !== "loading") {
    bind();
    bindRows();
  }

  window.GBMailSwipe = { bind: bind, bindRows: bindRows };
})(window, document);
