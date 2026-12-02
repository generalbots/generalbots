"use strict";
/* #3035 — HTMX fragment requests carry the signed-in user's JWT. Without
   this, server-rendered grids such as /api/ui/tasks and /api/ui/crm/*
   load anonymously and silently render "No tasks yet"/empty rows even
   though the authenticated REST API has data for the caller. */
(function () {
  // #3042 — the shell's accessor can return the opaque `gb_<uuid>_<ts>` login
  // token, which the tenant resolver cannot verify, so every branch-scoped
  // fragment read the nil branch. Prefer a JWT-shaped token when one exists.
  function isJwt(value) {
    return typeof value === "string" && value.split(".").length === 3;
  }
  function suiteToken() {
    var candidates = [];
    try {
      if (typeof window.getGBAccessToken === "function") candidates.push(window.getGBAccessToken());
    } catch (_) { /* accessor may throw before boot */ }
    try {
      candidates.push(localStorage.getItem("gb-ws-token"));
      candidates.push(localStorage.getItem("gb-access-token"));
    } catch (_) { /* storage may be unavailable */ }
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
      // Server-rendered HTMX fragments (e.g. /suite/minutes/fragments/*)
      // are branch-scoped too, so they need the same identity.
      if (path.indexOf("/api/") !== 0 && path.indexOf("/suite/") !== 0) return;
      var token = suiteToken();
      if (!token) return;
      detail.headers = detail.headers || {};
      if (!detail.headers.Authorization) {
        detail.headers.Authorization = "Bearer " + token;
      }
    } catch (e) {
      /* A malformed URL must never block the fragment request. */
    }
  });
})();
