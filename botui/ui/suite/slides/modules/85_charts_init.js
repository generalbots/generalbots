"use strict";
(function (window) {
  var C = (window.GBSlidesCharts = window.GBSlidesCharts || {});
  var bound = false;

  C.currentSlideIndex = function () {
    var active = document.querySelector(".sl-thumb.active, .sl-slide.active");
    if (active && active.getAttribute("data-index") !== null) {
      return C.num(active.getAttribute("data-index"), 0);
    }
    var thumbs = document.querySelectorAll(".sl-thumb, .sl-slide");
    for (var i = 0; i < thumbs.length; i += 1) {
      if (thumbs[i].classList && thumbs[i].classList.contains("active")) return i;
    }
    return 0;
  };

  function watchIdentity() {
    var tokens = window.GBIdentityTokens;
    if (!tokens || typeof tokens.watch !== "function" || C.identityWatched) return;
    C.identityWatched = true;
    tokens.watch(function () { if (C.canvas) C.canvas.refresh(); });
  }

  C.initUI = function () {
    C.init();
    C.link.refreshOnOpen(C.state);
    if (C.canvas) C.canvas.refresh();
    watchIdentity();
    var button = document.getElementById("slChartsBtn");
    if (!button || bound) return;
    bound = true;
    button.addEventListener("click", function () {
      var slide = C.currentSlideIndex();
      var selected = (window.SlideCanvas && window.SlideCanvas.selectedId) || "";
      var node = null;
      if (selected) {
        node = document.querySelector('#slide-canvas .sl-element[data-id="' + selected + '"]');
        if (node && node.getAttribute("data-type") !== "chart") node = null;
      }
      if (!node) node = document.querySelector('#slide-canvas .sl-element[data-type="chart"]');
      if (node && C.editor && typeof C.editor.openModel === "function") {
        C.editor.openModel(node.getAttribute("data-id"), slide);
      } else {
        C.editor.open(null, slide);
      }
    });
  };

  if (typeof document !== "undefined") {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", C.initUI);
    } else {
      C.initUI();
    }
  }
})(typeof window !== "undefined" ? window : globalThis);
