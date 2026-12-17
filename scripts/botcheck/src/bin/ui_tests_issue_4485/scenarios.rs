pub const SCENARIOS: &str = r####"
function assert(condition, message) {
  if (!condition) throw new Error(message || "assertion failed");
}
function eq(actual, expected, message) {
  if (actual !== expected) {
    throw new Error((message || "value mismatch") + ": expected " + expected + ", got " + actual);
  }
}
function taskJson(id, title) {
  return {
    id: id, title: title, status: "todo", priority: "medium",
    start: 1, end: 2, progress: 0, assignee: "", tags: [], depends: []
  };
}
function planJson(title, tasks, id) {
  return JSON.stringify({
    id: id || "default", title: title, tasks: tasks || [], members: [], createdAt: 1
  });
}
function clickListeners(node) {
  return node && node._listeners && node._listeners.click ? node._listeners.click.length : 0;
}
function buttonByText(root, text) {
  var buttons = root.querySelectorAll("button");
  for (var i = 0; i < buttons.length; i++) {
    if (buttons[i].textContent === text) return buttons[i];
  }
  return null;
}
function assertToolbar(m, label) {
  ["newTaskBtn", "aiAssistBtn", "exportBtn", "importBtn"].forEach(function (id) {
    var button = m.root.querySelector("#" + id);
    assert(button, label + " " + id + " exists");
    eq(button.disabled, false, label + " " + id + " enabled");
    eq(clickListeners(button), 1, label + " " + id + " has one click handler");
  });
}

async function scenarioLateInjection() {
  __resetEnv();
  __online = false;
  document.readyState = "complete";
  var m = mountWindow("plan");
  await __flush(12);
  var app = m.app;
  assert(app, "late injection creates a plan instance");
  eq(app.Store.loadState, "ready", "local store loads before any DOMContentLoaded");
  assert(window.PlanStore === app.Store, "PlanStore is exposed");
  assertToolbar(m, "late injection");
  var tabs = m.root.querySelectorAll(".plan-view-tab");
  eq(tabs.length, 3, "three view tabs");
  tabs.forEach(function (tab) { eq(clickListeners(tab), 1, "view tab has one handler"); });
  tabs[1].click();
  eq(app.View.current, "gantt", "Gantt tab switches the view");
  tabs[2].click();
  eq(app.View.current, "list", "List tab switches the view");
  tabs[0].click();
  eq(app.View.current, "kanban", "Kanban tab switches the view");
  m.root.querySelector("#exportBtn").click();
  m.root.querySelector("#importBtn").click();
  var newBtn = m.root.querySelector("#newTaskBtn");
  var before = app.Store.data.tasks.length;
  newBtn.click();
  eq(m.root.querySelectorAll("#f-title").length, 1, "New Task opens exactly one draft");
  eq(app.Store.data.tasks.length, before, "opening the draft adds no task");
  newBtn.click();
  eq(m.root.querySelectorAll("#f-title").length, 1, "rapid second click keeps one draft");
  m.root.querySelector("#plan-newtask-cancel").click();
  eq(m.root.querySelectorAll("#f-title").length, 0, "Cancel closes the draft");
  eq(app.Store.serverState, "unavailable", "failed server contact is marked unavailable");
  var banner = m.root.querySelector("#plan-server-state");
  assert(banner && !banner.hidden, "server unavailable banner is visible");
  assert(banner.textContent.indexOf("Can't reach the server") >= 0, "server banner explains recovery");
  __online = true;
  var retry = buttonByText(banner, "Retry connection");
  assert(retry, "server retry action is present");
  retry.click();
  await __flush(12);
  eq(app.Store.serverState, "ready", "retry restores the server state");
  eq(app.Store.data.id, SERVER_ID, "retry creates the server plan");
  assert(banner.hidden, "server banner hides after recovery");
  eq(__fetchCalls.filter(function (call) { return call.url === "/api/plan"; }).length, 2,
    "initial contact and retry both attempted");
  eq(__winListenerCount(), 0, "late injection adds no window listeners");
  eq(Object.keys(document._listeners || {}).length, 0, "late injection adds no document listeners");
}

