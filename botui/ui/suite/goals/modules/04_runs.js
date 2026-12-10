
(function (app) {
  "use strict";

  const { state, t, escapeHtml, humanizeText, showNotification } = app;


  const RUNS_POLL_MS = 10000;
  let runsPollTimer = null;
  let runsRequestSeq = 0;

  function startRunsPolling() {
    stopRunsPolling();
    runsPollTimer = setInterval(loadGoalRuns, RUNS_POLL_MS);
  }

  function stopRunsPolling() {
    if (runsPollTimer) {
      clearInterval(runsPollTimer);
      runsPollTimer = null;
    }
  }

  async function loadGoalRuns() {
    const container = document.getElementById("goal-runs-list");
    if (!container) return;

    const seq = ++runsRequestSeq;
    try {
      const objectives = state.objectives.length
        ? state.objectives
        : await fetch("/api/goals/objectives")
            .then((r) => (r.ok ? r.json() : []))
            .then((d) => (Array.isArray(d) ? d : d.objectives || []));
      if (!state.objectives.length) state.objectives = objectives;

      const batches = await Promise.all(
        objectives.map((obj) =>
          fetch(`/api/goals/runs?objective_id=${encodeURIComponent(obj.id)}`)
            .then((r) => (r.ok ? r.json() : { runs: [] }))
            .then((d) => {
              const runs = Array.isArray(d) ? d : d.runs || [];
              return {
                id: obj.id,
                runs: runs.map((run) => ({ ...run, objective_title: obj.title })),
              };
            })
            .catch(() => ({ id: obj.id, runs: [] })),
        ),
      );
      if (seq !== runsRequestSeq) return;  
      // #3227 — cache per objective after the sequence check: the key results
      // are paired with these runs, so a badge never reads another run's state.
      batches.forEach((batch) => {
        if (typeof app.ingestRuns === "function") app.ingestRuns(batch.id, batch.runs);
      });
      const runs = batches
        .map((batch) => batch.runs)
        .flat()
        .sort((a, b) => {
          if (a.status === b.status) return b.checkpoints - a.checkpoints;
          const rank = { running: 0, paused: 1, completed: 2, stopped: 3, failed: 4 };
          return (rank[a.status] ?? 9) - (rank[b.status] ?? 9);
        });
      renderGoalRuns(runs);
      if (typeof app.paintAutopilot === "function") app.paintAutopilot();
    } catch (e) {
      console.error("Failed to load goal runs:", e);
      container.innerHTML = '<p class="empty-message">' +
        escapeHtml(t("goals-runs-load-failed", "Could not load goal runs.")) + "</p>";
    }
  }

  function renderGoalRuns(runs) {
    const container = document.getElementById("goal-runs-list");
    if (!container) return;

    // #3227 — a click on a key result badge opens this tab filtered to it.
    const filter = state.runFilter;
    if (filter && filter.keyResultId && typeof app.runMatchesKeyResult === "function") {
      runs = runs.filter((run) => app.runMatchesKeyResult(run, filter.keyResultId));
    }
    const filterHtml = renderRunFilter(filter);

    if (!runs.length) {
      container.innerHTML = filterHtml + '<p class="empty-message">' +
        escapeHtml(filter && filter.keyResultId
          ? t("goals-autopilot-filter-empty", "No run feeds this key result yet.")
          : t("goals-runs-empty", "No goal runs yet. Runs are created by the agent and the API.")) +
        "</p>";
      return;
    }

    container.innerHTML = filterHtml + runs
      .map((run) => {
        const last = humanizeText(run.last_value) || "—";
        const target = humanizeText(run.target_value) || "—";
        const progress = Number(run.progress_percent || 0);
        const canPause = run.status === "running";
        const canResume = run.status === "paused";
        const canStop = run.status === "running" || run.status === "paused";
        // #3227 — the state, its label and the reason; the raw API status stays
        // on the card for operators.
        const autopilot = typeof app.renderRunAutopilot === "function"
          ? app.renderRunAutopilot(run)
          : `<span class="run-status run-status-${escapeHtml(run.status)}">${escapeHtml(run.status)}</span>`;
        const cadence = run.schedule_mode === "cron" && run.cron
          ? `cron <strong>${escapeHtml(run.cron)}</strong>${run.cron_tz ? ` <span class="run-tz">${escapeHtml(run.cron_tz)}</span>` : ""}`
          : `every <strong>${escapeHtml(String(run.interval_seconds))}s</strong>`;
        const program = run.program_ref
          ? `<span class="run-program">${escapeHtml(run.program_ref)}</span>`
          : "";
        return `
        <article class="run-card" role="listitem" data-run-id="${run.id}" data-run-status="${escapeHtml(run.status)}">
          <header class="run-head">
            <span class="run-objective">${escapeHtml(run.objective_title || t("goals-runs-objective", "Objective"))}</span>
            ${autopilot}
          </header>
          <div class="run-progress">
            <div class="progress-bar">
              <div class="progress-fill" style="width: ${Math.min(100, Math.max(0, progress))}%"></div>
            </div>
            <span class="run-progress-text">${Math.round(progress)}%</span>
          </div>
          <div class="run-meta">
            <span>checkpoints <strong>${run.checkpoints}</strong></span>
            <span>value <strong>${escapeHtml(last)}</strong> / ${escapeHtml(target)}</span>
            <span>${cadence}</span>
            ${program}
            <span class="run-id" title="${run.id}">${String(run.id).slice(0, 8)}</span>
          </div>
          <div class="run-actions">
            ${canPause ? `<button class="btn-run btn-run-pause" type="button" onclick="pauseGoalRun('${run.id}')">${escapeHtml(t("goals-runs-pause", "Pause"))}</button>` : ""}
            ${canResume ? `<button class="btn-run btn-run-resume" type="button" onclick="resumeGoalRun('${run.id}')">${escapeHtml(t("goals-runs-resume", "Resume"))}</button>` : ""}
            ${canStop ? `<button class="btn-run btn-run-stop" type="button" onclick="stopGoalRun('${run.id}')">${escapeHtml(t("goals-runs-stop", "Stop"))}</button>` : ""}
          </div>
        </article>`;
      })
      .join("");
  }

  function renderRunFilter(filter) {
    if (!filter || !filter.keyResultId) return "";
    const title = filter.title || t("goals-key-results-label", "Key Results");
    return '<div class="run-filter" role="status" aria-live="polite">' +
      '<span>' + escapeHtml(
        t("goals-autopilot-filter-label", "Filtered by key result: { $title }", { title }),
      ) + "</span>" +
      '<button type="button" onclick="window.clearGoalRunFilter && window.clearGoalRunFilter()">' +
      escapeHtml(t("goals-autopilot-filter-clear", "Clear filter")) + "</button>" +
      "</div>";
  }

  function clearGoalRunFilter() {
    state.runFilter = null;
    return loadGoalRuns();
  }

  async function runAction(runId, action) {
    try {
      const response = await fetch(
        `/api/goals/runs/${encodeURIComponent(runId)}/${action}`,
        { method: "POST" },
      );
      if (!response.ok) {
        const payload = await response.json().catch(() => ({}));
        showNotification(
          payload.error || t("goals-runs-action-failed", "Could not update the goal run."),
          "error",
        );
        return;
      }
      showNotification(
        {
          pause: t("goals-runs-paused", "Goal run paused."),
          resume: t("goals-runs-resumed", "Goal run resumed."),
          stop: t("goals-runs-stopped", "Goal run stopped."),
        }[action] || t("goals-runs-updated", "Goal run updated."),
        "success",
      );
      await loadGoalRuns();
    } catch (e) {
      console.error(`Failed to ${action} goal run:`, e);
      showNotification(t("goals-runs-action-failed", "Could not update the goal run."), "error");
    }
  }

  function pauseGoalRun(runId) {
    return runAction(runId, "pause");
  }

  function resumeGoalRun(runId) {
    return runAction(runId, "resume");
  }

  function stopGoalRun(runId) {
    return runAction(runId, "stop");
  }

  Object.assign(app, {
    startRunsPolling,
    stopRunsPolling,
    loadGoalRuns,
    renderGoalRuns,
    renderRunFilter,
    clearGoalRunFilter,
    pauseGoalRun,
    resumeGoalRun,
    stopGoalRun,
  });
})(window.__gbGoals = window.__gbGoals || {});
