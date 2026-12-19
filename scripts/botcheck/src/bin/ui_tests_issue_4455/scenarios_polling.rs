pub const SCENARIOS_POLLING: &str = r####"
function runFinalFailedScenario() {
  resetUi();
  sessionStorage.setItem("gb-vibe-project-id", "p1");
  state.runId = "run-1";
  state.viewRevision = 3;
  state.pollTimer = 99;
  state.run = {
    run_id: "run-1",
    state: "running",
    project_id: "p1",
    tool_call_count: 0,
    use_case: "software_development",
    created_at: new Date(0).toISOString()
  };
  var requested = [];
  apiHandler = function (path) {
    requested.push(path);
    if (path === "/api/vibe/run/run-1") {
      return {
        run_id: "run-1", state: "completed", project_id: "p1",
        tool_call_count: 1, last_tool_name: "test/run",
        use_case: "software_development",
        created_at: new Date(0).toISOString(),
        completed_at: new Date(5000).toISOString()
      };
    }
    if (path === "/api/vibe/events/run-1") {
      return [ev("ev-final", "tool_call_failed", "test/run", false, 5000, "boom")];
    }
    if (path === "/api/vibe/metrics/run-1") return { success: true, metrics: {} };
    if (path.indexOf("/api/vibe/pipeline/") === 0) return { success: false };
    return {};
  };
  pollRun();
  return flush(8).then(function () {
    var logBox = document.getElementById("vibeRunnerLogList");
    var last = logBox.children[logBox.children.length - 1];
    var board = document.getElementById("vibeTodoList").innerHTML;
    check("terminal state retrieves final events",
      requested.indexOf("/api/vibe/events/run-1") >= 0, requested.join(","));
    check("final failed call is visible in the log", !!last &&
      last.getAttribute("data-ev-id") === "ev-final" &&
      last.innerHTML.indexOf("failed test/run") >= 0, last ? last.innerHTML : "none");
    check("final failed call is failed in the task board",
      board.indexOf("vibe-todo-item failed") >= 0 &&
      board.indexOf("vibe-todo-item done") < 0 && board.indexOf("✓") < 0, board);
    check("terminal state stops polling", state.pollTimer === null, "timer=" + state.pollTimer);
  });
}

function runStaleRunScenario() {
  resetUi();
  sessionStorage.setItem("gb-vibe-project-id", "p1");
  var deferredEvents = {};
  var deferredRun = {};
  var eventsPromise = new Promise(function (resolve) { deferredEvents.resolve = resolve; });
  var runPromise = new Promise(function (resolve) { deferredRun.resolve = resolve; });
  var runACalls = 0;
  state.runId = "run-A";
  state.viewRevision = 1;
  state.run = { run_id: "run-A", state: "running", project_id: "p1", tool_call_count: 0 };
  apiHandler = function (path) {
    if (path === "/api/vibe/run/run-A") {
      runACalls++;
      if (runACalls === 1) {
        return { run_id: "run-A", state: "running", project_id: "p1", tool_call_count: 0 };
      }
      return runPromise;
    }
    if (path === "/api/vibe/events/run-A") return eventsPromise;
    if (path === "/api/vibe/metrics/run-A") return { success: true, metrics: {} };
    if (path.indexOf("/api/vibe/pipeline/") === 0) return { success: false };
    return {};
  };
  pollRun();
  pollRun();
  return flush(3).then(function () {
    state.runId = "run-B";
    state.viewRevision = 2;
    state.run = { run_id: "run-B", state: "running", project_id: "p1", tool_call_count: 0 };
    state.events = [];
    apiHandler = function (path) {
      if (path === "/api/vibe/run/run-B") {
        return {
          run_id: "run-B", state: "running", project_id: "p1",
          tool_call_count: 1, last_tool_name: "code/search",
          use_case: "software_development"
        };
      }
      if (path === "/api/vibe/events/run-B") {
        return [ev("ev-b", "tool_call_completed", "code/search", true, 2000)];
      }
      if (path === "/api/vibe/metrics/run-B") return { success: true, metrics: {} };
      if (path.indexOf("/api/vibe/pipeline/") === 0) return { success: false };
      return {};
    };
    pollRun();
    return flush(4).then(function () {
      deferredEvents.resolve([ev("ev-a", "tool_call_failed", "file/read", false, 1000, "old")]);
      deferredRun.resolve({ run_id: "run-A", state: "failed", project_id: "p1", tool_call_count: 1, error: "old" });
      return flush(8);
    }).then(function () {
      var logBox = document.getElementById("vibeRunnerLogList");
      var ids = logBox.children.map(function (child) {
        return child.getAttribute("data-ev-id");
      }).join(",");
      check("late previous-run responses do not overwrite the active run",
        state.runId === "run-B" && state.run && state.run.run_id === "run-B" &&
        state.events.length === 1 && state.events[0].event_id === "ev-b",
        "run=" + (state.run && state.run.run_id) + " events=" + state.events.length);
      check("late previous-run events stay out of the active log", ids === "ev-b", ids);
    });
  });
}

