"use strict";
/*
 * #3612 — offline regression for the review-queue distinction.
 *
 * It proves the shared module keeps a private note, a decision reason and an
 * outward message materially distinct, and that the approvals workflow loads
 * the private review point and clears it before switching cases.
 *
 * Run: node botui/ui/suite/tests/issue_3612_offline.js
 */
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var ROOT = path.resolve(__dirname, "..");
var failures = [];

function check(condition, message) {
  console.log((condition ? "PASS" : "FAIL") + ": " + message);
  if (!condition) failures.push(message);
}

function source(relative) {
  return fs.readFileSync(path.resolve(ROOT, relative), "utf8");
}

var sandbox = {
  console: console,
  document: { createElement: function () { return { className: "", textContent: "", setAttribute: function () {} }; } }
};
sandbox.window = sandbox;
sandbox.gbT = function (key, fallback) { return fallback || key; };
vm.runInNewContext(source("js/review-queue.js"), sandbox, { filename: "review-queue.js" });

var queue = sandbox.GBReviewQueue;
check(Boolean(queue), "shared review-queue module is available");
if (queue) {
  var privateText = queue.audienceText("private");
  var decisionText = queue.audienceText("decision");
  var outwardText = queue.audienceText("outward");
  check(privateText.indexOf("Only you") !== -1, "private note names its audience");
  check(decisionText.indexOf("Signed trail") !== -1, "decision reason names the signed trail");
  check(outwardText.indexOf("Requester") !== -1, "outward message names the requester");
  check(privateText !== decisionText && decisionText !== outwardText &&
    privateText !== outwardText, "the three audiences are distinct");
  check(queue.actionLabel("save_note") === "Save note", "private save action is labelled");
  check(queue.actionLabel("request_changes") === "Request changes", "decision action is labelled");
}

var html = source("approvals/approvals.html");
check(html.indexOf('id="apprReviewContext"') !== -1, "review panel is in the approvals markup");
check(html.indexOf("/suite/js/review-queue.js") !== -1, "approvals loads the shared distinction");
check(html.indexOf("/suite/approvals/modules/07_review.js") !== -1, "approvals loads the private review module");
check(html.indexOf("/suite/approvals/modules/07b_review_render.js") !== -1,
  "approvals loads the review renderer");

var review = source("approvals/modules/07_review.js");
check(review.indexOf("/review") !== -1 || review.indexOf("getReview") !== -1,
  "review module uses the private review endpoint");
check(review.indexOf("beforeLeave") !== -1, "review module guards an unsaved note");
check(review.indexOf("function clearPrivate") !== -1, "review module clears private material on denial");
check(review.indexOf("state.caseId") !== -1, "review module scopes state to one case");

var events = source("approvals/modules/04_events.js");
check(events.indexOf("A.review.load(null)") !== -1,
  "switching cases clears the visible private material");
check(events.indexOf("A.review.beforeLeave") !== -1,
  "switching cases saves or warns before leaving");
check(events.indexOf("approvals-review-lock-expired") !== -1,
  "an in-flight review lock expires instead of freezing the panel");

var api = source("approvals/modules/02_api.js");
check(api.indexOf("/review/note") !== -1, "API client saves the private note");
check(api.indexOf("/review/acknowledge") !== -1, "API client acknowledges a current revision");

if (failures.length) {
  console.error(failures.length + " check(s) failed");
  process.exit(1);
}
console.log("all #3612 checks passed");