async function scenarioDirectOpenAndReopen() {
  __resetEnv();
  __online = true;
  document.readyState = "loading";
  var m = mountWindow("plan", { readyState: "loading" });
  eq(m.app.Store.loadState, "loading", "direct open starts in loading state");
  assert(m.root.querySelector("#plan-empty-state").textContent.indexOf("Loading") >= 0,
    "direct open shows the loading state before DOMContentLoaded");
  assert(window.__gbPlanRuntime.instances.length === 1, "direct open has one instance");
  __winDispatch({ type: "DOMContentLoaded" });
  await __flush(12);
  eq(m.app.Store.loadState, "ready", "direct open bootstraps on DOMContentLoaded");
  assertToolbar(m, "direct open");
  m.root.querySelector("#newTaskBtn").click();
  eq(m.root.querySelectorAll("#f-title").length, 1, "direct open New Task opens one draft");
  m.root.querySelector("#plan-newtask-cancel").click();
  m.app.dispose();
  m.win.remove();
  eq(__winListenerCount("DOMContentLoaded"), 0, "dispose removes DOMContentLoaded listeners");
  for (var cycle = 0; cycle < 3; cycle++) {
    __resetStorageOnly();
    __online = true;
    document.readyState = "complete";
    var next = mountWindow("plan");
    await __flush(10);
    eq(next.app.Store.loadState, "ready", "reopen cycle loads ready");
    assertToolbar(next, "reopen cycle");
    eq(next.app.Store.listeners.length, 2, "reopen cycle keeps two store subscribers");
    next.root.querySelector("#newTaskBtn").click();
    eq(next.root.querySelectorAll("#f-title").length, 1, "reopen cycle opens one draft");
    next.root.querySelector("#plan-newtask-cancel").click();
    next.app.dispose();
    next.win.remove();
    eq(window.__gbPlanRuntime.instances.length, 0, "closing the window leaves no live instance");
    eq(__winListenerCount(), 0, "closing the window leaves no window listeners");
    eq(Object.keys(document._listeners || {}).length, 0, "closing the window leaves no document listeners");
  }
}

function __resetStorageOnly() {
  __lsMap.clear();
  __ssMap.clear();
  __storageWrites.length = 0;
  __fetchCalls.length = 0;
}

async function scenarioTwoWindows() {
  __resetEnv();
  __online = true;
  document.readyState = "complete";
  localStorage.setItem(CACHE_KEY, planJson("Cached", [taskJson("t1", "One"), taskJson("t2", "Two")], SERVER_ID));
  __storageWrites.length = 0;
  var a = mountWindow("plan");
  await __flush(10);
  var b = mountWindow("plan-2");
  await __flush(10);
  assert(a.app && b.app && a.app !== b.app, "two windows have separate instances");
  eq(window.__gbPlanRuntime.instances.length, 2, "two live window instances");
  eq(a.app.Store.listeners.length, 2, "first window has two store subscribers");
  eq(b.app.Store.listeners.length, 2, "second window has two store subscribers");
  eq(a.root.querySelectorAll(".plan-card").length, 2, "first window renders cached tasks");
  eq(b.root.querySelectorAll(".plan-card").length, 2, "second window renders cached tasks");
  assertToolbar(a, "first window");
  assertToolbar(b, "second window");
  b.root.querySelector("#newTaskBtn").click();
  eq(b.root.querySelectorAll("#f-title").length, 1, "second window opens its own draft");
  eq(a.root.querySelectorAll("#f-title").length, 0, "first window modal stays closed");
  b.root.querySelector("#plan-newtask-cancel").click();
  a.root.querySelector("#newTaskBtn").click();
  eq(a.root.querySelectorAll("#f-title").length, 1, "first window opens its own draft");
  eq(b.root.querySelectorAll("#f-title").length, 0, "second window modal stays closed");
  a.root.querySelector("#plan-newtask-cancel").click();
  eq(__winListenerCount(), 0, "two windows add no window listeners");
  eq(Object.keys(document._listeners || {}).length, 0, "two windows add no document listeners");
  b.app.dispose();
  b.win.remove();
  eq(window.__gbPlanRuntime.instances.length, 1, "closing one window keeps the other instance");
  a.root.querySelector("#newTaskBtn").click();
  eq(a.root.querySelectorAll("#f-title").length, 1, "surviving window still opens one draft");
  eq(clickListeners(a.root.querySelector("#newTaskBtn")), 1, "surviving window handler is intact");
  a.root.querySelector("#plan-newtask-cancel").click();
}

