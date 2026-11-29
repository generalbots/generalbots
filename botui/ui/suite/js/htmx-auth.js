"use strict";
/* #3035 — HTMX fragment requests carry the signed-in user's JWT. Without
   this, server-rendered grids such as /api/ui/tasks and /api/ui/crm/*
   load anonymously and silently render "No tasks yet"/empty rows even
   though the authenticated REST API has data for the caller. */
(function () {
  document.addEventListener("htmx:configRequest", function (event) {
    try {
      var detail = event.detail;
      var path = new URL(detail.path, window.location.href).pathname;
      // Server-rendered HTMX fragments (e.g. /suite/minutes/fragments/*)
      // are branch-scoped too, so they need the same identity.
      if (path.indexOf("/api/") !== 0 && path.indexOf("/suite/") !== 0) return;
      if (typeof window.getGBAccessToken !== "function") return;
      var token = window.getGBAccessToken();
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
