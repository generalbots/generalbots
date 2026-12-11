"use strict";
(function () {
  function isJwt(value) {
    return typeof value === "string" && value.split(".").length === 3;
  }
  function suiteToken() {
    var candidates = [];
    try {
      if (window.GBSession && typeof window.GBSession.token === "function") {
        candidates.push(window.GBSession.token());
      }
      if (typeof window.getGBAccessToken === "function") candidates.push(window.getGBAccessToken());
    } catch (_) {   }
    try {
      candidates.push(localStorage.getItem("gb-ws-token"));
      candidates.push(localStorage.getItem("gb-access-token"));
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
      var path = new URL(detail.path, window.location.href).pathname;
      if (path.indexOf("/api/") !== 0 && path.indexOf("/suite/") !== 0) return;
      var token = suiteToken();
      if (!token) return;
      detail.headers = detail.headers || {};
      if (!detail.headers.Authorization) {
        detail.headers.Authorization = "Bearer " + token;
      }
    } catch (e) {
    }
  });
})();
