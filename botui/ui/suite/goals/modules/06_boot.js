
(function (app) {
  "use strict";

  const {
    init,
    switchGoalsView,
    toggleGoalsPanel,
    openGoalsPanel,
    closeGoalsPanel,
    selectObjective,
    showCreateObjectiveModal,
    closeCreateObjectiveModal,
    createObjective,
    editObjective,
    updateObjective,
    deleteObjective,
    addKeyResult,
    loadGoalRuns,
    pauseGoalRun,
    resumeGoalRun,
    stopGoalRun,
    clearGoalRunFilter,
  } = app;


  window.switchGoalsView = switchGoalsView;
  window.toggleGoalsPanel = toggleGoalsPanel;
  window.openGoalsPanel = openGoalsPanel;
  window.closeGoalsPanel = closeGoalsPanel;
  window.selectObjective = selectObjective;
  window.showCreateObjectiveModal = showCreateObjectiveModal;
  window.closeCreateObjectiveModal = closeCreateObjectiveModal;
  window.closeModal = closeCreateObjectiveModal;
  window.createObjective = createObjective;
  window.editObjective = editObjective;
  window.updateObjective = updateObjective;
  window.deleteObjective = deleteObjective;
  window.addKeyResult = addKeyResult;
  window.loadGoalRuns = loadGoalRuns;
  window.pauseGoalRun = pauseGoalRun;
  window.resumeGoalRun = resumeGoalRun;
  window.stopGoalRun = stopGoalRun;
  window.clearGoalRunFilter = clearGoalRunFilter;
  window.loadGoalsStats = loadGoalsStats;
  if (app && typeof app === "object") app.loadGoalsStats = loadGoalsStats;

  function goalsT(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function statsStatus(message, retry) {
    var region = document.getElementById("goals-stats-status");
    if (!region) return;
    region.textContent = message || "";
    if (!retry) return;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "goals-alerts-btn";
    button.textContent = goalsT("action-retry", "Retry");
    button.addEventListener("click", loadGoalsStats);
    region.appendChild(document.createTextNode(" "));
    region.appendChild(button);
  }

  function resetGoalsStats() {
    ["total-objectives", "total-krs", "avg-progress", "at-risk-count"].forEach(function (id) {
      var node = document.getElementById(id);
      if (node) node.textContent = "--";
    });
  }

  function usable(value) {
    return typeof value === "number" && isFinite(value);
  }

  // #4219 — one sequence owns dashboard reads, so a slow response from an
  // older filter selection can never overwrite the newest tiles.
  var statsLoads = 0;

  function loadGoalsStats() {
    var sequence = ++statsLoads;
    resetGoalsStats();
    statsStatus("", false);
    var url = typeof app.dashboardQuery === "function"
      ? app.dashboardQuery()
      : "/api/goals/dashboard";
    // #4219 — the visible period badge must name the selected scope, including
    // All periods, instead of keeping the quarter rendered at boot.
    var periodSelect = document.getElementById("period-select");
    var periodBadge = document.getElementById("current-period");
    if (periodSelect && periodBadge) {
      var selectedPeriod = periodSelect.options[periodSelect.selectedIndex];
      periodBadge.textContent = selectedPeriod
        ? selectedPeriod.textContent.trim()
        : periodSelect.value;
    }
    fetch(url)
      .then(function (r) {
        if (!r.ok) throw new Error("HTTP " + r.status);
        return r.json();
      })
      .then(function (data) {
        if (sequence !== statsLoads) return;
        // #3362 — an error body is not a metric. Only render a complete,
        // numeric dashboard; anything else goes to the status region.
        if (!data || typeof data !== "object" || data.error ||
            !usable(data.total_objectives) || !usable(data.total_key_results) ||
            !usable(data.average_progress) || !usable(data.at_risk_objectives)) {
          throw new Error("invalid dashboard payload");
        }
        var totalObj = document.getElementById("total-objectives");
        var totalKrs = document.getElementById("total-krs");
        var avg = document.getElementById("avg-progress");
        var atRisk = document.getElementById("at-risk-count");
        if (totalObj) totalObj.textContent = String(data.total_objectives);
        if (totalKrs) totalKrs.textContent = String(data.total_key_results);
        if (avg) avg.textContent = Math.round(data.average_progress) + "%";
        if (atRisk) atRisk.textContent = String(data.at_risk_objectives);
        if (typeof updateProgressRing === "function") {
          updateProgressRing(Math.round(data.average_progress));
        }
        statsStatus("", false);
      })
      .catch(function (err) {
        if (sequence !== statsLoads) return;
        console.error("goals stats load failed", err);
        resetGoalsStats();
        statsStatus(goalsT("goals-stats-error", "Could not load the goal metrics."), true);
      });
  }

  function initPeriodSelector() {
    var select = document.getElementById("period-select");
    var now = new Date();
    var year = now.getFullYear();
    var quarter = Math.floor(now.getMonth() / 3) + 1;
    var badge = document.getElementById("current-period");
    if (badge) { badge.textContent = "Q" + quarter + " " + year; }
    if (!select) { return; }
    var periods = [
      ["q1", "Q1"], ["q2", "Q2"], ["q3", "Q3"], ["q4", "Q4"],
      ["h1", "H1 (Half Year)"], ["h2", "H2 (Half Year)"], ["annual", "Annual"],
    ];
    select.innerHTML = periods.map(function (period) {
      var selected = period[0] === "q" + quarter ? " selected" : "";
      return '<option value="' + period[0] + "-" + year + '"' + selected + ">" +
        period[1] + " " + year + "</option>";
    }).join("");
  }
  window.initGoalsPeriod = initPeriodSelector;
  initPeriodSelector();

  document.body.addEventListener("objectiveCreated", function () { loadGoalsStats(); });
  document.body.addEventListener("objectiveUpdated", function () { loadGoalsStats(); });
  document.body.addEventListener("objectiveDeleted", function () { loadGoalsStats(); });


  if (document.readyState === "loading") {
    (function(){ var __cb = init; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
  } else {
    init();
  }
  loadGoalsStats();
})(window.__gbGoals = window.__gbGoals || {});
