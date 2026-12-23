"use strict";
function docsT(key, fallback, params) {
  if (window.gbT) return window.gbT(key, fallback, params);
  var text = fallback || key;
  if (params && typeof params === "object") {
    Object.keys(params).forEach(function (name) {
      var escaped = String(name).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      var value = params[name] == null ? "" : String(params[name]);
      text = String(text).replace(
        new RegExp("\\{\\s*\\$?\\s*" + escaped + "\\s*\\}", "g"),
        function () { return value; }
      );
    });
  }
  return text;
}
