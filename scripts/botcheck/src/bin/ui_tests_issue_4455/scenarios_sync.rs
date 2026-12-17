pub const SCENARIOS_SYNC: &str = r####"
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
var loadRuns = function () {};
var loadSessions = function () {};
var apiHandler = function () { return {}; };
api = function (path, options) { return Promise.resolve(apiHandler(path, options)); };
function ev(id, type, tool, success, ts, error) {
  return {
    event_id: id,
    run_id: "run",
    event_type: type,
    tool_name: tool || null,
    use_case: "software_development",
    latency_ms: 1,
    tokens_used: 0,
    estimated_cost: 0,
    success: success !== false,
    error: error || null,
    timestamp: new Date(ts || 0).toISOString(),
    metadata: {}
  };
}
function resetUi() {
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
  state.viewRevision = 0;
  state.pollTimer = null;
  state.tickTimer = null;
  state.teamTimer = null;
  if (typeof eventsRequestSeq === "number") eventsRequestSeq = 0;
  var box = document.getElementById("vibeRunnerLogList");
  box._innerHTML = "";
  box.children = [];
  box.dataset = {};
  box.scrollTop = 0;
  box.scrollHeight = 0;
  box.clientHeight = 0;
  var todo = document.getElementById("vibeTodoList");
  todo._innerHTML = "";
  todo.children = [];
  todo.dataset = {};
}

var devTools = (
  "file/set-title file/read file/write file/replace file/list file/delete file/exists " +
  "shell/run git/status git/log git/diff git/commit git/init git/snapshot-previous " +
  "logs/read logs/list test/run test/list deploy_app domain/bind domain/security " +
  "domain/verify domain/tls publish/project vm/probe vm/restart bot/run-test " +
  "bot/deploy-prod publish/history publish/rollback backup/snapshot backup/export " +
  "backup/list backup/restore db/refresh-dev code/explore code/search code/impact " +
  "classify_intent compile_plan execute_plan create_and_execute browser/navigate " +
  "browser/list browser/close browser/screenshot browser/eval browser/fill browser/click " +
  "issue/create issue/list issue/update canvas/create canvas/list canvas/share " +
  "skill/list skill/apply skill/create web/search web/crawl git/branch git/push git/pr"
).split(" ");
check("fixture list has 63 development tools", devTools.length === 63, "got " + devTools.length);

var fixturePass = 0;
for (var i = 0; i < devTools.length; i++) {
  var tool = devTools[i];
  resetUi();
  state.events = [ev("s-" + i, "tool_call_completed", tool, true, i + 1)];
  renderEventLog();
  renderTodoBoard();
  var line = document.getElementById("vibeRunnerLogList").children[0];
  var todo = document.getElementById("vibeTodoList").innerHTML;
  var okSuccess = !!line &&
    line.innerHTML.indexOf("done " + tool) >= 0 &&
    line.innerHTML.indexOf("failed " + tool) < 0 &&
    todo.indexOf("vibe-todo-item done") >= 0 &&
    todo.indexOf("✓") >= 0;
  if (okSuccess) fixturePass++; else FAILED.push("success fixture " + tool);

  resetUi();
  state.events = [ev("f-" + i, "tool_call_failed", tool, false, i + 1, "boom")];
  renderEventLog();
  renderTodoBoard();
  line = document.getElementById("vibeRunnerLogList").children[0];
  todo = document.getElementById("vibeTodoList").innerHTML;
  var okFailure = !!line &&
    line.innerHTML.indexOf("failed " + tool) >= 0 &&
    line.innerHTML.indexOf("done " + tool) < 0 &&
    todo.indexOf("vibe-todo-item failed") >= 0 &&
    todo.indexOf("vibe-todo-item done") < 0 &&
    todo.indexOf("✓") < 0;
  if (okFailure) fixturePass++; else FAILED.push("failure fixture " + tool);
}
check("126 success/failure fixtures", fixturePass === 126, "only " + fixturePass + "/126");

