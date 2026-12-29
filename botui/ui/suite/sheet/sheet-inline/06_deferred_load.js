"use strict";

// #4180 — boot-critical Sheet scripts load first; optional feature modules are
// injected as data blocks by sheet.html and activated after the first paint.
// Every deferred URL still executes in its original order so feature wiring
// and formula/export paths behave exactly as before, without waiting on ~100
// script requests before the first viewport can paint.
(function () {
  var current = document.currentScript;
  var root = current && current.closest
    ? current.closest('[id^="window-body-"]') : null;
  if (!root) root = document;

  function activate() {
    if (root !== document && root.isConnected === false) return;
    var deferred = Array.prototype.slice.call(
      root.querySelectorAll('script[type="text/x-gb-defer"][src]')
    );
    deferred.forEach(function (node) {
      if (!node.parentNode) return;
      var clone = document.createElement("script");
      Array.prototype.forEach.call(node.attributes, function (attr) {
        if (attr.name === "type" || attr.name === "async" || attr.name === "defer") return;
        clone.setAttribute(attr.name, attr.value);
      });
      clone.async = false;
      node.parentNode.replaceChild(clone, node);
    });
  }

  function schedule() {
    if (typeof window.requestAnimationFrame === "function") {
      window.requestAnimationFrame(function () {
        window.setTimeout(activate, 0);
      });
      return;
    }
    window.setTimeout(activate, 0);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", schedule, { once: true });
  } else {
    schedule();
  }
})();
