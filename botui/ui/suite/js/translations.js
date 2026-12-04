(function () {
  "use strict";

  var CANONICAL_SRC = "/suite/js/i18n.js";
  var ELEMENTS_SRC = "/suite/js/i18n-elements.js";
  var pending = [];
  var loading = false;

  function canonicalReady() {
    return !!(window.i18n && typeof window.i18n.translatePage === "function");
  }

  function flushPending() {
    var queue = pending.slice();
    pending.length = 0;
    queue.forEach(function (cb) {
      try {
        cb();
      } catch (e) {
        console.warn("gbTranslations: delegated call failed", e);
      }
    });
  }

  function runWhenReady(callback) {
    if (canonicalReady()) {
      callback();
      return;
    }
    pending.push(callback);
    if (loading) return;
    loading = true;
    var script = document.createElement("script");
    script.src = CANONICAL_SRC;
    script.onload = function () {
      var elements = document.createElement("script");
      elements.src = ELEMENTS_SRC;
      elements.onload = function () {
        loading = false;
        flushPending();
      };
      elements.onerror = function () {
        loading = false;
        console.warn("gbTranslations: could not load the element translator");
      };
      document.head.appendChild(elements);
    };
    script.onerror = function () {
      loading = false;
      console.warn("gbTranslations: could not load the canonical i18n loader");
    };
    document.head.appendChild(script);
  }

  function getLocale() {
    if (window.i18n && typeof window.i18n.getLocale === "function") {
      return window.i18n.getLocale();
    }
    try {
      return localStorage.getItem("gb-locale") || navigator.language || "en";
    } catch (e) {
      return "en";
    }
  }

  function translatePage() {
    runWhenReady(function () {
      window.i18n.translatePage();
    });
  }

  function getDictionary() {
    if (window.i18n && typeof window.i18n.getDictionary === "function") {
      return window.i18n.getDictionary();
    }
    return {};
  }

  window.gbTranslations = {
    getLocale: getLocale,
    getDictionary: getDictionary,
    translatePage: translatePage,
  };
})();