resetUi();
state.events = [ev("one-fail", "tool_call_failed", "file/write", false, 10, "disk full")];
renderEventLog();
renderTodoBoard();
var oneLine = document.getElementById("vibeRunnerLogList").children[0];
var oneTodo = document.getElementById("vibeTodoList").innerHTML;
check("single failure log reports failure and error", !!oneLine &&
  oneLine.innerHTML.indexOf("failed file/write") >= 0 &&
  oneLine.innerHTML.indexOf("disk full") >= 0, oneLine ? oneLine.innerHTML : "none");
check("single failure task is failed, never done", oneTodo.indexOf("vibe-todo-item failed") >= 0 &&
  oneTodo.indexOf("✓") < 0 && oneTodo.indexOf("vibe-todo-item done") < 0, oneTodo);

resetUi();
var box = document.getElementById("vibeRunnerLogList");
var list39 = [];
for (var n = 1; n <= 39; n++) list39.push(ev("ev-" + n, "tool_call_completed", "file/read", true, n));
state.events = list39.slice();
renderEventLog();
check("39-event baseline renders all rows", box.children.length === 39, "rows=" + box.children.length);
list39.push(ev("ev-40", "tool_call_completed", "file/read", true, 40));
state.events = list39.slice();
renderEventLog();
check("39 to 40 transition keeps the whole window", box.children.length === 40 &&
  box.children[0].getAttribute("data-ev-id") === "ev-1" &&
  box.children[39].getAttribute("data-ev-id") === "ev-40",
  "rows=" + box.children.length);
list39.push(ev("ev-41", "tool_call_failed", "file/write", false, 41, "write failed"));
state.events = list39.slice();
renderEventLog();
var last41 = box.children[box.children.length - 1];
check("40 to 41 transition rolls the window", box.children.length === 40 &&
  box.children[0].getAttribute("data-ev-id") === "ev-2" &&
  last41.getAttribute("data-ev-id") === "ev-41" &&
  last41.innerHTML.indexOf("failed file/write") >= 0,
  last41 ? last41.innerHTML : "none");

resetUi();
box = document.getElementById("vibeRunnerLogList");
var list100 = [];
for (var m = 1; m <= 100; m++) list100.push(ev("ev-" + m, "tool_call_completed", "file/read", true, m));
state.events = list100;
renderEventLog();
check("100 events display the latest 40", box.children.length === 40 &&
  box.children[0].getAttribute("data-ev-id") === "ev-61" &&
  box.children[39].getAttribute("data-ev-id") === "ev-100",
  "first=" + (box.children[0] && box.children[0].getAttribute("data-ev-id")));
list100.push(ev("ev-101", "tool_call_failed", "test/run", false, 101, "test failed"));
state.events = list100;
renderEventLog();
last41 = box.children[box.children.length - 1];
check("100 to 101 same-size window refreshes", box.children.length === 40 &&
  box.children[0].getAttribute("data-ev-id") === "ev-62" &&
  last41.getAttribute("data-ev-id") === "ev-101" &&
  last41.innerHTML.indexOf("failed test/run") >= 0,
  "first=" + (box.children[0] && box.children[0].getAttribute("data-ev-id")) +
  " last=" + (last41 ? last41.innerHTML : "none"));

resetUi();
box = document.getElementById("vibeRunnerLogList");
var replaced = [];
for (var r = 1; r <= 40; r++) replaced.push(ev("rep-" + r, "tool_call_completed", "file/read", true, r));
state.events = replaced.slice();
renderEventLog();
check("same-size replacement baseline is done", box.children[39].innerHTML.indexOf("done file/read") >= 0,
  box.children[39].innerHTML);
replaced[39] = ev("rep-40", "tool_call_completed", "file/read", false, 40, "updated failure");
state.events = replaced.slice();
renderEventLog();
check("same-size updated result refreshes displayed fields", box.children.length === 40 &&
  box.children[39].getAttribute("data-ev-id") === "rep-40" &&
  box.children[39].innerHTML.indexOf("failed file/read") >= 0 &&
  box.children[39].innerHTML.indexOf("updated failure") >= 0,
  box.children[39].innerHTML);