async function scenarioStates() {
  __resetEnv();
  __online = true;
  document.readyState = "complete";
  var first = mountWindow("plan");
  await __flush(10);
  eq(first.app.Store.loadState, "ready", "first use is ready");
  eq(first.app.Store.firstUse, true, "first use flag is set");
  var host = first.root.querySelector("#plan-empty-state");
  assert(!host.hidden, "first use state is visible");
  eq(host.dataset.state, "first-use", "first use data-state");
  assert(host.textContent.indexOf("No tasks yet") >= 0, "first use title");
  assert(host.textContent.indexOf("Add your first task") >= 0, "first use body");
  assert(first.root.querySelector("#plan-content").hidden, "first use hides board content");
  assertToolbar(first, "first use");
  first.app.dispose();
  first.win.remove();

  __resetEnv();
  __online = true;
  document.readyState = "complete";
  localStorage.setItem(CACHE_KEY, planJson("Cached", [taskJson("t1", "One")], SERVER_ID));
  __storageWrites.length = 0;
  var cached = mountWindow("plan");
  await __flush(10);
  eq(cached.app.Store.loadState, "ready", "cached plan is ready");
  eq(cached.app.Store.firstUse, false, "cached plan is not first use");
  eq(cached.app.Store.data.title, "Cached", "cached title loads");
  eq(cached.root.querySelectorAll(".plan-card").length, 1, "cached task renders");
  assert(cached.root.querySelector("#plan-empty-state").hidden, "cached plan hides empty state");
  assert(!cached.root.querySelector("#plan-content").hidden, "cached plan shows board");
  eq(__storageWrites.length, 0, "cached plan is not rewritten on load");
  eq(__fetchCalls.length, 0, "cached server plan makes no create request");
  cached.app.dispose();
  cached.win.remove();

  __resetEnv();
  __online = true;
  document.readyState = "complete";
  localStorage.setItem(CACHE_KEY, planJson("Saved empty", [], SERVER_ID));
  __storageWrites.length = 0;
  var savedEmpty = mountWindow("plan");
  await __flush(10);
  eq(savedEmpty.app.Store.loadState, "ready", "saved empty plan is ready");
  eq(savedEmpty.app.Store.firstUse, false, "saved empty plan is not first use");
  var emptyHost = savedEmpty.root.querySelector("#plan-empty-state");
  assert(!emptyHost.hidden, "saved empty state is visible");
  eq(emptyHost.dataset.state, "empty", "saved empty data-state differs from first use");
  assert(emptyHost.textContent.indexOf("No tasks yet") >= 0, "saved empty title");
  assert(emptyHost.textContent.indexOf("This saved plan has no tasks") >= 0, "saved empty body differs");
  savedEmpty.app.dispose();
  savedEmpty.win.remove();

  __resetEnv();
  __online = true;
  document.readyState = "complete";
  var damaged = "{ malformed";
  localStorage.setItem(CACHE_KEY, damaged);
  __storageWrites.length = 0;
  var broken = mountWindow("plan");
  await __flush(10);
  eq(broken.app.Store.loadState, "unreadable", "unreadable local data is detected");
  var brokenHost = broken.root.querySelector("#plan-empty-state");
  assert(!brokenHost.hidden, "unreadable state is visible");
  eq(brokenHost.dataset.state, "unreadable", "unreadable data-state");
  assert(brokenHost.textContent.indexOf("Couldn't read this plan") >= 0, "unreadable title");
  assert(brokenHost.textContent.indexOf("Nothing was overwritten") >= 0, "unreadable copy promises preservation");
  ["newTaskBtn", "aiAssistBtn", "exportBtn", "importBtn"].forEach(function (id) {
    eq(broken.root.querySelector("#" + id).disabled, true, "unreadable disables " + id);
  });
  eq(broken.root.querySelector("#planTitle").disabled, true, "unreadable disables title");
  eq(localStorage.getItem(CACHE_KEY), damaged, "unreadable data stays intact");
  eq(__storageWrites.length, 0, "unreadable data is not rewritten");
  eq(__fetchCalls.length, 0, "unreadable data sends no server request");
  broken.app.dispose();
  broken.win.remove();

  __resetEnv();
  __online = false;
  document.readyState = "complete";
  localStorage.setItem(CACHE_KEY, planJson("Local", [taskJson("t_local", "Local task")], "default"));
  __storageWrites.length = 0;
  var offline = mountWindow("plan");
  await __flush(12);
  eq(offline.app.Store.loadState, "ready", "offline cached plan still loads locally");
  eq(offline.app.Store.data.tasks.length, 1, "offline cached task is preserved");
  eq(offline.root.querySelectorAll(".plan-card").length, 1, "offline cached task renders");
  eq(offline.app.Store.serverState, "unavailable", "offline server state is unavailable");
  var offlineBanner = offline.root.querySelector("#plan-server-state");
  assert(!offlineBanner.hidden, "offline banner is visible");
  eq(offlineBanner.dataset.state, "unavailable", "offline banner data-state");
  assert(offlineBanner.textContent.indexOf("Can't reach the server") >= 0, "offline banner explains local copy");
  var retry = buttonByText(offlineBanner, "Retry connection");
  assert(retry, "offline retry button is present");
  __online = true;
  retry.click();
  await __flush(12);
  eq(offline.app.Store.serverState, "ready", "offline retry recovers server state");
  eq(offline.app.Store.data.id, SERVER_ID, "offline retry stores server plan id");
  assert(offlineBanner.hidden, "offline banner hides after recovery");
  eq(offline.app.Store.data.tasks.length, 1, "offline retry keeps the local task");
  offline.app.dispose();
  offline.win.remove();
}

var __passed = 0;
var __failed = 0;
var __failures = [];
async function __runScenario(name, fn) {
  try {
    await fn();
    __passed += 1;
  } catch (error) {
    __failed += 1;
    __failures.push(name + ": " + (error && (error.stack || error.message) ? (error.stack || error.message) : String(error)));
  }
}
async function __main() {
  await __runScenario("late injection", scenarioLateInjection);
  await __runScenario("direct open and reopen", scenarioDirectOpenAndReopen);
  await __runScenario("two windows", scenarioTwoWindows);
  await __runScenario("states", scenarioStates);
  globalThis.__RESULT__ = JSON.stringify({ pass: __passed, fail: __failed, failed: __failures });
}
__main().catch(function (error) {
  globalThis.__RESULT__ = JSON.stringify({
    pass: __passed, fail: __failed + 1,
    failed: __failures.concat(["main: " + (error && (error.stack || error.message) ? (error.stack || error.message) : String(error))])
  });
});
"####;
