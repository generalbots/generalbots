(function (app) {
  "use strict";

  // #3219 — `app://goals?okr_id=<id>` (and a gb:// link) opens that objective
  // instead of an empty panel. Objectives load asynchronously, so the lookup
  // retries briefly and gives up quietly for an unknown id.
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

  // #3227 — `app://goals?okr_id=…&tab=runs&kr_id=…` opens the Runs tab already
  // filtered to that key result, so a badge link lands on real run data.
  function openKeyResult(krId, triesLeft) {
    var objective = app.state && app.state.selectedObjective;
    var krs = (objective && objective.key_results) || [];
    var found = krs.some(function (kr) { return kr && kr.id === krId; });
    if (found) {
      if (typeof app.openRunsForKeyResult === "function") app.openRunsForKeyResult(krId);
      return;
    }
    if (triesLeft <= 0) return;
    window.setTimeout(function () { openKeyResult(krId, triesLeft - 1); }, 300);
  }

  function openTarget(params, triesLeft) {
    var objectiveId = params && params.okr_id ? String(params.okr_id) : "";
    if (!objectiveId) return;
    var found = Array.isArray(app.state && app.state.objectives) &&
      app.state.objectives.some(function (objective) { return objective.id === objectiveId; });
    if (found) {
      if (typeof app.selectObjective === "function") app.selectObjective(objectiveId);
      if (params.tab && typeof app.switchGoalsView === "function") {
        app.switchGoalsView(String(params.tab), { keepFilter: true });
      }
      if (params.kr_id) openKeyResult(String(params.kr_id), 20);
      return;
    }
    if (triesLeft <= 0) return;
    window.setTimeout(function () { openTarget(params, triesLeft - 1); }, 300);
  }

  function deepLinkParams() {
    var params = window.__gbAppParams__ || {};
    var out = {
      okr_id: params.okr_id ? String(params.okr_id) : "",
      kr_id: params.kr_id ? String(params.kr_id) : "",
      tab: params.tab ? String(params.tab) : "",
    };
    try {
      var query = new URLSearchParams(window.location.search);
      out.okr_id = out.okr_id || query.get("okr_id") || "";
      out.kr_id = out.kr_id || query.get("kr_id") || "";
      out.tab = out.tab || query.get("tab") || "";
    } catch (_) {
    }
    return out;
  }

  document.addEventListener("gb:deep-link", function (event) {
    var params = event && event.detail ? event.detail.params : null;
    if (!params) return;
    var merged = deepLinkParams();
    ["okr_id", "kr_id", "tab"].forEach(function (key) {
      if (params[key]) merged[key] = String(params[key]);
    });
    if (merged.okr_id) openTarget(merged, 20);
  });

  function boot() {
    var params = deepLinkParams();
    if (params.okr_id) openTarget(params, 20);
  }

  Object.assign(app, { openObjective: openObjective, openTarget: openTarget });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window.__gbGoals = window.__gbGoals || {});