resetUi();
box = document.getElementById("vibeRunnerLogList");
state.events = [
  ev("dup-1", "tool_call_completed", "file/read", true, 1),
  ev("dup-2", "tool_call_completed", "file/write", true, 2),
  ev("dup-1", "tool_call_failed", "file/read", false, 1, "changed")
];
renderEventLog();
check("duplicate delivery is reconciled by event id", box.children.length === 2 &&
  box.children[0].getAttribute("data-ev-id") === "dup-1" &&
  box.children[0].innerHTML.indexOf("failed file/read") >= 0 &&
  box.children[0].innerHTML.indexOf("done file/read") < 0,
  box.children.length ? box.children[0].innerHTML : "none");

resetUi();
box = document.getElementById("vibeRunnerLogList");
state.events = [ev("old", "tool_call_completed", "file/read", true, 1)];
renderEventLog();
renderTodoBoard();
state.events = [];
renderEventLog();
renderTodoBoard();
todo = document.getElementById("vibeTodoList").innerHTML;
check("empty history clears stale log rows", box.children.length === 0 &&
  box.innerHTML.indexOf("vibe-rd-empty") >= 0, box.innerHTML);
check("empty history clears stale tasks", todo.indexOf("file/read") < 0 &&
  todo.indexOf("vibe-rd-empty") >= 0, todo);

resetUi();
box = document.getElementById("vibeRunnerLogList");
box.scrollHeight = 1000;
box.clientHeight = 100;
box.scrollTop = 50;
state.events = [];
for (var s = 1; s <= 5; s++) state.events.push(ev("sc-" + s, "tool_call_completed", "file/read", true, s));
renderEventLog();
check("scroll position is preserved while reading history", box.scrollTop === 50, "scrollTop=" + box.scrollTop);
box.scrollTop = 950;
state.events.push(ev("sc-6", "tool_call_completed", "file/read", true, 6));
renderEventLog();
check("at-bottom log follows the newest event", box.scrollTop === box.scrollHeight,
  "scrollTop=" + box.scrollTop + " height=" + box.scrollHeight);

resetUi();
state.events = [
  ev("o-start", "tool_call_started", "run-tool", true, 1),
  ev("o-ok", "tool_call_completed", "ok-tool", true, 2),
  ev("o-fail", "tool_call_failed", "bad-tool", false, 3, "err"),
  ev("o-skip", "tool_call_skipped", "skip-tool", true, 4),
  ev("o-wait", "approval_requested", "wait-tool", true, 5),
  ev("o-runend", "run_completed", null, true, 6),
  ev("o-runfail", "run_failed", null, false, 7, "failed")
];
renderTodoBoard();
todo = document.getElementById("vibeTodoList").innerHTML;
check("task list preserves active, done, failed, skipped and waiting outcomes",
  todo.indexOf("vibe-todo-item active") >= 0 && todo.indexOf("run-tool") >= 0 &&
  todo.indexOf("vibe-todo-item done") >= 0 && todo.indexOf("ok-tool") >= 0 &&
  todo.indexOf("vibe-todo-item failed") >= 0 && todo.indexOf("bad-tool") >= 0 &&
  todo.indexOf("vibe-todo-item skipped") >= 0 && todo.indexOf("skip-tool") >= 0 &&
  todo.indexOf("vibe-todo-item waiting") >= 0 && todo.indexOf("wait-tool") >= 0, todo);
check("failed task never receives a success icon",
  todo.split("vibe-todo-item failed")[1].split("vibe-todo-item")[0].indexOf("✓") < 0, todo);
check("run lifecycle events are not completed work",
  todo.indexOf("run_completed") < 0 && todo.indexOf("run_failed") < 0, todo);
"####;
