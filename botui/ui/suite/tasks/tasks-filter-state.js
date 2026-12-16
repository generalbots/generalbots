// #4306 — owner/priority/stage filters and pagination for the Tasks list.
// Keeps the chosen filter across refreshes and ignores older responses.
(function (window, document) {
  "use strict";

  var FILTER_IDS = ["task-filter-priority", "task-filter-stage", "task-filter-owner"];

  function buildUrl(rawUrl, resetOffset) {
    try {
      var base = (window.location && window.location.origin) || "http://localhost";
      var url = new URL(rawUrl, base);
      var priority = document.getElementById("task-filter-priority");
      var stage = document.getElementById("task-filter-stage");
      var owner = document.getElementById("task-filter-owner");
      if (priority) {
        if (priority.value) url.searchParams.set("priority", priority.value);
        else url.searchParams.delete("priority");
      }
      if (stage) {
        if (stage.value) url.searchParams.set("stage", stage.value);
        else url.searchParams.delete("stage");
      }
      if (owner) {
        if (owner.value === "me") {
          url.searchParams.set("assigned_to", "me");
          url.searchParams.delete("assignee_id");
        } else if (owner.value) {
          url.searchParams.set("assignee_id", owner.value);
          url.searchParams.delete("assigned_to");
        } else {
          url.searchParams.delete("assigned_to");
          url.searchParams.delete("assignee_id");
        }
      }
      if (resetOffset !== false) url.searchParams.delete("offset");
      var query = url.searchParams.toString();
      return url.pathname + (query ? "?" + query : "");
    } catch (error) {
      return rawUrl;
    }
  }

  function bindControls() {
    if (!document.__gbTaskFilterChangeBound) {
      document.__gbTaskFilterChangeBound = true;
      document.addEventListener("change", function (event) {
        var target = event.target;
        if (!target || FILTER_IDS.indexOf(target.id) === -1) return;
        if (typeof window.syncTaskFilters === "function") window.syncTaskFilters();
      });
    }
    if (!document.__gbTaskPageBound) {
      document.__gbTaskPageBound = true;
      document.addEventListener("click", function (event) {
        var target = event.target && event.target.closest
          ? event.target.closest("[data-gb-task-page]")
          : null;
        if (!target) return;
        event.preventDefault();
        if (typeof window.loadTaskList === "function") {
          window.loadTaskList(target.getAttribute("data-gb-task-page"), { resetOffset: false });
        }
      });
    }
  }

  bindControls();

  window.GBTasksFilterState = {
    buildUrl: buildUrl,
  };
})(window, document);
