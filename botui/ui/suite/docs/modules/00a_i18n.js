"use strict";
function docsT(key, fallback, params) {
  if (window.gbT) return window.gbT(key, fallback, params);
  return fallback || key;
}
