(function () {
  "use strict";
  try {
    var stored = localStorage.getItem("gb-theme") || localStorage.getItem("gb-appearance");
    var scheme = "";
    try {
      var parsed = JSON.parse(stored || "null");
      if (parsed && typeof parsed === "object") {
        scheme = parsed.scheme || parsed.theme || parsed.mode || "";
      } else if (typeof parsed === "string") {
        scheme = parsed;
      }
    } catch (error) {
      scheme = stored || "";
    }
    if (/dark/i.test(String(scheme))) {
      document.documentElement.dataset.colorScheme = "dark";
    } else if (/light/i.test(String(scheme))) {
      document.documentElement.dataset.colorScheme = "light";
    } else {
      var dark = window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
      document.documentElement.dataset.colorScheme = dark ? "dark" : "light";
    }
  } catch (error) {
    document.documentElement.dataset.colorScheme = "light";
  }
})();
