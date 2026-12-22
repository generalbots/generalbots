"use strict";
(function () {
  // #3693 — the standalone analytics bootstrap and the desktop shell both load
  // this file. Keep exactly one configRequest listener and let a caller detect
  // that the transport is already installed.
  if (window.__GB_HTMX_AUTH__) { return; }
  window.__GB_HTMX_AUTH__ = true;

  function isJwt(value) {
    return typeof value === "string" && value.split(".").length === 3;
  }
  // #3670 — the readable credential comes from the suite resolver only.
  // GBSecurity.getToken() already covers the legacy `gb-ws-token` /
  // `gb-access-token` fallbacks, so this transport must not read storage.
  function suiteToken() {
    var candidates = [];
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        candidates.push(window.GBSecurity.getToken());
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        candidates.push(window.GBSession.token());
      }
      if (typeof window.getGBAccessToken === "function") candidates.push(window.getGBAccessToken());
    } catch (_) {   }
    for (var i = 0; i < candidates.length; i += 1) {
      if (isJwt(candidates[i])) return candidates[i];
    }
    for (var j = 0; j < candidates.length; j += 1) {
      if (candidates[j]) return candidates[j];
    }
    return "";
  }

  document.addEventListener("htmx:configRequest", function (event) {
    try {
      var detail = event.detail;
      if (!detail || typeof detail.path !== "string" || !detail.path) return;
      var url = new URL(detail.path, document.baseURI || window.location.href);
      if (url.origin !== window.location.origin || url.username || url.password) return;
      var path = url.pathname;
      if (path.indexOf("/api/") !== 0 && path.indexOf("/suite/") !== 0) return;
      var token = suiteToken();
      if (!token) return;
      detail.headers = detail.headers || {};
      if (!Object.keys(detail.headers).some(function (key) { return key.toLowerCase() === "authorization"; })) {
        detail.headers.Authorization = "Bearer " + token;
      }
    } catch (e) {
    }
  });
})();
