"use strict";
(function () {
  var A = window.GBTranslation;
  if (!A) return;

  function init() {
    var root = document.querySelector('[data-gb-app="translation"]') || document;
    A.applyI18n(root);
    A.events.bind();
    if (A.render && typeof A.render.syncReview === "function") A.render.syncReview();
    A.actions.loadAll();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
