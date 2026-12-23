// #4271 — dashboard/table objective views split from 03_objectives.js so the
// list and card renderers stay under the file-size limit while sharing the
// same objective and progress helpers.
(function (app) {
  "use strict";

  const { state, t, escapeHtml, humanizeText } = app;

  function renderDashboardCards() {
    const grid = document.querySelector(".goals-app .objectives-grid");
    if (!grid || state.objectivesFailed) return;
    grid.removeAttribute("hx-get");
    grid.removeAttribute("hx-trigger");
    const objectives = typeof app.visibleObjectives === "function"
      ? app.visibleObjectives() : state.objectives;
    const filters = state.filters || {};
    const filtered = state.search || [filters.level, filters.period, filters.status, filters.owner]
      .some(value => value && value !== "all");
    grid.classList.toggle("is-empty", state.objectivesLoaded && !filtered && objectives.length === 0);
    if (objectives.length === 0) {
      grid.innerHTML = `<p class="empty-message">${escapeHtml(
        typeof app.objectivesEmptyMessage === "function"
          ? app.objectivesEmptyMessage()
          : t("goals-no-objectives", "No objectives yet"),
      )}</p>`;
      return;
    }
    grid.innerHTML = objectives.map(app.objectiveCardHtml).join("");
  }

  // #3254 — the list view used to receive raw JSON from the API. It renders
  // here as a real table (role=table/row/cell) from the same objectives.
  function renderListTable() {
    const body = document.getElementById("objectives-table-body");
    if (!body || state.objectivesFailed) return;
    const objectives = typeof app.visibleObjectives === "function"
      ? app.visibleObjectives() : state.objectives;
    if (objectives.length === 0) {
      body.removeAttribute("role");
      body.innerHTML = `<p class="empty-message">${escapeHtml(
        typeof app.objectivesEmptyMessage === "function"
          ? app.objectivesEmptyMessage()
          : t("goals-no-objectives", "No objectives yet"),
      )}</p>`;
      return;
    }
    body.setAttribute("role", "rowgroup");
    body.innerHTML = objectives
      .map(function (objective) {
        const percent = app.progressPercent(objective);
        const owner = humanizeText(objective.owner_name) || t("goals-unassigned", "Unassigned");
        const id = escapeHtml(objective.id);
        return `
        <div class="table-row" role="row" data-id="${id}">
          <div class="col-objective" role="cell">${escapeHtml(objective.title)}</div>
          <div class="col-owner" role="cell">${escapeHtml(owner)}</div>
          <div class="col-progress" role="cell">
            <div class="progress-bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${percent}">
              <div class="progress-fill" style="width: ${percent}%"></div>
            </div>
            <span class="progress-text">${percent}%</span>
          </div>
          <div class="col-status" role="cell">${escapeHtml(humanizeText(objective.status))}</div>
          <div class="col-krs" role="cell">${typeof app.renderObjectiveSummary === "function" ? app.renderObjectiveSummary(objective.id) : "\u2014"}</div>
          <div class="col-actions row-actions" role="cell">
            <button type="button" data-goal-open="${id}" aria-label="${escapeHtml(t("goals-open-objective", "Open objective"))}">…</button>
          </div>
        </div>
      `;
      })
      .join("");
  }

  Object.assign(app, { renderDashboardCards, renderListTable });
})(window.__gbGoals = window.__gbGoals || {});
