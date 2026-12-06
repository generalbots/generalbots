// #3227 — the Autopilot runtime: fetch, poll, click and window lifecycle.
//
// The marks are repainted from the goal-run API without a page reload: the
// selected objective is polled while the Goals window is open, and the Runs
// tab hands its own fetch to the same cache. Closing the window (or calling
// dispose) clears the timer, so a closed Goals window stops polling.
(function (app) {
  "use strict";

  const { state } = app;

  const POLL_MS = 8000;
  let pollTimer = null;
  let tickSeq = 0;
  let boundHost = null;
  let primed = false;
  // Kept by reference so dispose removes exactly the listener it added.
  const localeListener = app.paintAutopilotLegend;

  async function loadRunsFor(objectiveId) {
    if (!objectiveId) return [];
    const seq = ++tickSeq;
    try {
      const response = await fetch(
        "/api/goals/runs?objective_id=" + encodeURIComponent(objectiveId),
      );
      if (!response.ok) throw new Error("HTTP " + response.status);
      const data = await response.json();
      const runs = Array.isArray(data) ? data : data.runs || [];
      if (seq !== tickSeq) return [];
      app.ingestRuns(objectiveId, runs);
      app.paintAutopilot();
      return runs;
    } catch (error) {
      if (typeof console !== "undefined" && console.debug) {
        console.debug("[goals] autopilot poll failed", error);
      }
      return [];
    }
  }

  // Explicit refresh (also called after pause/resume/stop/tick).
  function refreshAutopilot() {
    if (state.currentView === "runs") {
      // The Runs tab has its own loader; it feeds the same cache.
      app.paintAutopilot();
      return Promise.resolve([]);
    }
    const objective = state.selectedObjective;
    return loadRunsFor(objective && objective.id);
  }

  // One pass over the objectives after the list loads, so an objective card
  // shows its run summary without the user opening the Runs tab first.
  function primeAutopilot() {
    if (primed || !state.objectives.length) return;
    primed = true;
    if (typeof app.loadGoalRuns === "function") app.loadGoalRuns();
  }

  function tick() {
    if (!state.selectedObjective || !document.getElementById("key-results-list")) return;
    if (state.currentView === "runs") return;
    loadRunsFor(state.selectedObjective.id);
  }

  // --------------------------------------------------------------- lifecycle

  function hostWindowId() {
    const root = document.querySelector('[data-gb-app="goals"]');
    const win = root && root.closest(".window-element, .window-element-glass, .window");
    return win && win.id ? win.id.replace(/^window-/, "") : "";
  }

  function startAutopilotPolling() {
    stopAutopilotPolling();
    boundHost = boundHost || hostWindowId();
    pollTimer = window.setInterval(tick, POLL_MS);
    return pollTimer;
  }

  function stopAutopilotPolling() {
    if (pollTimer !== null) {
      window.clearInterval(pollTimer);
      pollTimer = null;
    }
  }

  function polling() {
    return pollTimer !== null;
  }

  function dispose() {
    stopAutopilotPolling();
    document.removeEventListener("gb-window-close", onWindowClose);
    document.removeEventListener("click", onKrClick);
    document.removeEventListener("click", onLegendClick);
    document.removeEventListener("click", closeLegendOnOutside);
    document.removeEventListener("keydown", closeLegendOnEscape);
    window.removeEventListener("localeChanged", localeListener);
    boundHost = null;
  }

  // The legend is a real button owning a hidden panel: `aria-expanded` and
  // `aria-controls` make it reachable and announced (#3227 UAT).
  function legendButton() {
    return document.getElementById("goals-autopilot-legend-btn");
  }

  function legendPanel() {
    return document.getElementById("goals-autopilot-legend-body");
  }

  function legendOpen() {
    const panel = legendPanel();
    return !!(panel && !panel.hidden);
  }

  function setLegendOpen(open) {
    const button = legendButton();
    const panel = legendPanel();
    if (panel) panel.hidden = !open;
    if (button) button.setAttribute("aria-expanded", open ? "true" : "false");
  }

  function onLegendClick(event) {
    const trigger = event.target && event.target.closest
      ? event.target.closest("#goals-autopilot-legend-btn")
      : null;
    if (!trigger) return;
    if (event.preventDefault) event.preventDefault();
    setLegendOpen(!legendOpen());
  }

  function closeLegendOnOutside(event) {
    if (!legendOpen()) return;
    const target = event && event.target;
    if (target && target.closest && target.closest("#goals-autopilot-legend-btn")) return;
    const panel = legendPanel();
    if (panel && target && panel.contains(target)) return;
    setLegendOpen(false);
  }

  function closeLegendOnEscape(event) {
    if (!event || event.key !== "Escape") return;
    if (legendOpen()) setLegendOpen(false);
  }

  function onWindowClose(event) {
    const id = event && event.detail ? String(event.detail.id || "") : "";
    if (boundHost) {
      if (id && id !== boundHost) return;
      dispose();
      return;
    }
    // No window shell (a standalone page): a close without an id is ours.
    if (!id) dispose();
  }

  function openRunsForKeyResult(krId, title) {
    if (!krId) return;
    const objective = state.selectedObjective;
    const krs = (objective && objective.key_results) || [];
    const match = krs.find((entry) => entry && entry.id === krId);
    state.runFilter = {
      keyResultId: krId,
      title: title || (match && match.title) || "",
    };
    if (typeof app.switchGoalsView === "function") {
      app.switchGoalsView("runs", { keepFilter: true });
    }
    if (typeof app.loadGoalRuns === "function") app.loadGoalRuns();
    if (typeof app.announce === "function") {
      app.announce(app.autopilotText(
        "goals-autopilot-filter-applied",
        "Runs filtered by this key result.",
      ));
    }
  }

  function onKrClick(event) {
    const trigger = event.target && event.target.closest
      ? event.target.closest("[data-kr-autopilot]")
      : null;
    if (!trigger) return;
    event.preventDefault();
    openRunsForKeyResult(trigger.getAttribute("data-kr-autopilot"));
  }

  // The window body re-executes these files on every open: dispose first.
  if (window.__gbGoalsAutopilot && typeof window.__gbGoalsAutopilot.dispose === "function") {
    window.__gbGoalsAutopilot.dispose();
  }

  Object.assign(app, {
    loadRunsFor: loadRunsFor,
    refreshAutopilot: refreshAutopilot,
    primeAutopilot: primeAutopilot,
    openRunsForKeyResult: openRunsForKeyResult,
    startAutopilotPolling: startAutopilotPolling,
    stopAutopilotPolling: stopAutopilotPolling,
    isAutopilotPolling: polling,
    disposeAutopilot: dispose,
    setAutopilotLegendOpen: setLegendOpen,
    isAutopilotLegendOpen: legendOpen,
  });
  window.__gbGoalsAutopilot = {
    dispose: dispose,
    state: app.autopilotState,
    bindRuns: app.bindRuns,
  };
  window.openGoalRunsForKr = openRunsForKeyResult;

  document.addEventListener("gb-window-close", onWindowClose);
  document.addEventListener("click", onKrClick);
  document.addEventListener("click", onLegendClick);
  document.addEventListener("click", closeLegendOnOutside);
  document.addEventListener("keydown", closeLegendOnEscape);
  window.addEventListener("localeChanged", localeListener);

  boundHost = hostWindowId();
  app.paintAutopilotLegend();
  setLegendOpen(false);
  startAutopilotPolling();
})(window.__gbGoals = window.__gbGoals || {});