function runForeignProjectScenario() {
  resetUi();
  sessionStorage.setItem("gb-vibe-project-id", "p1");
  state.runId = "run-C";
  state.viewRevision = 1;
  state.run = { run_id: "run-C", state: "running", project_id: "p1", tool_call_count: 0 };
  state.events = [ev("ev-prev", "tool_call_completed", "file/read", true, 1000)];
  renderEventLog();
  renderTodoBoard();
  apiHandler = function (path) {
    if (path === "/api/vibe/run/run-C") {
      return { run_id: "run-C", state: "completed", project_id: "other-project", tool_call_count: 99 };
    }
    if (path === "/api/vibe/events/run-C") {
      return [ev("ev-other", "tool_call_failed", "other/tool", false, 2000, "x")];
    }
    return {};
  };
  pollRun();
  return flush(6).then(function () {
    var logBox = document.getElementById("vibeRunnerLogList");
    var ids = logBox.children.map(function (child) {
      return child.getAttribute("data-ev-id");
    }).join(",");
    check("response for another project cannot replace the selected run",
      state.run && state.run.project_id === "p1" && state.run.state === "running" &&
      state.run.tool_call_count === 0 && ids === "ev-prev",
      "project=" + (state.run && state.run.project_id) +
      " state=" + (state.run && state.run.state) + " ids=" + ids);
  });
}

function runBusyToEmptyScenario() {
  resetUi();
  sessionStorage.setItem("gb-vibe-project-id", "p1");
  state.runId = "run-busy";
  state.viewRevision = 1;
  state.run = { run_id: "run-busy", state: "running", project_id: "p1", tool_call_count: 2 };
  state.events = [ev("ev-busy", "tool_call_completed", "file/write", true, 1000)];
  renderEventLog();
  renderTodoBoard();
  apiHandler = function (path) {
    if (path.indexOf("/api/vibe/events/") === 0) return [];
    if (path.indexOf("/api/vibe/run/") === 0) {
      return { run_id: "run-empty", state: "running", project_id: "p1", tool_call_count: 0 };
    }
    if (path.indexOf("/api/vibe/metrics/") === 0) return { success: true, metrics: {} };
    if (path.indexOf("/api/vibe/pipeline/") === 0) return { success: false };
    return {};
  };
  runFocus("run-empty");
  var logBox = document.getElementById("vibeRunnerLogList");
  check("switching from a busy run to an empty run clears old rows",
    logBox.children.length === 0 && state.events.length === 0,
    "rows=" + logBox.children.length + " events=" + state.events.length);
  var board = document.getElementById("vibeTodoList").innerHTML;
  check("empty run task board drops the old project work", board.indexOf("file/write") < 0, board);
  stopPolling();
  return flush(2);
}

var chain = Promise.resolve();
[runFinalFailedScenario, runStaleRunScenario, runForeignProjectScenario, runBusyToEmptyScenario]
  .forEach(function (step) { chain = chain.then(step); });
chain.then(finish, function (error) {
  FAIL++;
  FAILED.push("uncaught scenario error: " + error);
  finish();
});
"####;
