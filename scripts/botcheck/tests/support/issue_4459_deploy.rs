pub const DEPLOY_HARNESS: &str = r####"
globalThis.window = globalThis;
globalThis.console = { log: function () {}, warn: function () {}, error: function () {} };
function FakeEl(id) {
  this.id = id || "";
  this.innerHTML = "";
  this.dataset = {};
  this.style = {};
  this.classList = { add: function () {}, remove: function () {} };
  this.addEventListener = function () {};
  this.appendChild = function (child) { return child; };
  this.querySelector = function () { return null; };
}
var __grid = new FakeEl("vibeDeployMain");
var __elements = { vibeDeployMain: __grid };
globalThis.document = {
  getElementById: function (id) { return __elements[id] || null; },
  createElement: function (tag) { return new FakeEl(tag); },
  addEventListener: function () {}
};
globalThis.localStorage = { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} };
globalThis.location = { hostname: "general.test", protocol: "https:" };
globalThis.currentProjectKind = "bot";
globalThis.gbLogError = function () {};
globalThis.setTimeout = function (fn) { __timers.push(fn); return __timers.length; };
globalThis.clearTimeout = function () {};
var __requests = [], __timers = [], __openings = [], __popups = [];
globalThis.GBOpen = {
  popup: function () {
    var popup = { document: { body: { innerHTML: "" } }, location: { href: "" }, closed: false, close: function () { this.closed = true; } };
    __popups.push(popup);
    return popup;
  }
};
globalThis.openSharedApp = function (app, opts) { __openings.push({ app: app, opts: opts }); };
globalThis.VibeDialogs = {
  __deploy: { state: { projects: [], projectId: null, projectName: "", history: [], env: "production" } },
  esc: function (value) { return String(value == null ? "" : value).replace(/&/g, "&amp;").replace(/</g, "&lt;"); },
  el: function (tag) { return new FakeEl(tag); },
  api: function (endpoint, options) {
    var rec = { url: endpoint, options: options || {}, consumed: false };
    rec.promise = new Promise(function (resolve, reject) { rec.resolve = resolve; rec.reject = reject; });
    __requests.push(rec);
    return rec.promise;
  }
};
function flush(rounds) {
  var promise = Promise.resolve();
  for (var i = 0; i < (rounds || 10); i += 1) promise = promise.then(function () {});
  return promise;
}
function reset() {
  __requests = [];
  __timers = [];
  __openings = [];
  __popups = [];
  __grid.innerHTML = "";
  VibeDialogs.__deploy.state = { projects: [], projectId: null, projectName: "", history: [], env: "production" };
  currentProjectKind = "bot";
}
function setup(projects, id, kind) {
  var M = VibeDialogs.__deploy;
  M.state.projects = projects;
  M.state.projectId = id;
  M.state.projectName = "";
  currentProjectKind = kind;
}
function take(part, method) {
  for (var i = 0; i < __requests.length; i += 1) {
    var rec = __requests[i];
    if (!rec.consumed && rec.url.indexOf(part) !== -1 && (!method || (rec.options && rec.options.method === method))) {
      rec.consumed = true;
      return rec;
    }
  }
  return null;
}
async function startRun(expectedId, runId) {
  VibeDialogs.__deploy.deployPipeline();
  var start = take("/api/vibe/run", "POST");
  if (!start || !start.options.body || start.options.body.project_id !== expectedId) {
    throw new Error("pipeline did not start for " + expectedId);
  }
  start.resolve({ success: true, run_id: runId, release: "rel-" + runId });
  await flush(4);
  var poll = take("/api/vibe/run/" + runId);
  if (!poll) throw new Error("run was not polled: " + runId);
  return poll;
}
"####;

