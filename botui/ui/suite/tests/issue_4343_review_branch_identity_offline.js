"use strict";
/* #4343 — review identity stays bound to project, branch and selected file,
 * including same filename on another branch, project switches and snippets. */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var ROOT = path.resolve(__dirname, "../../../..");

function parseFtl(locale, name) {
  var text = fs.readFileSync(path.join(ROOT, "botlib/locales", locale, name + ".ftl"), "utf8");
  var entries = {};
  text.split(/\r?\n/).forEach(function (line) {
    if (!line || line.charAt(0) === "#" || line.charAt(0) === " ") return;
    var at = line.indexOf(" = ");
    if (at === -1) return;
    entries[line.slice(0, at).trim()] = line.slice(at + 3).trim();
  });
  return entries;
}

function addIds(doc, ids) {
  ids.forEach(function (id) {
    var el = doc.createElement("div");
    el.id = id;
    doc._ids[id] = el;
  });
}

function makeRun(options) {
  var doc = makeDocument();
  addIds(doc, ["vibeReviewStatus", "vibeReviewBefore", "vibeReviewAfter", "vibeReviewEmpty",
    "vibeReviewFile", "vibeReviewSnippet", "vibeReviewAsk", "vibeRunState",
    "vibeRunOutputText", "vibeRunId", "vibeRunOutcome"]);
  doc.querySelectorAll = function () { return []; };
  doc.querySelector = function () { return null; };
  var mounted = [];
  var apiCalls = [];
  var timers = new Map();
  var timerId = 0;
  var state = {
    project: options.project,
    projectId: options.projectId,
    branch: options.branch,
    file: options.file || "index.html"
  };
  var win = {
    setTimeout: function (callback) { timers.set(++timerId, callback); return timerId; },
    clearTimeout: function (id) { timers.delete(id); }
  };
  var strings = parseFtl(options.locale || "en", "vibe-run-review");
  win.gbT = function (key, fallback, params) {
    var text = Object.prototype.hasOwnProperty.call(strings, key) ? strings[key] : (fallback || key);
    Object.keys(params || {}).forEach(function (name) {
      text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  };
  win.currentProject = state.project;
  win.currentProjectId = state.projectId;
  win.VibeRunContext = {
    projectName: function () { return state.project; },
    projectId: function () { return state.projectId; },
    branchName: function () { return state.branch; },
    activeFile: function () { return state.file; }
  };
  win.vibeApi = function (url) {
    apiCalls.push(url);
    if (url.indexOf("/api/git/status") === 0) {
      return Promise.resolve({
        success: true,
        branch: state.branch,
        files: [{ file: options.reviewedFile || "index.html" }]
      });
    }
    return Promise.resolve({ success: true, diff: options.diffFor(state) });
  };
  win.GBEntityChat = { mount: function (payload) { mounted.push(payload); } };
  new Function("window", "document", "clearTimeout", h.src("vibe/vibe-run-review.js"))(
    win, doc, win.clearTimeout
  );
  return {
    doc: doc,
    review: win.VibeRunReview,
    mounted: mounted,
    apiCalls: apiCalls,
    state: state,
    timers: timers,
    win: win
  };
}

async function settle() {
  for (var i = 0; i < 16; i += 1) await Promise.resolve();
}

function flushTimers(run) {
  var jobs = Array.from(run.timers.values());
  run.timers.clear();
  jobs.forEach(function (fn) { fn(); });
}

function dispatch(run, type) {
  (run.doc._listeners[type] || []).forEach(function (handler) { handler({ type: type, detail: {} }); });
}

test("two websites with index.html on different branches keep distinct identities", async function () {
  var alpha = makeRun({
    project: "Alpha", projectId: "p-alpha", branch: "main",
    reviewedFile: "index.html",
    diffFor: function () { return "@@ -1 +1 @@\n-old-alpha\n+new-alpha\n"; }
  });
  var beta = makeRun({
    project: "Beta", projectId: "p-beta", branch: "release",
    reviewedFile: "index.html",
    diffFor: function () { return "@@ -1 +1 @@\n-old-beta\n+new-beta\n"; }
  });
  alpha.review.load();
  beta.review.load();
  await settle();
  alpha.doc._ids.vibeReviewAsk.click();
  beta.doc._ids.vibeReviewAsk.click();
  assert(alpha.mounted.length === 1 && beta.mounted.length === 1, "both ask dialogs mount");
  var a = alpha.mounted[0];
  var b = beta.mounted[0];
  assert(a.context.indexOf("Alpha") !== -1 && a.context.indexOf("p-alpha") !== -1 &&
    a.context.indexOf("main") !== -1 && a.context.indexOf("index.html") !== -1,
    "Alpha context names its project, id, branch and file: " + a.context);
  assert(b.context.indexOf("Beta") !== -1 && b.context.indexOf("p-beta") !== -1 &&
    b.context.indexOf("release") !== -1 && b.context.indexOf("index.html") !== -1,
    "Beta context names its project, id, branch and file: " + b.context);
  assert(a.context.indexOf("Beta") === -1 && b.context.indexOf("Alpha") === -1,
    "contexts never leak between projects");
  assert(a.entity.projectId === "p-alpha" && a.entity.branch === "main" &&
    b.entity.projectId === "p-beta" && b.entity.branch === "release",
    "handoff carries explicit project and branch identity");
  assert(a.entity.id !== b.entity.id, "same filename on different branches has a distinct entity id");
  assert(alpha.apiCalls.some(function (url) {
    return url.indexOf("/api/git/status") === 0 && url.indexOf("repo=Alpha") !== -1 &&
      url.indexOf("branch=main") !== -1;
  }), "status request pins the selected branch: " + alpha.apiCalls.join(", "));
  assert(beta.apiCalls.some(function (url) {
    return url.indexOf("/api/git/status") === 0 && url.indexOf("repo=Beta") !== -1 &&
      url.indexOf("branch=release") !== -1;
  }), "second website status pins its own branch: " + beta.apiCalls.join(", "));
});

test("branch change reloads the review and invalidates the old draft", async function () {
  var run = makeRun({
    project: "Alpha", projectId: "p-alpha", branch: "main",
    reviewedFile: "index.html",
    diffFor: function (state) {
      return "@@ -1 +1 @@\n-old-" + state.branch + "\n+new-" + state.branch + "\n";
    }
  });
  run.review.load();
  await settle();
  run.doc._ids.vibeReviewAsk.click();
  var oldDraft = run.mounted[0];
  assert(oldDraft.recheck().allowed === true, "draft is valid before branch change");
  run.state.branch = "release";
  dispatch(run, "gb:vibe-branch");
  assert(run.timers.size > 0, "branch change schedules a review reload");
  flushTimers(run);
  await settle();
  var rejected = oldDraft.recheck();
  assert(rejected.allowed === false && rejected.message.indexOf("{ $") === -1,
    "old draft is rejected after branch change");
  run.doc._ids.vibeReviewAsk.click();
  var fresh = run.mounted[run.mounted.length - 1];
  assert(fresh.context.indexOf("release") !== -1 && fresh.context.indexOf("main") === -1,
    "new draft uses the selected branch: " + fresh.context);
  assert(fresh.context.indexOf("new-release") === -1, "branch name alone is not a snippet");
  assert(run.apiCalls.some(function (url) { return url.indexOf("branch=release") !== -1; }),
    "reload requests the selected branch");
});

test("project change after composing forces a context recheck", async function () {
  var run = makeRun({
    project: "Alpha", projectId: "p-alpha", branch: "main",
    reviewedFile: "index.html",
    diffFor: function () { return "@@ -1 +1 @@\n-old\n+new\n"; }
  });
  run.review.load();
  await settle();
  run.doc._ids.vibeReviewSnippet.checked = false;
  run.doc._ids.vibeReviewAsk.click();
  var draft = run.mounted[0];
  assert(draft.recheck().allowed === true, "draft is valid while Alpha is selected");
  run.state.project = "Beta";
  run.state.projectId = "p-beta";
  run.state.branch = "main";
  run.win.currentProject = "Beta";
  run.win.currentProjectId = "p-beta";
  dispatch(run, "gb:vibe-project");
  var verdict = draft.recheck();
  assert(verdict.allowed === false, "composed draft is rejected after the project changes");
  assert(verdict.message === parseFtl("en", "vibe-run-review")["vibe-review-reference-gone"],
    "recheck explains why the draft cannot be sent");
  flushTimers(run);
  await settle();
  assert(run.apiCalls.some(function (url) { return url.indexOf("repo=Beta") !== -1; }),
    "review reloads for the newly selected project");
});

test("snippet opt-out omits code and opt-in includes only the bounded selected change", async function () {
  var longLine = "SELECTED-" + "x".repeat(1200);
  var diff = "@@ -1,2 +1,2 @@\n-first-secret\n+first-new\n context-sep\n-" +
    "second-old\n+" + longLine + "\n";
  var run = makeRun({
    project: "Alpha", projectId: "p-alpha", branch: "main",
    reviewedFile: "index.html",
    diffFor: function () { return diff; }
  });
  run.review.load();
  await settle();
  run.doc._ids.vibeReviewAsk.click();
  var metadataOnly = run.mounted[0].context;
  assert(metadataOnly.indexOf("Alpha") !== -1 && metadataOnly.indexOf("p-alpha") !== -1 &&
    metadataOnly.indexOf("main") !== -1 && metadataOnly.indexOf("index.html") !== -1,
    "metadata context survives when code sharing is off: " + metadataOnly);
  assert(metadataOnly.indexOf("selected change:") === -1 &&
    metadataOnly.indexOf("first-new") === -1 && metadataOnly.indexOf("SECRET") === -1,
    "snippet opt-out includes no code: " + metadataOnly);
  assert(metadataOnly.length <= 240, "metadata context stays bounded");
  run.review.next();
  run.doc._ids.vibeReviewSnippet.checked = true;
  run.doc._ids.vibeReviewAsk.click();
  var withSnippet = run.mounted[run.mounted.length - 1].context;
  assert(withSnippet.indexOf("selected change:") !== -1, "opt-in adds the selected snippet");
  assert(withSnippet.indexOf("first-secret") === -1 && withSnippet.indexOf("first-new") === -1,
    "only the currently selected change is shared");
  assert(withSnippet.indexOf("second-old") !== -1 && withSnippet.indexOf("SELECTED-") !== -1,
    "the selected change is the second row, not a concatenated diff");
  assert(withSnippet.length <= 240, "selected snippet plus metadata stays bounded: " + withSnippet.length);
  assert(withSnippet.indexOf("Alpha") !== -1 && withSnippet.indexOf("p-alpha") !== -1 &&
    withSnippet.indexOf("main") !== -1 && withSnippet.indexOf("index.html") !== -1,
    "snippet opt-in still preserves project, branch and file identity");
  assert(withSnippet.indexOf("{ $") === -1 && withSnippet.indexOf("{project}") === -1,
    "context has no raw localization variables");
});

h.finish();
