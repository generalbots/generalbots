"use strict";
/* #4343 — localized Vibe review strings must receive Fluent parameters.
 * Run: node botui/ui/suite/tests/issue_4343_vibe_review_placeholders_offline.js */
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function addId(doc, id, tag) {
  var el = doc.createElement(tag || "div");
  el.id = id;
  doc._ids[id] = el;
  return el;
}

function localizedRun() {
  var doc = makeDocument();
  ["vibeReviewStatus", "vibeReviewBefore", "vibeReviewAfter", "vibeReviewEmpty",
    "vibeReviewFile", "vibeReviewSnippet", "vibeReviewAsk", "vibeRunState",
    "vibeRunOutputText", "vibeRunId", "vibeRunOutcome"].forEach(function (id) {
      addId(doc, id);
    });
  doc.querySelectorAll = function () { return []; };
  doc.querySelector = function () { return null; };
  var mounted = [];
  var sandbox = makeSandbox(doc);
  sandbox.context.gbT = function (key, fallback, params) {
    var text = {
      "vibe-review-lines": "{ $count } linha(s) no diff",
      "vibe-review-change-count": "Alteração { $current } de { $total }",
      "vibe-review-state": "Estado: { $state }",
      "vibe-review-ask-context": "Projeto: { $project } ({ $projectId }) · Branch: { $branch } · Arquivo: { $file }"
    }[key] || fallback || key;
    Object.keys(params || {}).forEach(function (name) {
      text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  };
  sandbox.context.window.currentProject = "Alpha";
  sandbox.context.window.currentProjectId = "alpha";
  sandbox.context.window.VibeRunContext = {
    projectName: function () { return "Alpha"; },
    projectId: function () { return "alpha"; },
    branchName: function () { return "main"; },
    activeFile: function () { return "index.html"; }
  };
  sandbox.context.window.vibeApi = function (path) {
    if (path.indexOf("/api/git/status") === 0) {
      return Promise.resolve({ success: true, files: [{ file: "index.html" }] });
    }
    return Promise.resolve({ success: true, diff: "@@ -1 +1 @@\n-old\n+new\n" });
  };
  sandbox.context.window.GBEntityChat = { mount: function (payload) { mounted.push(payload); } };
  load("vibe/vibe-run-review.js", sandbox);
  return { doc: doc, sandbox: sandbox, mounted: mounted };
}

function settle(run) {
  return new Promise(function (resolve) {
    setTimeout(function () {
      h.flush(run.sandbox, 20);
      resolve();
    }, 20);
  });
}

test("Portuguese review strings interpolate count, navigation and Chat context", async function () {
  var run = localizedRun();
  run.sandbox.context.VibeRunReview.load();
  await settle(run);
  await settle(run);
  assert(run.doc._ids.vibeReviewStatus.textContent.indexOf("{") === -1,
    "line count has no raw Fluent placeholder: " + run.doc._ids.vibeReviewStatus.textContent);
  run.doc._ids.vibeReviewAsk.click();
  assert(run.mounted.length === 1, "Ask mounts one Chat draft");
  var context = run.mounted[0].context;
  assert(context.indexOf("Alpha") !== -1 && context.indexOf("alpha") !== -1,
    "context contains selected project and id: " + context);
  assert(context.indexOf("main") !== -1 && context.indexOf("index.html") !== -1,
    "context contains branch and file: " + context);
  assert(context.indexOf("{ $") === -1 && context.indexOf("{project}") === -1,
    "context has no raw Fluent placeholders: " + context);
  run.doc._ids.vibeRunState.textContent = "RUNNING";
  run.doc._ids.vibeRunId.textContent = "run-1";
  (run.doc._listeners["gb:vibe-run"] || []).forEach(function (handler) { handler(); });
  h.flush(run.sandbox, 10);
  assert(run.doc._ids.vibeRunOutputText.textContent.indexOf("Estado: RUNNING") !== -1,
    "output state is translated with its value");
  assert(run.doc._ids.vibeRunOutputText.textContent.indexOf("{ $") === -1,
    "output has no raw Fluent placeholder");
});

h.finish();
