(function (app) {
  "use strict";

  // #3219 — `app://goals?okr_id=<id>` (and a gb:// link) opens that objective
  // instead of an empty panel. Objectives load asynchronously, so the lookup
  // retries briefly and gives up quietly for an unknown id.
  function deepLinkId() {
    var params = window.__gbAppParams__ || {};
    if (params.okr_id) return String(params.okr_id);
    try {
      return new URLSearchParams(window.location.search).get("okr_id") || "";
    } catch (_) {
      return "";
    }
  }

  function openObjective(objectiveId, triesLeft) {
    if (!objectiveId) return;
    var state = app.state || {};
    var found = Array.isArray(state.objectives) &&
      state.objectives.some(function (objective) { return objective.id === objectiveId; });
    if (found) {
      if (typeof app.selectObjective === "function") app.selectObjective(objectiveId);
      return;
    }
    if (triesLeft <= 0) {
      if (typeof app.showNotification === "function") {
        app.showNotification(
          window.gbT ? window.gbT("links-open-failed", "Could not open that link.") :
            "Could not open that link.",
          "error"
        );
      }
      return;
    }
    window.setTimeout(function () { openObjective(objectiveId, triesLeft - 1); }, 300);
  }

  function boot() {
    var id = deepLinkId();
    if (id) openObjective(id, 20);
  }

  document.addEventListener("gb:deep-link", function (event) {
    var params = event && event.detail ? event.detail.params : null;
    if (params && params.okr_id) openObjective(String(params.okr_id), 20);
  });

  Object.assign(app, { openObjective: openObjective });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window.__gbGoals = window.__gbGoals || {});
