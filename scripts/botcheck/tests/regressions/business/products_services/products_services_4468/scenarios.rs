pub const SCENARIOS: &str = r####"
var PASS = 0;
var FAIL = 0;
var FAILED = [];
function check(name, condition, detail) {
  if (condition) PASS++;
  else {
    FAIL++;
    FAILED.push(name + (detail ? " — " + detail : ""));
  }
}
function finish() {
  globalThis.__RESULT__ = JSON.stringify({ pass: PASS, fail: FAIL, failed: FAILED });
}
function flush(count) {
  var promise = Promise.resolve();
  for (var i = 0; i < (count || 6); i++) promise = promise.then(function () {});
  return promise;
}
var apiHandler = function () { return {}; };
var defaultApi = function (path, options) {
  return Promise.resolve(apiHandler(path, options));
};
var loadRuns = function () {};
var loadSessions = function () {};
var loadTeams = function () {};
api = defaultApi;

function resetScenario() {
  if (typeof unmountRunDock === "function") unmountRunDock();
  if (typeof stopPolling === "function") stopPolling();
  if (typeof stopTicker === "function") stopTicker();
  state.runId = null;
  state.run = null;
  state.metrics = null;
  state.events = [];
  state.pipeline = null;
  state.loadedPipeline = false;
  state.pipelineMode = "";
  state.pipelineKey = "";
  state.progress = 0;
  state.phase = "planning";
  state.stageDone = {};
  state.stageStates = {};
  state.stageActive = null;
  state.currentOperation = "";
  state.runWaitCondition = "";
  state.paused = false;
  state.pollStale = false;
  state.pollStaleFor = "";
  state.viewRevision = 0;
  state.pollTimer = null;
  state.tickTimer = null;
  state.teamTimer = null;
  state.cancelRequests = {};
  projectOutputs = {};
  vibeAppStatusByProject = {};
  vibeAgentStatusByProject = {};
  if (typeof onProgress === "function") onProgress.terminalSeen = {};
  window.__resetElements();
  window.__currentProject(null, "");
  window.GBStatus.last = null;
  window.GBStatus.sets = [];
  api = defaultApi;
  apiHandler = function () { return {}; };
}

function setProject(id, name) {
  window.__currentProject(id, name);
}

function switchProject(previousId, nextId) {
  var names = { A: "App A", B: "Website B", C: "Static C" };
  var name = names[nextId] || nextId || "";
  window.__currentProject(nextId, name);
  document.dispatchEvent(new CustomEvent("gb:vibe-project", {
    detail: { id: nextId, project: name, previousId: previousId }
  }));
}

function ribbonText() {
  return String(document.getElementById("vibeRibbonStatus").textContent || "");
}

function overlayEl() {
  return document.getElementById("vibeExecOverlay");
}

function runningRun(runId, projectId) {
  return {
    run_id: runId,
    project_id: projectId,
    state: "running",
    tool_call_count: 0,
    use_case: "software_development",
    created_at: new Date(0).toISOString()
  };
}

function scenarioVmStatusScopedToProject() {
  resetScenario();
  setProject("A", "App A");
  toolbarSetVibeStatus("Not running — deploy the project to view it", "failed", "A");
  check("A stores its VM failure status",
    ribbonText().indexOf("deploy the project") >= 0, ribbonText());
  switchProject("A", "B");
  check("B does not inherit A's VM failure",
    ribbonText().indexOf("deploy the project") < 0, ribbonText());
  switchProject("B", "A");
  check("A restores its own VM failure only when selected",
    ribbonText().indexOf("deploy the project") >= 0, ribbonText());
  return Promise.resolve();
}

function scenarioRunningToIdleToFailedAcrossProjects() {
  resetScenario();
  setProject("A", "App A");
  state.runId = "runA";
  state.run = runningRun("runA", "A");
  state.viewRevision = 1;
  updateRibbonStatus("ACTIVE · 0 tool calls", "running");
  syncExecOverlay();
  check("A running shows the generation overlay",
    overlayEl().style.display === "flex" && !overlayEl().classList.contains("hidden"),
    "display=" + overlayEl().style.display);
  toolbarSetVibeStatus("Not running — deploy the project to view it", "failed", "A");

  switchProject("A", "B");
  check("switching to idle B clears the run state",
    state.runId === null && state.run === null, "runId=" + state.runId);
  check("switching to idle B hides the overlay",
    overlayEl().style.display === "none" && overlayEl().classList.contains("hidden"),
    "display=" + overlayEl().style.display);
  check("B does not show A's run or VM advice",
    ribbonText().indexOf("ACTIVE") < 0 &&
    ribbonText().indexOf("deploy the project") < 0, ribbonText());

  onProgress({ run_id: "runA", project_id: "A", step: "failed", message: "agent failed" });
  return flush(4).then(function () {
    check("late A failure does not repaint B",
      state.runId === null && state.run === null &&
      overlayEl().style.display === "none" &&
      ribbonText().indexOf("agent failed") < 0 &&
      ribbonText().indexOf("FAILED") < 0, ribbonText());
    switchProject("B", "A");
    check("returning to A restores the failed run state",
      state.runId === "runA" && state.run && state.run.state === "failed",
      state.run ? state.run.state : "none");
    check("returning to A stops the generation overlay",
      overlayEl().style.display === "none" && overlayEl().classList.contains("hidden"),
      "display=" + overlayEl().style.display);
    check("returning to A paints the failed generation status",
      ribbonText().indexOf("FAILED") >= 0, ribbonText());
  });
}

