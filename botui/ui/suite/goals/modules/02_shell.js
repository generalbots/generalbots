
(function (app) {
  "use strict";


  const { state } = app;

  const loadObjectives = (...args) => app.loadObjectives(...args);
  const selectObjective = (...args) => app.selectObjective(...args);
  const loadGoalRuns = (...args) => app.loadGoalRuns(...args);
  const startRunsPolling = (...args) => app.startRunsPolling(...args);
  const stopRunsPolling = (...args) => app.stopRunsPolling(...args);
  const loadTemplates = (...args) => app.loadTemplates(...args);

  function init() {
    loadObjectives();
    bindEvents();
    gbLog.debug("Goals module initialized");
  }

  function bindEvents() {
    document.querySelectorAll(".view-btn").forEach((btn) => {
      btn.addEventListener("click", function () {
        const view = this.dataset.view;
        if (view) {
          switchGoalsView(view);
        }
      });
    });

    document.addEventListener("click", (e) => {
      const card = e.target.closest(".objective-card");
      if (card) {
        const objectiveId = card.dataset.id;
        if (objectiveId) {
          selectObjective(objectiveId);
        }
      }
    });
  }


  function switchGoalsView(view) {
    state.currentView = view;

    document.querySelectorAll(".goals-app .view-btn").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.view === view);
    });

    document.querySelectorAll(".goals-app .view-container").forEach((panel) => {
      panel.classList.toggle("active", panel.id === `${view}-view`);
    });

    if (typeof htmx !== "undefined") {
      const viewContainer = document.getElementById("goals-content");
      if (viewContainer) {
        htmx.ajax("GET", `/api/ui/goals/${view}`, { target: viewContainer });
      }
    }

    if (view === "runs") {
      loadGoalRuns();
      startRunsPolling();
    } else {
      stopRunsPolling();
    }

    // #3253 — the gallery is rendered client-side from the JSON API.
    if (view === "templates") {
      loadTemplates();
    }
  }


  function toggleGoalsPanel() {
    const panel = document.getElementById("details-panel");
    if (panel) {
      panel.classList.toggle("collapsed");
    }
  }

  function openGoalsPanel() {
    const panel = document.getElementById("details-panel");
    if (panel) {
      panel.classList.remove("collapsed");
    }
  }

  function closeGoalsPanel() {
    const panel = document.getElementById("details-panel");
    if (panel) {
      panel.classList.add("collapsed");
    }
  }

  Object.assign(app, {
    init,
    bindEvents,
    switchGoalsView,
    toggleGoalsPanel,
    openGoalsPanel,
    closeGoalsPanel,
  });
})(window.__gbGoals = window.__gbGoals || {});
