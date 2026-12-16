
(function (app) {
  "use strict";

  const { state, t, escapeHtml, humanizeText, showNotification } = app;

  const RUNS_POLL_MS = 10000;
  // #3373 — a bounded fan-out keeps 100 objectives from opening 100 sockets at
  // once (and a rapid filter change from stacking another 100).
  const RUN_FETCH_CONCURRENCY = 4;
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

  function healthMap() {
    if (!state.runHealth) state.runHealth = {};
    return state.runHealth;
  }

  function setHealth(id, patch) {
    const map = healthMap();
    map[id] = Object.assign({}, map[id], patch);
  }

  async function mapLimit(items, limit, worker) {
    const results = new Array(items.length);
    let next = 0;
    const size = Math.max(1, Math.min(limit, items.length));
    const runners = Array.from({ length: size }, async () => {
      for (;;) {
        const index = next;
        next += 1;
        if (index >= items.length) return;
        results[index] = await worker(items[index], index);
      }
    });
    await Promise.all(runners);
    return results;
  }

  // One request per objective. A failure is data about the request, never an
  // empty run list: the caller keeps the last known runs and marks them stale.
  async function fetchRuns(objective) {
    try {
      const response = await fetch(
        `/api/goals/runs?objective_id=${encodeURIComponent(objective.id)}`,
      );
      if (!response.ok) {
        return {
          ok: false,
          status: response.status,
          kind: response.status === 401 || response.status === 403
            ? "forbidden"
            : "unavailable",
        };
      }
      const payload = await response.json().catch(() => null);
      // #3373 — only the documented shapes are a successful read. A 200 that
      // carries an error body (or a non-array `runs`) is a failed history
      // load, not an empty history; otherwise a proxy/error page would look
      // exactly like "no runs yet".
      if (Array.isArray(payload)) return { ok: true, runs: payload };
      if (!payload || !Array.isArray(payload.runs)) {
        return { ok: false, status: response.status, kind: "invalid" };
      }
      return { ok: true, runs: payload.runs };
    } catch (error) {
      return { ok: false, status: 0, kind: "network" };
    }
  }

  function knownRuns(objectiveId) {
    return (state.runsByObjective && state.runsByObjective[objectiveId]) || [];
  }

  function decorate(runs, objective, stale) {
    return (runs || []).map((run) => Object.assign({}, run, {
      objective_title: objective.title,
      stale: !!stale,
    }));
  }

  // Runs currently knew: fresh for a successful read, last known + stale for a
  // failed one. Used after a single retry without re-reading every objective.
  function cachedRuns() {
    const objectives = state.objectives || [];
    const health = healthMap();
    const runs = [];
    objectives.forEach((objective) => {
      const failed = health[objective.id] && health[objective.id].status !== "ok";
      runs.push(...decorate(knownRuns(objective.id), objective, failed));
    });
    return runs;
  }

  function failedHealth() {
    const objectives = state.objectives || [];
    const health = healthMap();
    return objectives
      .map((objective) => ({ objective, health: health[objective.id] }))
      .filter((entry) => entry.health && entry.health.status === "error");
  }

  async function loadObjectives() {
    if (state.objectives.length) return state.objectives;
    const response = await fetch("/api/goals/objectives");
    if (!response.ok) throw new Error("HTTP " + response.status);
    const payload = await response.json().catch(() => null);
    // #3373 — a 200 with an error body must fail the load; falling back to an
    // empty array would render the empty-runs state and hide the failure.
    // #4049 — read-only here: the Runs tab must never repopulate the filtered
    // objective list with this unfiltered answer.
    if (Array.isArray(payload)) return payload;
    if (!payload || !Array.isArray(payload.objectives)) {
      throw new Error("Unexpected objectives payload");
    }
    return payload.objectives;
  }

  async function loadGoalRuns() {
    const container = document.getElementById("goal-runs-list");
    if (!container) return;

    const seq = ++runsRequestSeq;
    let objectives;
    try {
      objectives = await loadObjectives();
    } catch (error) {
      console.error("Failed to load objectives for goal runs:", error);
      renderRunsLoadFailed();
      return;
    }
    if (!objectives.length) {
      if (seq === runsRequestSeq) renderGoalRuns([], { failed: [] });
      return;
    }

    const results = await mapLimit(objectives, RUN_FETCH_CONCURRENCY, fetchRuns);
    if (seq !== runsRequestSeq) return;

    results.forEach((result, index) => {
      const objective = objectives[index];
      const previous = healthMap()[objective.id] || {};
      if (result.ok) {
        app.ingestRuns(objective.id, result.runs);
        setHealth(objective.id, {
          status: "ok",
          httpStatus: 200,
          errorKind: "",
          lastSuccessAt: new Date().toISOString(),
          failedAt: null,
        });
        return;
      }
      setHealth(objective.id, {
        status: "error",
        httpStatus: result.status,
        errorKind: result.kind,
        lastSuccessAt: previous.lastSuccessAt || null,
        failedAt: new Date().toISOString(),
      });
    });

    const runs = [];
    objectives.forEach((objective) => {
      const health = healthMap()[objective.id];
      const failed = health.status !== "ok";
      runs.push(...decorate(knownRuns(objective.id), objective, failed));
    });
    renderGoalRuns(runs, { failed: failedHealth() });
    if (typeof app.paintAutopilot === "function") app.paintAutopilot();
  }

  function renderRunsLoadFailed() {
    const container = document.getElementById("goal-runs-list");
    if (!container) return;
    container.innerHTML = '<p class="empty-message" role="status">' +
      escapeHtml(t("goals-runs-load-failed", "Could not load goal runs.")) + " " +
      '<button class="btn-runs" type="button" onclick="loadGoalRuns()">' +
      escapeHtml(t("action-retry", "Retry")) + "</button></p>";
  }

  function when(value) {
    if (!value) return "";
    if (typeof app.formatDate === "function") {
      const formatted = app.formatDate(value);
      if (formatted) return formatted;
    }
    return String(value);
  }

  function healthText(entry) {
    if (entry.errorKind === "forbidden") {
      return t("goals-runs-forbidden", "You do not have permission to read this objective's runs.");
    }
    if (entry.errorKind === "network") {
      return t("goals-runs-network", "The request did not reach the server.");
    }
    // #3373 — an unreadable 2xx body is unavailable, never "HTTP 200" (which
    // reads like a successful load) and never the empty-runs message.
    if (entry.errorKind === "invalid") {
      return t("goals-runs-unavailable", "Run history is unavailable.");
    }
    if (entry.httpStatus) {
      return t("goals-runs-http", "The server answered HTTP { $status }.", {
        status: entry.httpStatus,
      });
    }
    return t("goals-runs-unavailable", "Run history is unavailable.");
  }

  function renderRunHealth(failed) {
    if (!failed || !failed.length) return "";
    const rows = failed.map((entry) => {
      const id = escapeHtml(entry.objective.id);
      const title = escapeHtml(entry.objective.title || "");
      const health = entry.health;
      const last = health.lastSuccessAt
        ? t("goals-runs-last-success", "Last successful load: { $when }", {
          when: when(health.lastSuccessAt),
        })
        : t("goals-runs-never-loaded", "No successful load yet.");
      return '<li class="run-health-item" data-run-health="' + id + '">' +
        '<span class="run-health-objective">' + title + "</span> " +
        '<span class="run-health-reason">' + escapeHtml(healthText(health)) + "</span> " +
        '<span class="run-health-last">' + escapeHtml(last) + "</span> " +
        '<button class="btn-run" type="button" data-run-retry="' + id + '">' +
        escapeHtml(t("action-retry", "Retry")) + "</button></li>";
    }).join("");
    return '<div class="run-health" role="region" aria-live="polite" ' +
      'aria-label="' + escapeHtml(t("goals-runs-health-title", "Objectives whose runs could not be loaded")) + '">' +
      '<p class="run-health-title">' +
      escapeHtml(t("goals-runs-health-title", "Objectives whose runs could not be loaded")) +
      "</p><ul class=\"run-health-list\">" + rows + "</ul></div>";
  }

  function renderGoalRuns(runs, meta) {
    const container = document.getElementById("goal-runs-list");
    if (!container) return;
    const failed = (meta && meta.failed) || failedHealth();

    const filter = state.runFilter;
    if (filter && filter.keyResultId && typeof app.runMatchesKeyResult === "function") {
      runs = runs.filter((run) => app.runMatchesKeyResult(run, filter.keyResultId));
    }
    const filterHtml = renderRunFilter(filter);
    const healthHtml = renderRunHealth(failed);

    if (!runs.length) {
      const message = failed.length
        ? t("goals-runs-unavailable", "Run history is unavailable.")
        : (filter && filter.keyResultId
          ? t("goals-autopilot-filter-empty", "No run feeds this key result yet.")
          : t("goals-runs-empty", "No goal runs yet. Runs are created by the agent and the API."));
      container.innerHTML = filterHtml + healthHtml + '<p class="empty-message" role="status">' +
        escapeHtml(message) + "</p>";
      return;
    }

    container.innerHTML = filterHtml + healthHtml + runs
      .map((run) => {
        const last = humanizeText(run.last_value) || "—";
        const target = humanizeText(run.target_value) || "—";
        const progress = Number(run.progress_percent || 0);
        const canPause = run.status === "running";
        const canResume = run.status === "paused" || run.status === "failed";
        const canStop = run.status === "running" || run.status === "paused";
        const autopilot = typeof app.renderRunAutopilot === "function"
          ? app.renderRunAutopilot(run)
          : `<span class="run-status run-status-${escapeHtml(run.status)}">${escapeHtml(run.status)}</span>`;
        const cadence = run.schedule_mode === "cron" && run.cron
          ? `${escapeHtml(t("goals-runs-cron-label", "Cron"))} <strong>${escapeHtml(run.cron)}</strong>${run.cron_tz ? ` <span class="run-tz">${escapeHtml(run.cron_tz)}</span>` : ""}`
          : `${escapeHtml(t("goals-runs-every-label", "Every"))} <strong>${escapeHtml(String(run.interval_seconds))}s</strong>`;
        const program = run.program_ref
          ? `<span class="run-program">${escapeHtml(run.program_ref)}</span>`
          : "";
        const stale = run.stale
          ? '<span class="run-stale" role="status">' +
            escapeHtml(t("goals-runs-stale", "Stale: the last load failed.")) + "</span>"
          : "";
        const owner = run.owner_name
          ? '<span class="run-owner">' + escapeHtml(t("goals-runs-owner", "Owner: { $owner }", {
            owner: run.owner_name,
          })) + "</span>"
          : "";
        const nextRun = run.next_checkpoint_at
          ? '<span class="run-next">' + escapeHtml(t("goals-runs-next", "Next run: { $when }", {
            when: when(run.next_checkpoint_at),
          })) + "</span>"
          : "";
        const nextAction = run.status === "paused" || run.status === "failed"
          ? '<p class="run-next-action">' + escapeHtml(
            run.reason === "failure_limit"
              ? t("goals-runs-next-fix", "Fix the program or source, then retry the run.")
              : t("goals-runs-next-resume", "Review the run, then retry it."),
          ) + "</p>"
          : "";
        const suspectCompletion = !!(run.suspect_completion || run.review_required);
        const reviewNotice = suspectCompletion
          ? '<p class="run-review" role="status" data-run-review="true">' +
            escapeHtml(t("goals-runs-next-resume", "Review the run, then retry it.")) +
            "</p>"
          : "";
        return `
        <article class="run-card${run.stale ? " is-stale" : ""}" role="listitem" data-run-id="${run.id}" data-run-status="${escapeHtml(run.status)}" data-run-stale="${run.stale ? "true" : "false"}" data-run-review="${suspectCompletion ? "true" : "false"}">
          <header class="run-head">
            <span class="run-objective">${escapeHtml(run.objective_title || t("goals-runs-objective", "Objective"))}</span>
            ${autopilot}${stale}
          </header>
          <div class="run-progress">
            <div class="progress-bar">
              <div class="progress-fill" style="width: ${Math.min(100, Math.max(0, progress))}%"></div>
            </div>
            <span class="run-progress-text">${Math.round(progress)}%</span>
          </div>
          <div class="run-meta">
            <span>${escapeHtml(t("goals-runs-checkpoints-label", "Checkpoints"))} <strong>${run.checkpoints}</strong></span>
            <span>${escapeHtml(t("goals-runs-value-label", "Value"))} <strong>${escapeHtml(last)}</strong> / ${escapeHtml(target)}</span>
            <span>${cadence}</span>
            ${program}${owner}${nextRun}
            <span class="run-id" title="${run.id}">${String(run.id).slice(0, 8)}</span>
          </div>
          ${nextAction}${reviewNotice}
          <div class="run-actions">
            ${canPause ? `<button class="btn-run btn-run-pause" type="button" onclick="pauseGoalRun('${run.id}')">${escapeHtml(t("goals-runs-pause", "Pause"))}</button>` : ""}
            ${canResume ? `<button class="btn-run btn-run-resume" type="button" onclick="resumeGoalRun('${run.id}')">${escapeHtml(t("goals-runs-retry", "Retry"))}</button>` : ""}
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

  async function retryGoalRunsFor(objectiveId) {
    const objective = (state.objectives || []).find((entry) => entry.id === objectiveId);
    if (!objective) return;
    setHealth(objectiveId, { status: "loading" });
    const result = await fetchRuns(objective);
    if (result.ok) {
      app.ingestRuns(objectiveId, result.runs);
      setHealth(objectiveId, {
        status: "ok",
        httpStatus: 200,
        errorKind: "",
        lastSuccessAt: new Date().toISOString(),
        failedAt: null,
      });
    } else {
      setHealth(objectiveId, {
        status: "error",
        httpStatus: result.status,
        errorKind: result.kind,
        failedAt: new Date().toISOString(),
      });
    }
    renderGoalRuns(cachedRuns(), { failed: failedHealth() });
    if (typeof app.paintAutopilot === "function") app.paintAutopilot();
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

  // Retry buttons are rendered as data attributes, so one delegated listener
  // survives every re-render of the list.
  document.addEventListener("click", function (event) {
    const trigger = event.target.closest && event.target.closest("[data-run-retry]");
    if (!trigger) return;
    retryGoalRunsFor(trigger.getAttribute("data-run-retry"));
  });

  Object.assign(app, {
    startRunsPolling,
    stopRunsPolling,
    loadGoalRuns,
    renderGoalRuns,
    renderRunFilter,
    retryGoalRunsFor,
    clearGoalRunFilter,
    pauseGoalRun,
    resumeGoalRun,
    stopGoalRun,
  });
})(window.__gbGoals = window.__gbGoals || {});
