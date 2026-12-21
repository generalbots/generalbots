"use strict";
/* #4343 — localized Vibe review strings must receive Fluent parameters. */
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;

function addId(doc, id, tag) {
  var el = doc.createElement(tag || "div");
  el.id = id;
  doc._ids[id] = el;
  return el;
}

function localizedRun(locale) {
  var doc = makeDocument();
  ["vibeReviewStatus", "vibeReviewBefore", "vibeReviewAfter", "vibeReviewEmpty",
    "vibeReviewFile", "vibeReviewSnippet", "vibeReviewAsk", "vibeRunState",
    "vibeRunOutputText", "vibeRunId", "vibeRunOutcome"].forEach(function (id) {
      addId(doc, id);
    });
  doc.querySelectorAll = function () { return []; };
  doc.querySelector = function () { return null; };
  var mounted = [];
  var timers = new Map();
  var timerId = 0;
  var win = {
    setTimeout: function (callback) {
      timers.set(++timerId, callback);
      return timerId;
    },
    clearTimeout: function (id) { timers.delete(id); }
  };
  win.gbT = function (key, fallback, params) {
    var strings = locale === "en" ? {
      "vibe-review-lines": "{ $count } line(s) in the diff",
      "vibe-review-change-count": "Change { $current } of { $total }",
      "vibe-review-state": "State: { $state }",
      "vibe-review-ask-context": "Project: { $project } ({ $projectId }) · Branch: { $branch } · File: { $file }",
      "vibe-review-snippet-context": "selected change: { $code }"
    } : {
      "vibe-review-lines": "{ $count } linha(s) no diff",
      "vibe-review-change-count": "Alteração { $current } de { $total }",
      "vibe-review-state": "Estado: { $state }",
      "vibe-review-ask-context": "Projeto: { $project } ({ $projectId }) · Branch: { $branch } · Arquivo: { $file }",
      "vibe-review-snippet-context": "alteração selecionada: { $code }"
    };
    var text = strings[key] || fallback || key;
    // Match i18n.tOr: localized Fluent messages interpolate in the translator.
    if (!Object.prototype.hasOwnProperty.call(strings, key)) return text;
    Object.keys(params || {}).forEach(function (name) {
      text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  };
  win.currentProject = "Alpha";
  win.currentProjectId = "alpha";
  win.VibeRunContext = {
    projectName: function () { return "Alpha"; },
    projectId: function () { return "alpha"; },
    branchName: function () { return "main"; },
    activeFile: function () { return "index.html"; }
  };
  win.vibeApi = function (path) {
    if (path.indexOf("/api/git/status") === 0) {
      return Promise.resolve({ success: true, files: [{ file: "index.html" }] });
    }
    return Promise.resolve({ success: true, diff: "@@ -1 +1 @@\n-old\n+new\n" });
  };
  win.GBEntityChat = { mount: function (payload) { mounted.push(payload); } };
  new Function("window", "document", "clearTimeout", h.src("vibe/vibe-run-review.js"))(
    win, doc, win.clearTimeout
  );
  return { doc: doc, review: win.VibeRunReview, mounted: mounted, timers: timers };
}

test("Portuguese review strings interpolate count, navigation and Chat context", async function () {
  var run = localizedRun("pt-BR");
  run.review.load();
  for (var job = 0; job < 12; job += 1) await Promise.resolve();
  assert(run.doc._ids.vibeReviewStatus.textContent === "4 linha(s) no diff",
    "line count is interpolated: " + run.doc._ids.vibeReviewStatus.textContent);
  run.review.next();
  assert(run.doc._ids.vibeReviewStatus.textContent === "Alteração 1 de 1",
    "change navigation interpolates its position and total");
  run.doc._ids.vibeReviewAsk.click();
  assert(run.mounted.length === 1, "Ask mounts one Chat draft");
  var context = run.mounted[0].context;
  assert(context.indexOf("Alpha") !== -1 && context.indexOf("alpha") !== -1,
    "context contains selected project and id: " + context);
  assert(context.indexOf("main") !== -1 && context.indexOf("index.html") !== -1,
    "context contains branch and file: " + context);
  assert(context.indexOf("{ $") === -1 && context.indexOf("{project}") === -1,
    "context has no raw Fluent placeholders: " + context);
  assert(run.mounted[0].entity.projectId === "alpha" && run.mounted[0].entity.branch === "main" &&
    run.mounted[0].entity.file === "index.html", "Chat receives explicit selected identities");
  run.doc._ids.vibeRunState.textContent = "RUNNING";
  run.doc._ids.vibeRunId.textContent = "run-1";
  (run.doc._listeners["gb:vibe-run"] || []).forEach(function (handler) { handler(); });
  run.timers.forEach(function (callback) { callback(); });
  assert(run.doc._ids.vibeRunOutputText.textContent.indexOf("Estado: RUNNING") !== -1,
    "output state is translated with its value");
  assert(run.doc._ids.vibeRunOutputText.textContent.indexOf("{ $") === -1,
    "output has no raw Fluent placeholder");
});

test("English fallback and snippet opt-in keep localized variables resolved", async function () {
  var run = localizedRun("en");
  run.doc._ids.vibeReviewSnippet.checked = false;
  run.review.load();
  for (var job = 0; job < 12; job += 1) await Promise.resolve();
  run.doc._ids.vibeReviewAsk.click();
  assert(run.mounted[0].context.indexOf("Project: Alpha (alpha) · Branch: main · File: index.html") !== -1,
    "English fallback preserves the selected context: " + run.mounted[0].context);
  assert(run.mounted[0].context.indexOf("selected change:") === -1, "snippet is omitted by default");
  run.doc._ids.vibeReviewSnippet.checked = true;
  run.doc._ids.vibeReviewAsk.click();
  assert(run.mounted[1].context.indexOf("selected change: old") !== -1 &&
    run.mounted[1].context.indexOf("{ $") === -1, "opt-in adds only resolved selected change text");
});

h.finish();
