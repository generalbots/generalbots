(function (app) {
  "use strict";

  const { state, t, escapeHtml, formatDate, humanizeText, openGoalsPanel } = app;

  // #3251 — the request carries the header filters (level, period, status); the
  // search stays client-side.
  // #4049 — one monotonic sequence owns the whole read, so a response that is
  // no longer the newest selection cannot touch state, surfaces or messages.
  let objectiveLoads = 0;
  let hydrateSeq = 0;
  async function loadObjectives() {
    const sequence = ++objectiveLoads;
    try {
      const url = typeof app.objectivesQuery === "function"
        ? app.objectivesQuery()
        : "/api/goals/objectives";
      const response = await fetch(url);
      if (sequence !== objectiveLoads) return;
      if (!response.ok) {
        renderObjectivesLoadFailed();
        return;
      }
      const payload = await response.json();
      if (sequence !== objectiveLoads) return;
      // #3373 — a 200 with an error body is not an empty objective list.
      const rows = Array.isArray(payload)
        ? payload
        : (payload && Array.isArray(payload.objectives) ? payload.objectives : null);
      if (!rows) {
        renderObjectivesLoadFailed();
        return;
      }
      commitObjectives(rows);
    } catch (e) {
      if (sequence !== objectiveLoads) return;
      renderObjectivesLoadFailed();
      console.error("Failed to load objectives:", e);
    }
  }
  // The newest payload alone writes state and resets a stale selection.
  function commitObjectives(rows) {
    state.objectives = rows;
    state.objectivesLoaded = true;
    const selected = state.selectedObjective;
    const kept = selected && rows.filter(function (objective) {
      return objective && objective.id === selected.id;
    })[0];
    if (kept) state.selectedObjective = kept;
    else if (selected) resetSelection();
    document.dispatchEvent(new CustomEvent("goals:objectives-loaded"));
    const appEl = document.querySelector(".goals-app");
    if (appEl) appEl.classList.toggle("has-objectives", rows.length > 0);
    renderObjectives();
    if (typeof app.renderListTable === "function") app.renderListTable();
    if (typeof app.renderDashboardCards === "function") app.renderDashboardCards();
  }
  function resetSelection() {
    hydrateSeq += 1;
    state.selectedObjective = null;
    const details = document.getElementById("objective-details");
    if (details) {
      details.innerHTML = `<p class="empty-message">${escapeHtml(t("goals-select-objective", "Select an objective first."))}</p>`;
    }
    if (typeof app.closeGoalsPanel === "function") app.closeGoalsPanel();
    document.dispatchEvent(new CustomEvent("goals:selection-changed", { detail: { id: "", source: "reset" } }));
  }
  // A failed read says so in all three surfaces, with one retry.
  function renderObjectivesLoadFailed() {
    const text = t("goals-objectives-load-failed", "Objectives could not be loaded.");
    // A current failure owns every surface: no old row or detail stays behind.
    state.objectives = [];
    state.objectivesLoaded = true;
    document.dispatchEvent(new CustomEvent("goals:objectives-settled"));
    if (state.selectedObjective) resetSelection();
    const retry = '<button class="btn-secondary btn-sm" type="button" data-goals-load-retry>' +
      escapeHtml(t("action-retry", "Retry")) + "</button>";
    const markup = `<p class="empty-message">${escapeHtml(text)} ${retry}</p>`;
    const sidebar = document.getElementById("objectives-list");
    if (sidebar) sidebar.innerHTML = markup;
    const grid = document.querySelector(".goals-app .objectives-grid");
    if (grid) grid.innerHTML = markup;
    const body = document.getElementById("objectives-table-body");
    if (body) body.innerHTML = markup;
    if (typeof app.announce === "function") app.announce(text);
  }
  function progressPercent(objective) {
    const value = Number(objective && objective.progress);
    if (!Number.isFinite(value)) return 0;
    // The API answers 0–1; older rows occasionally carry 0–100.
    const percent = value <= 1 ? value * 100 : value;
    return Math.max(0, Math.min(100, Math.round(percent)));
  }
  function visibleObjectives() {
    const query = String(state.search || "").trim();
    if (!query) return state.objectives;
    return state.objectives.filter(function (objective) {
      return typeof app.matches === "function" ? app.matches(objective, query) : true;
    });
  }
  function renderObjectives() {
    const container = document.getElementById("objectives-list");
    if (!container) return;
    const objectives = visibleObjectives();

    if (objectives.length === 0) {
      // A list with no items would be announced as an empty list.
      container.removeAttribute("role");
      const searching = !!String(state.search || "").trim();
      const level = typeof app.normalizeLevel === "function"
        ? app.normalizeLevel(state.filters && state.filters.level)
        : "";
      // #3251 — a filtered level explains itself ("No company objectives yet")
      // instead of claiming the workspace has no objectives.
      const title = typeof app.objectivesEmptyMessage === "function"
        ? app.objectivesEmptyMessage()
        : (searching ? t("goals-search-empty", "No objective matches that search.")
          : t("goals-no-objectives", "No objectives yet"));
      const hint = searching
        ? ""
        : level
          ? t("goals-level-empty-hint", "Clear the level filter or create an objective at this level.")
          : t("goals-no-objectives-hint", "Create your first objective to start tracking goals");
      const action = searching
        ? ""
        : `<button class="btn-primary" type="button" onclick="showCreateObjectiveModal()">${escapeHtml(t("goals-create-objective", "Create Objective"))}</button>`;
      container.innerHTML = `
        <div class="empty-state visible">
          <span class="empty-icon" aria-hidden="true">${window.GBIcons ? window.GBIcons.html("target", 32) : ""}</span>
          <h3>${escapeHtml(title)}</h3>
          <p>${escapeHtml(hint)}</p>
          ${action}
        </div>
      `;
      return;
    }

    container.setAttribute("role", "list");
    container.innerHTML = objectives
      .map(function (objective, index) {
        return objectiveCardHtml(objective, index);
      })
      .join("");
  }
  // One card markup shared by the sidebar list and the dashboard grid, so a
  // status rendered in one is rendered in the other (#3227).
  function objectiveCardHtml(objective, index) {
    const selected = state.selectedObjective && state.selectedObjective.id === objective.id;
    const percent = progressPercent(objective);
    const owner = humanizeText(objective.owner_name) || t("goals-unassigned", "Unassigned");
    const level = typeof app.levelLabel === "function" ? app.levelLabel(objective.level) : "";
    const label = [objective.title, level, humanizeText(objective.status), percent + "%"]
      .filter(Boolean).join(", ");
    const autopilot = typeof app.renderObjectiveSummary === "function"
      ? app.renderObjectiveSummary(objective.id)
      : "";
    return `
      <div class="objective-card ${selected ? "selected" : ""}"
           data-id="${escapeHtml(objective.id)}"
           role="listitem"
           tabindex="${index === 0 ? "0" : "-1"}"
           aria-label="${escapeHtml(label)}"
           ${selected ? 'aria-current="true"' : ""}>
        <div class="objective-header">
          <h3>${escapeHtml(objective.title)}</h3>
          <span class="status-badge ${escapeHtml(objective.status)}">${escapeHtml(humanizeText(objective.status))}</span>
        </div>
        <div class="objective-progress">
          <div class="progress-bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${percent}">
            <div class="progress-fill" style="width: ${percent}%"></div>
          </div>
          <span class="progress-text">${percent}%</span>
        </div>
        <div class="objective-meta">
          <span class="owner">${escapeHtml(owner)}</span>
          ${level ? `<span class="objective-level" data-level="${escapeHtml(objective.level)}">${escapeHtml(level)}</span>` : ""}
          <span class="due-date">${formatDate(objective.period_end || objective.end_date)}</span>
        </div>
        ${autopilot}
      </div>
    `;
  }
  function selectObjective(objectiveId, options) {
    const objective = state.objectives.find((o) => o.id === objectiveId);
    if (!objective) return null;
    state.selectedObjective = objective;
    renderObjectives();
    renderObjectiveDetails(objective);
    openGoalsPanel();
    document.dispatchEvent(new CustomEvent("goals:selection-changed", {
      detail: { id: String(objectiveId), source: options && options.source ? options.source : "user" },
    }));
    // The list payload carries no key results; load them for the panel and for
    // the `P` shortcut.
    const hydration = hydrateKeyResults(objective);
    // #3219 — the shared Related panel mounts on the selected objective.
    document.dispatchEvent(new CustomEvent("goal:opened", {
      detail: { id: objectiveId },
    }));
    return hydration;
  }
  async function hydrateKeyResults(objective) {
    if (!objective || !objective.id) return;
    const sequence = ++hydrateSeq;
    try {
      const [response, gradeResponse] = await Promise.all([
        fetch(`/api/goals/objectives/${encodeURIComponent(objective.id)}/key-results`),
        fetch(`/api/goals/objectives/${encodeURIComponent(objective.id)}/grade`),
      ]);
      if (sequence !== hydrateSeq || !response.ok) return;
      const rows = await response.json();
      let grade = null;
      if (gradeResponse && gradeResponse.ok) {
        try { grade = await gradeResponse.json(); } catch (error) { grade = null; }
      }
      if (sequence !== hydrateSeq) return;
      const keyResults = Array.isArray(rows) ? rows : (rows.key_results || []);
      const scoresById = {};
      if (grade && Array.isArray(grade.key_results)) {
        grade.key_results.forEach(function (entry) {
          if (entry && entry.key_result_id) scoresById[String(entry.key_result_id)] = entry;
        });
      }
      objective.key_results = keyResults.map(function (kr) {
        const score = scoresById[String(kr.id)];
        if (!score) return kr;
        return Object.assign({}, kr, {
          score: score.score,
          contribution: score.contribution,
          weight: score.weight != null ? score.weight : kr.weight,
          scoring_type: score.scoring_type || kr.scoring_type,
        });
      });
      if (grade && typeof grade.score === "number" && Number.isFinite(grade.score)) {
        objective.score = grade.score;
        objective.progress = grade.score * 100;
        if (grade.score_source) objective.score_source = grade.score_source;
      }
      if (!state.selectedObjective || state.selectedObjective.id !== objective.id) return;
      // #3227 — fetch the objective's runs first, then pair them with the key
      // results, so the first paint already shows the real autopilot state.
      if (typeof app.loadRunsFor === "function") {
        await app.loadRunsFor(objective.id);
      }
      // #4049 — another card may have been opened while the runs were read.
      if (sequence !== hydrateSeq || state.selectedObjective !== objective) return;
      if (typeof app.bindForObjective === "function") app.bindForObjective(objective);
      const list = document.getElementById("key-results-list");
      if (list) list.innerHTML = renderKeyResults(objective.key_results);
      paintObjectiveProgress(objective);
      renderObjectives();
      if (typeof app.renderListTable === "function") app.renderListTable();
      if (typeof app.renderDashboardCards === "function") app.renderDashboardCards();
      if (typeof app.paintAutopilot === "function") app.paintAutopilot();
      document.dispatchEvent(new CustomEvent("goals:key-results-loaded", {
        detail: { objectiveId: String(objective.id), keyResults: objective.key_results },
      }));
    } catch (e) {
      if (sequence !== hydrateSeq) return;
      console.error("Failed to load key results:", e);
    }
  }
  function paintObjectiveProgress(objective) {
    const percent = progressPercent(objective);
    document.querySelectorAll("[data-objective-progress-bar]").forEach(function (bar) {
      bar.setAttribute("aria-valuenow", String(percent));
      bar.setAttribute("aria-valuetext", percent + "%");
    });
    document.querySelectorAll("[data-objective-progress-fill]").forEach(function (fill) {
      fill.style.width = percent + "%";
    });
    document.querySelectorAll("[data-objective-progress-text]").forEach(function (label) {
      label.textContent = percent + "%";
    });
  }
  function renderObjectiveDetails(objective) {
    const container = document.getElementById("objective-details");
    if (!container) return;

    const percent = progressPercent(objective);
    container.innerHTML = `
      <div class="detail-header">
        <h2>${escapeHtml(objective.title)}</h2>
        <div class="detail-actions">
          <button class="btn-icon" type="button" onclick="editObjective('${escapeHtml(objective.id)}')" title="${escapeHtml(t("goals-edit-objective", "Edit"))}" aria-label="${escapeHtml(t("goals-edit-objective", "Edit objective"))}">
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9"></path><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"></path></svg>
          </button>
          <button class="btn-icon" type="button" onclick="deleteObjective('${escapeHtml(objective.id)}')" title="${escapeHtml(t("goals-delete-objective", "Delete"))}" aria-label="${escapeHtml(t("goals-delete-objective", "Delete objective"))}">
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="3 6 5 6 21 6"></polyline><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"></path><path d="M10 11v6"></path><path d="M14 11v6"></path><path d="M9 6V4a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2"></path></svg>
          </button>
        </div>
      </div>
      <div class="detail-body">
        <div class="detail-section">
          <label>${escapeHtml(t("goals-status-label", "Status"))}</label>
          <span class="status-badge ${escapeHtml(objective.status)}">${escapeHtml(humanizeText(objective.status))}</span>
        </div>
        <div class="detail-section">
          <label>${escapeHtml(t("goals-level-label", "Level"))}</label>
          <p>
            <span class="objective-level" data-level="${escapeHtml(objective.level || "individual")}">${escapeHtml(typeof app.levelLabel === "function" ? app.levelLabel(objective.level) : "")}</span>
            <span class="detail-hint">${escapeHtml(typeof app.levelHelp === "function" ? app.levelHelp(objective.level) : "")}</span>
          </p>
        </div>
        ${objective.department_id || objective.team_id ? `
        <div class="detail-section" data-objective-units>
          <label>${escapeHtml(t("goals-level-units-label", "Units"))}</label>
          <p class="detail-units">${[
            objective.department_id ? `${escapeHtml(t("goals-level-field-department", "Department"))}: <code>${escapeHtml(objective.department_id)}</code>` : "",
            objective.team_id ? `${escapeHtml(t("goals-level-field-team", "Team"))}: <code>${escapeHtml(objective.team_id)}</code>` : "",
          ].filter(Boolean).join(" \u00b7 ")}</p>
        </div>` : ""}
        <div class="detail-section">
          <label>${escapeHtml(t("goals-progress-label", "Progress"))}</label>
          <div class="progress-bar large" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${percent}" aria-valuetext="${percent}%" data-objective-progress-bar>
            <div class="progress-fill" style="width: ${percent}%" data-objective-progress-fill></div>
          </div>
          <span data-objective-progress-text>${percent}%</span>
        </div>
        <div class="detail-section">
          <label>${escapeHtml(t("goals-description-label", "Description"))}</label>
          <p>${escapeHtml(humanizeText(objective.description) || t("goals-no-description", "No description"))}</p>
        </div>
        <div class="detail-section">
          <label>${escapeHtml(t("goals-owner-label", "Owner"))}</label>
          <p>${escapeHtml(humanizeText(objective.owner_name) || t("goals-unassigned", "Unassigned"))}</p>
        </div>
        <div class="detail-section" data-objective-autopilot="${escapeHtml(objective.id)}">
          <label>${escapeHtml(t("goals-autopilot-label", "Autopilot"))}</label>
          ${typeof app.renderObjectiveSummary === "function" ? app.renderObjectiveSummary(objective.id) : ""}
        </div>
        <div class="detail-section">
          <label>${escapeHtml(t("goals-timeline-label", "Timeline"))}</label>
          <p>${formatDate(objective.period_start || objective.start_date)} - ${formatDate(objective.period_end || objective.end_date)}</p>
        </div>
        <div class="detail-section">
          <label>${escapeHtml(t("goals-key-results-label", "Key Results"))}</label>
          <div id="key-results-list" role="list" aria-label="${escapeHtml(t("goals-key-results-label", "Key Results"))}">
            ${renderKeyResults(objective.key_results || [])}
          </div>
          <button class="btn-secondary btn-sm" type="button" onclick="addKeyResult('${escapeHtml(objective.id)}')">
            + ${escapeHtml(t("goals-add-key-result", "Add Key Result"))}
          </button>
        </div>
      </div>
    `;
  }
  // Normalized 0-100 score pair feeds this width expression.
  function keyResultBarStyle(kr) {
    return `style="width: ${((kr.current_value || 0) / (kr.target_value || 100)) * 100}%"`;
  }
  function renderKeyResults(keyResults) {
    if (!keyResults || keyResults.length === 0) {
      return `<p class="empty-message">${escapeHtml(t("goals-no-key-results", "No key results defined"))}</p>`;
    }
    // #3227 — `hydrateKeyResults` binds the runs before this render and
    // `ingestRuns` rebinds on every poll; rendering never rebinds, so a paint
    // cannot wipe a state that is already known.
    return keyResults
      .map(
        (kr) => {
          const scorePercent = typeof app.keyResultScorePercent === "function"
            ? app.keyResultScorePercent(kr) : null;
          const measured = scorePercent !== null;
          const barPercent = measured ? scorePercent : 0;
          const scoreText = measured
            ? escapeHtml(app.keyResultScoreText(kr))
            : escapeHtml(t("goals-kr-not-measured", "Not measured"));
          const contribution = typeof app.keyResultContributionPercent === "function"
            ? app.keyResultContributionPercent(kr) : null;
          const mode = typeof app.scoringTypeLabel === "function"
            ? app.scoringTypeLabel(kr.scoring_type) : "";
          return `
      <div class="key-result-item" role="listitem" data-kr-id="${escapeHtml(kr.id)}" aria-selected="false" tabindex="0">
        <div class="kr-header">
          <span class="kr-title">${escapeHtml(humanizeText(kr.title))}</span>
          <span class="kr-progress">${escapeHtml(humanizeText(kr.current_value) || "0")} / ${escapeHtml(humanizeText(kr.target_value) || "100")}${kr.unit ? " " + escapeHtml(kr.unit) : ""}</span>
          <span class="kr-score${measured ? "" : " is-missing"}">${escapeHtml(t("goals-kr-score", "Score"))}: ${scoreText}</span>
        </div>
        <div class="kr-facts-inline">
          <span>${escapeHtml(t("goals-review-baseline", "Baseline"))}: ${escapeHtml(humanizeText(kr.start_value) || "0")}</span>
          <span>${escapeHtml(t("goals-review-target", "Target"))}: ${escapeHtml(humanizeText(kr.target_value) || "100")}${kr.unit ? " " + escapeHtml(kr.unit) : ""}</span>
          <span>${escapeHtml(t("goals-kr-weight", "Weight"))}: ${escapeHtml(humanizeText(kr.weight) || "1")}</span>
          ${contribution === null ? "" : `<span class="kr-contribution">${escapeHtml(t("goals-kr-contribution", "Contribution"))}: ${escapeHtml(app.formatPercentValue(contribution))}%</span>`}
          <span class="kr-mode">${escapeHtml(t("goals-kr-mode", "Mode"))}: ${escapeHtml(mode)}</span>
          <span>${escapeHtml(t("goals-kr-due", "Due"))}: ${kr.due_date ? escapeHtml(app.formatDate(kr.due_date)) : "—"}</span>
        </div>
        ${typeof app.renderKrAutopilot === "function" ? app.renderKrAutopilot(kr) : ""}
        <div class="progress-bar small" role="progressbar" aria-label="${escapeHtml(t("goals-kr-score", "Score"))}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${barPercent}" aria-valuetext="${scoreText}">
          <div class="progress-fill" ${keyResultBarStyle({ current_value: barPercent, target_value: 100 })}></div>
        </div>
        <div class="kr-actions">
          <button class="kr-edit" type="button" data-kr-edit="${escapeHtml(kr.id)}" aria-label="${escapeHtml(t("goals-edit-key-result", "Edit key result"))}">
            ${escapeHtml(t("goals-key-result-edit", "Edit"))}
          </button>
          <button class="kr-commitment" type="button" data-commitment-open="${escapeHtml(kr.id)}" aria-label="${escapeHtml(t("goals-commitment-open", "Commitment"))}">
            ${escapeHtml(t("goals-commitment-open", "Commitment"))}
          </button>
          <button class="kr-check-in" type="button" onclick="checkIn('${escapeHtml(kr.id)}')" aria-label="${escapeHtml(t("goals-check-in-label", "Check in"))}">
            ${escapeHtml(t("goals-check-in-label", "Check in"))}
          </button>
          <!-- #3375 — the bound task, last run, evidence and proposal of this
               key result, with the audited apply/reverse actions. -->
          <button class="kr-outcome" type="button" onclick="window.openAutotaskOutcome && window.openAutotaskOutcome('${escapeHtml(kr.id)}')" aria-label="${escapeHtml(t("goals-outcome-open", "AutoTask outcome"))}">
            ${escapeHtml(t("goals-outcome-open", "Outcome"))}
          </button>
          <button class="kr-suggest" type="button" onclick="window.GBGoalsKeyResultPanel && window.GBGoalsKeyResultPanel.chat('${escapeHtml(kr.id)}')" aria-label="${escapeHtml(t("goals-kr-suggest", "Suggest one next action"))}">
            ${escapeHtml(t("goals-kr-suggest", "Suggest one next action"))}
          </button>
          <button class="kr-milestones" type="button" data-kr-milestone-link="${escapeHtml(kr.id)}">${escapeHtml(t("goals-milestone-link-action", "Link milestone"))}</button>
        </div>
      </div>
    `;
        },
      )
      .join("");
  }
  Object.assign(app, {
    loadObjectives,
    renderObjectives,
    renderObjectivesLoadFailed,
    objectiveCardHtml,
    progressPercent,
    visibleObjectives,
    selectObjective,
    hydrateKeyResults,
    renderObjectiveDetails,
    renderKeyResults,
  });
  // #3254 — the list view's row action opens the same panel as a card click.
  document.addEventListener("click", function (event) {
    const trigger = event.target.closest && event.target.closest("[data-goal-open]");
    if (trigger) selectObjective(trigger.getAttribute("data-goal-open"));
  });
  // #4049 — Retry re-reads with the filters on screen now, so period, level,
  // status and owner stay together as the same query the failed read used.
  document.addEventListener("click", function (event) {
    const retry = event.target.closest && event.target.closest("[data-goals-load-retry]");
    if (retry) { retry.disabled = true; loadObjectives(); }
  });
  function refreshSelected() {
    if (state.selectedObjective) hydrateKeyResults(state.selectedObjective);
  }
  // The fragments dispatch these on `document.body` (non-bubbling), so listen
  // on the body itself.
  if (document.body) {
    document.body.addEventListener("objectiveCreated", refreshSelected);
    document.body.addEventListener("objectiveUpdated", refreshSelected);
  }
})(window.__gbGoals = window.__gbGoals || {});