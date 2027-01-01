"use strict";
(function (global) {
  var ns = global.GBSegments || {};
  global.GBSegments = ns;

  ns.t = function (key, fallback, params) {
    var text = typeof global.gbT === "function" ? global.gbT(key, fallback, params) : fallback;
    if (!params) return text;
    return text.replace(/\{\s*\$?(\w+)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  };

  ns.escapeHtml = function (value) {
    if (value == null) return "";
    return String(value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  };

  ns.FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

  ns.byId = function (id) { return document.getElementById(id); };

  ns.clear = function (node) {
    if (!node) return;
    while (node.firstChild) node.removeChild(node.firstChild);
  };

  ns.debounce = function (fn, delay) {
    var timer = null;
    return function () {
      var args = Array.prototype.slice.call(arguments);
      if (timer) clearTimeout(timer);
      timer = setTimeout(function () { timer = null; fn.apply(null, args); }, delay);
    };
  };
})(window);
