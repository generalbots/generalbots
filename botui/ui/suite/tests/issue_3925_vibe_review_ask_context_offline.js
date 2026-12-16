"use strict";
/* #3925 — Ask about this change builds its Chat draft from the reviewed file,
 * not from an unrelated shared-Editor selection.
 * Run: node botui/ui/suite/tests/issue_3925_vibe_review_ask_context_offline.js */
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

function reviewSandbox() {
  var doc = makeDocument();
  ["vibeReviewStatus", "vibeReviewBefore", "vibeReviewAfter", "vibeReviewEmpty",
    "vibeReviewFile", "vibeReviewSnippet", "vibeReviewAsk"].forEach(function (id) { addId(doc, id); });
  doc.querySelectorAll = function () { return []; };
  doc.querySelector = function () { return null; };

  var mounted = [];
  var apiCalls = [];
  var sandbox = makeSandbox(doc);
  sandbox.context.window.currentProject = "Alpha";
  sandbox.context.window.currentProjectId = "alpha";
  sandbox.context.window.VibeRunContext = {
    projectName: function () { return "Alpha"; },
    projectId: function () { return "alpha"; },
    branchName: function () { return "main"; },
    activeFile: function () { return "src/other.js"; },
  };
  sandbox.context.window.vibeApi = function (path) {
    apiCalls.push(path);
    if (path.indexOf("/api/git/status") === 0) {
      return Promise.resolve({
        success: true,
        files: [{ file: "docs/a.txt" }, { file: "docs/b.txt" }],
      });
    }
    return Promise.resolve({
      success: true,
      diff: "@@ -1 +1 @@\n-old line\n+new line\n",
    });
  };
  sandbox.context.window.GBEntityChat = {
    mount: function (payload) { mounted.push(payload); },
  };
  load("vibe/vibe-run-review.js", sandbox);
  return { doc: doc, sandbox: sandbox, mounted: mounted, apiCalls: apiCalls };
}

function settle() {
  return new Promise(function (resolve) { setTimeout(resolve, 30); });
}

test("Ask uses the first reviewed changed file even when another file is active", async function () {
  var run = reviewSandbox();
  run.sandbox.context.VibeRunReview.load();
  await settle();
  await settle();
  assert(run.mounted.length === 0, "loading the review sends no message");
  assert(run.doc._ids["vibeReviewFile"].textContent.indexOf("docs/a.txt") !== -1,
    "the header names the reviewed file (got " + run.doc._ids["vibeReviewFile"].textContent + ")");

  run.doc._ids["vibeReviewAsk"].click();
  assert(run.mounted.length === 1, "Ask mounts one Chat draft");
  var payload = run.mounted[0];
  assert(payload.context.indexOf("docs/a.txt") !== -1,
    "the draft names docs/a.txt (got " + payload.context + ")");
  assert(payload.context.indexOf("No file selected") === -1, "the draft is not file-less");
  assert(payload.context.indexOf("src/other.js") === -1,
    "the draft does not borrow the unrelated Editor tab");
  assert(payload.context.indexOf("Alpha") !== -1 && payload.context.indexOf("main") !== -1,
    "the draft names the reviewed project and branch");
  assert(payload.entity.name === "docs/a.txt", "the Chat entity carries the reviewed file");
});

test("snippet context is added only on opt-in", async function () {
  var run = reviewSandbox();
  run.sandbox.context.VibeRunReview.load();
  await settle();
  await settle();

  run.doc._ids["vibeReviewSnippet"].checked = false;
  run.doc._ids["vibeReviewAsk"].click();
  assert(run.mounted[0].context.indexOf("selected change:") === -1,
    "snippet off keeps the draft free of source text");

  run.doc._ids["vibeReviewSnippet"].checked = true;
  run.doc._ids["vibeReviewAsk"].click();
  assert(run.mounted[1].context.indexOf("selected change:") !== -1,
    "snippet on adds the selected change");
  assert(run.mounted[1].context.indexOf("new line") !== -1, "the selected line is the snippet");
});

h.finish();