pub const DEPLOY_SCENARIO: &str = r####"
(async function () {
  var failures = [];
  function check(condition, label) { if (!condition) failures.push(label); }
  function touchesBeta() {
    return __requests.some(function (rec) { return rec.url.indexOf("/projects/B/") !== -1; });
  }
  try {
    reset();
    setup([{ id: "A", name: "Alpha" }, { id: "B", name: "Beta" }], "A", "bot");
    var M = VibeDialogs.__deploy;
    var poll = await startRun("A", "rA");
    M.state.projectId = "B";
    M.state.projectName = "Beta";
    currentProjectKind = "app";
    poll.resolve({ state: "completed" });
    await flush(6);
    var promoteA = take("/api/vibe/projects/A/bot/deploy-prod", "POST");
    check(!!promoteA, "Alpha completion promotes Alpha, not viewed Beta");
    check(!touchesBeta(), "no request touches Beta during Alpha completion");
    if (promoteA) { promoteA.resolve({ success: true }); await flush(4); }
    check(__openings.length === 1 && __openings[0].opts && __openings[0].opts.bot === "alpha" &&
      __openings[0].opts.botEnv === "production", "Alpha chat opens for alpha production");
    check(!__openings.some(function (entry) { return entry.opts && entry.opts.bot === "beta"; }),
      "no navigation opens Beta");
    check(__grid.innerHTML.indexOf("Promotion complete for") !== -1 && __grid.innerHTML.indexOf("Alpha") !== -1,
      "success state names Alpha promotion");

    reset();
    setup([{ id: "A", name: "Alpha" }], "A", "app");
    poll = await startRun("A", "rApp");
    M.state.projectId = "B";
    M.state.projectName = "Beta";
    poll.resolve({ state: "completed" });
    await flush(6);
    var previewA = take("/api/vibe/projects/A/preview?env=production");
    check(!!previewA, "App completion reads Alpha preview endpoint");
    check(!touchesBeta(), "no app action targets Beta");
    if (previewA) { previewA.resolve({ preview_url: "https://alpha.general.test/" }); await flush(4); }
    check(__popups.length === 1 && __popups[0].location.href === "https://alpha.general.test/",
      "app completion opens Alpha live URL");
    check(__grid.innerHTML.indexOf("Alpha") !== -1, "app completion status names Alpha");

    reset();
    setup([{ id: "A", name: "Alpha" }], "A", "bot");
    poll = await startRun("A", "rCancel");
    M.state.projectId = "B";
    poll.resolve({ state: "cancelled" });
    await flush(6);
    check(!take("/api/vibe/projects/A/bot/deploy-prod", "POST"), "cancelled run promotes nothing");
    check(__openings.length === 0, "cancelled run opens no chat");
    check(__grid.innerHTML.indexOf("cancelled") !== -1 && __grid.innerHTML.indexOf("Alpha") !== -1,
      "cancelled status names the run project");

    reset();
    setup([{ id: "A", name: "Alpha" }], "A", "bot");
    poll = await startRun("A", "rDup");
    M.state.projectId = "B";
    M.waitDeployFinished("rDup", 0, { projectId: "A", projectName: "Alpha", kind: "bot", env: "production" });
    var secondPoll = take("/api/vibe/run/rDup");
    check(!!secondPoll, "duplicate callback starts a second poll");
    poll.resolve({ state: "completed" });
    if (secondPoll) secondPoll.resolve({ state: "completed" });
    await flush(8);
    var promotes = __requests.filter(function (rec) {
      return rec.options && rec.options.method === "POST" &&
        rec.url.indexOf("/api/vibe/projects/A/bot/deploy-prod") !== -1;
    });
    check(promotes.length === 1, "duplicate completion callbacks promote exactly once");
    if (promotes.length) { promotes[0].resolve({ success: true }); await flush(4); }
    check(__openings.length === 1, "duplicate completion callbacks open one chat");

    reset();
    setup([{ id: "A", name: "Alpha" }], "A", "bot");
    M.waitDeployFinished("rSlow", 121, { projectId: "A", projectName: "Alpha", kind: "bot", env: "production" });
    check(__requests.length === 0, "monitoring timeout does not restart the pipeline");
    check(__grid.innerHTML.indexOf("rSlow") !== -1 && __grid.innerHTML.indexOf("still running") !== -1,
      "timeout keeps the run reference");
    M.state.projectId = "B";
    M.resumeDeployment();
    var resumePoll = take("/api/vibe/run/rSlow");
    check(!!resumePoll, "resume polls the original run id");
    if (resumePoll) { resumePoll.resolve({ state: "completed" }); await flush(6); }
    var resumedPromote = take("/api/vibe/projects/A/bot/deploy-prod", "POST");
    check(!!resumedPromote, "resume promotes the stored destination even while B is viewed");
    if (resumedPromote) { resumedPromote.resolve({ success: true }); await flush(4); }
    check(__openings.length === 1 && __openings[0].opts && __openings[0].opts.bot === "alpha",
      "resume opens Alpha chat");
  } catch (error) {
    failures.push("exception: " + (error && error.message ? error.message : error));
  }
  globalThis.__RESULT__ = JSON.stringify({ failures: failures });
})();
"####;
