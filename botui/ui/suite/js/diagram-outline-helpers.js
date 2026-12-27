"use strict";

/* Small DOM and translation helpers shared by the diagram outline widget. */
(function (window) {
  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function el(tag, className) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    return node;
  }

  window.GBDiagramOutlineHelpers = { t: t, el: el };
})(window);