function scenarioFailedGenerationStopsAnimationWithoutDock() {
  resetScenario();
  setProject("A", "App A");
  state.runId = "runNoDock";
  state.run = runningRun("runNoDock", "A");
  state.viewRevision = 1;
  syncExecOverlay();
  check("overlay starts visible without a mounted dock",
    overlayEl().style.display === "flex", "display=" + overlayEl().style.display);
  onProgress({ run_id: "runNoDock", project_id: "A", step: "failed", message: "generation failed" });
  return flush(2).then(function () {
    check("failed generation hides the animation with no dock mounted",
      overlayEl().style.display === "none" && overlayEl().classList.contains("hidden"),
      "display=" + overlayEl().style.display);
    check("failed generation updates the run state",
      state.run && state.run.state === "failed", state.run ? state.run.state : "none");
    check("failed generation stops polling and paints failure status",
      state.pollTimer === null && ribbonText().indexOf("FAILED") >= 0,
      "timer=" + state.pollTimer + " status=" + ribbonText());
  });
}

function scenarioSameProjectReselection() {
  resetScenario();
  setProject("A", "App A");
  state.runId = "runSame";
  state.run = runningRun("runSame", "A");
  state.viewRevision = 1;
  syncExecOverlay();
  switchProject("A", "A");
  check("same-project reselection keeps the active run and overlay",
    state.runId === "runSame" && state.run && state.run.state === "running" &&
    overlayEl().style.display === "flex" &&
    ribbonText().indexOf("PLANNING") >= 0,
    "run=" + state.runId + " display=" + overlayEl().style.display + " status=" + ribbonText());
  switchProject("A", "B");
  switchProject("B", "B");
  check("same-project reselection on idle B stays empty and overlay-free",
    state.runId === null && state.run === null &&
    overlayEl().style.display === "none" && ribbonText().indexOf("ACTIVE") < 0,
    ribbonText());
  return Promise.resolve();
}

function scenarioEmptyDockRecreation() {
  resetScenario();
  setProject("A", "App A");
  state.runId = "runDock";
  state.run = runningRun("runDock", "A");
  state.viewRevision = 1;
  var root1 = document.createElement("div");
  root1.id = "vibeRunDockRoot1";
  mountRunDock(root1);
  check("first dock mount paints active state",
    document.getElementById("vibeRunDockState").textContent === "ACTIVE",
    document.getElementById("vibeRunDockState").textContent);
  check("first dock mount shows the run card and overlay",
    document.getElementById("vibeRunCard").classList.contains("visible") &&
    overlayEl().style.display === "flex",
    "display=" + overlayEl().style.display);
  unmountRunDock();
  window.__resetElements();
  var root2 = document.createElement("div");
  root2.id = "vibeRunDockRoot2";
  mountRunDock(root2);
  check("recreated empty dock repaints active run state",
    document.getElementById("vibeRunDockState").textContent === "ACTIVE",
    document.getElementById("vibeRunDockState").textContent);
  check("recreated empty dock repaints run card and empty log",
    document.getElementById("vibeRunCard").classList.contains("visible") &&
    document.getElementById("vibeRunnerLogList").innerHTML.indexOf("vibe-rd-empty") >= 0,
    document.getElementById("vibeRunnerLogList").innerHTML);
  check("recreated empty dock keeps the overlay in sync",
    overlayEl().style.display === "flex", overlayEl().style.display);
  unmountRunDock();
  return Promise.resolve();
}

function scenarioLatePreviousProjectError() {
  resetScenario();
  setProject("A", "App A");
  state.runId = "runLate";
  state.run = runningRun("runLate", "A");
  state.viewRevision = 1;
  syncExecOverlay();
  var rejectHandler = null;
  api = function (path) {
    if (path === "/api/vibe/run/runLate") {
      return new Promise(function (resolve, reject) { rejectHandler = reject; });
    }
    if (path.indexOf("/api/vibe/events/") === 0) return Promise.resolve({ events: [] });
    return Promise.resolve({ success: true });
  };
  pollRun();
  check("delayed previous-project poll is in flight", typeof rejectHandler === "function");
  switchProject("A", "B");
  check("B is idle before the late error arrives",
    state.runId === null && state.run === null &&
    overlayEl().style.display === "none", ribbonText());
  if (rejectHandler) rejectHandler(new Error("previous project poll error"));
  return flush(4).then(function () {
    check("error arriving from previous project cannot repaint B",
      state.runId === null && state.run === null &&
      state.pollStale !== true &&
      overlayEl().style.display === "none" &&
      ribbonText().indexOf("error") < 0 && ribbonText().indexOf("FAILED") < 0,
      "status=" + ribbonText() + " stale=" + state.pollStale);
    api = defaultApi;
  });
}

var chain = Promise.resolve();
[
  scenarioVmStatusScopedToProject,
  scenarioRunningToIdleToFailedAcrossProjects,
  scenarioFailedGenerationStopsAnimationWithoutDock,
  scenarioSameProjectReselection,
  scenarioEmptyDockRecreation,
  scenarioLatePreviousProjectError
].forEach(function (step) { chain = chain.then(step); });
chain.then(finish, function (error) {
  FAIL++;
  FAILED.push("uncaught scenario error: " + error);
  finish();
});
"####;
