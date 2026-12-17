
(function (app) {
  "use strict";


  const { state, t } = app;

  const loadObjectives = (...args) => app.loadObjectives(...args);
  const selectObjective = (...args) => app.selectObjective(...args);
  const loadGoalRuns = (...args) => app.loadGoalRuns(...args);
  const startRunsPolling = (...args) => app.startRunsPolling(...args);
  const stopRunsPolling = (...args) => app.stopRunsPolling(...args);
  const loadTemplates = (...args) => app.loadTemplates(...args);

  let searchTimer = null;

  function init() {
    // #3227 — once the list is known, one pass over the runs fills the
    // per-objective autopilot summaries on the cards.
    Promise.resolve(loadObjectives()).then(function () {
      if (typeof app.primeAutopilot === "function") app.primeAutopilot();
    });
    bindEvents();
    bindSearch();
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
      const tile = e.target.closest && e.target.closest("[data-goal-drill-status]");
      if (tile) {
        drillToObjectives(tile.getAttribute("data-goal-drill-status"));
        return;
      }
      const card = e.target.closest(".objective-card");
      if (card) {
        const objectiveId = card.dataset.id;
        if (objectiveId) {
          selectObjective(objectiveId);
        }
      }
    });

    document.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" && e.key !== " ") return;
      const tile = e.target.closest && e.target.closest("[data-goal-drill-status]");
      if (!tile) return;
      e.preventDefault();
      drillToObjectives(tile.getAttribute("data-goal-drill-status"));
    });

    // #3254 — the grid is swapped by HTMX; keep the active search and the
    // keyboard list contract applied to the new cards.
    document.body.addEventListener("htmx:afterSettle", (event) => {
      const target = event.target;
      if (!target || !target.classList) return;
      if (target.classList.contains("objectives-grid")) {
        filterGrid(state.search);
      }
      if (target.classList.contains("objectives-grid") || target.id === "objectives-list") {
        if (typeof app.ensureRoving === "function") app.ensureRoving(target);
      }
    });
  }

  // #3254 — `/` focuses this field; typing filters the sidebar list, the
  // dashboard grid and the list table without another round trip.
  function bindSearch() {
    const input = document.getElementById("goals-search");
    if (!input) return;
    input.addEventListener("input", function () {
      applySearch(input.value);
    });
  }

  function applySearch(rawValue) {
    state.search = String(rawValue || "").trim();
    filterGrid(state.search);
    if (typeof app.renderObjectives === "function") app.renderObjectives();
    if (typeof app.renderDashboardCards === "function") app.renderDashboardCards();
    if (typeof app.renderListTable === "function") app.renderListTable();
    if (searchTimer) window.clearTimeout(searchTimer);
    searchTimer = window.setTimeout(function () {
      if (typeof app.announce === "function") {
        app.announce(t("goals-search-results", "Objective list updated."));
      }
    }, 300);
  }

  function matches(objective, query) {
    if (!query) return true;
    const haystack = [
      objective.title,
      objective.owner_name,
      objective.status,
      objective.period,
      // #3251 — search by level ("company", "team") and by unit id.
      typeof app.levelLabel === "function" ? app.levelLabel(objective.level) : "",
      objective.level,
      objective.department_id,
      objective.team_id,
    ].join(" ").toLowerCase();
    return haystack.indexOf(query.toLowerCase()) !== -1;
  }

  // The dashboard grid is server-rendered HTML, so the filter hides cards
  // instead of re-rendering them.
  function filterGrid(query) {
    document.querySelectorAll(".goals-app .objectives-grid .objective-card").forEach(function (card) {
      const text = card.textContent.toLowerCase();
      card.hidden = !!query && text.indexOf(query.toLowerCase()) === -1;
    });
  }

  // #4219 — clicking a dashboard tile narrows the objective query to exactly
  // the records that tile counted, keeping period/level/owner in state.
  function drillToObjectives(status) {
    const wanted = String(status == null ? "" : status).trim() || "all";
    state.filters.status = wanted;
    if (typeof app.loadObjectives === "function") app.loadObjectives();
    if (typeof app.switchGoalsView === "function") app.switchGoalsView("list");
  }

  function currentPeriod() {
    const select = document.getElementById("period-select");
    const value = (select && select.value) || "";
    // #3251 — "all" is a filter, never a period: a write/export still needs the
    // canonical key of the period on screen.
    if (value && value !== "all") return value;
    return "q" + (Math.floor(new Date().getMonth() / 3) + 1) + "-" + new Date().getFullYear();
  }


  function switchGoalsView(view, options) {
    state.currentView = view;
    // #3227 — a filter belongs to the click that opened the Runs tab; a plain
    // tab switch drops it.
    if (!(options && options.keepFilter)) state.runFilter = null;

    document.querySelectorAll(".goals-app .view-btn").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.view === view);
    });

    document.querySelectorAll(".goals-app .view-container").forEach((panel) => {
      panel.classList.toggle("active", panel.id === `${view}-view`);
    });

    if (typeof app.syncViewTabs === "function") app.syncViewTabs();

    // #3328 — the business plan is a JSON view; it must not issue the generic
    // fragment GET (`/api/ui/goals/business-plan` does not exist).
    // #3374 — the weekly review renders from `GET /api/goals/review` itself;
    // there is no `/api/ui/goals/review` fragment.
    // #4294 — the growth plan reads its JSON draft and keeps plan/period/branch.
    if (typeof htmx !== "undefined" && view !== "business-plan" && view !== "review" && view !== "growth-plan") {
      const viewContainer = document.getElementById("goals-content");
      if (viewContainer) {
        htmx.ajax("GET", `/api/ui/goals/${view}`, { target: viewContainer });
      }
    }
    if (view === "business-plan" && typeof app.loadBusinessPlan === "function") {
      app.loadBusinessPlan();
    }
    if (view === "growth-plan" && typeof app.loadGrowthPlanDraft === "function") {
      app.loadGrowthPlanDraft();
    }

    if (view === "runs") {
      loadGoalRuns();
      startRunsPolling();
    } else {
      stopRunsPolling();
    }

    // #3254 — the list view renders from the objectives already in memory.
    if (view === "list" && typeof app.renderListTable === "function") {
      app.renderListTable();
    }

    // #3253 — the gallery is rendered client-side from the JSON API.
    if (view === "templates") {
      loadTemplates();
    }

    // #3374 — read the review on every entry; the filters live in
    // `state.review.filters`, so returning to the tab keeps them.
    if (view === "review" && typeof app.loadWeeklyReview === "function") {
      app.loadWeeklyReview();
    }

    // #3251 — the Tree tab renders `GET /api/goals/alignment/by-level` itself;
    // it used to receive the raw alignment JSON through `hx-get`.
    if (view === "tree" && typeof app.loadHierarchy === "function") {
      app.loadHierarchy();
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
    bindSearch,
    applySearch,
    matches,
    drillToObjectives,
    currentPeriod,
    switchGoalsView,
    toggleGoalsPanel,
    openGoalsPanel,
    closeGoalsPanel,
  });
})(window.__gbGoals = window.__gbGoals || {});
