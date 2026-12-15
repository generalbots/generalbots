#!/usr/bin/env node
"use strict";

/*
 * #4109 — offline regression for the HR review-progress workflow.
 *
 * The shipped modules (08_review_progress, 08b_review_progress_render,
 * 08c_review_progress_actions) run for real in mini_dom against a stub of the
 * documented /api/hr/reviews contract: roster by stage, private employee input,
 * manager feedback, explicit sharing, acknowledgment separate from agreement,
 * version conflicts that keep the local text, and follow-ups that reopen
 * without touching the completed review. No browser, network or database.
 *
 * Run: node botui/ui/suite/tests/issue_4109_hr_review_progress_offline.js
 */
const fs = require("fs");
const path = require("path");
const { makeHr, flush } = require(path.resolve(__dirname, "lib/issue_4109_hr_review_fixture.js"));

const ROOT = path.resolve(__dirname, "../../../..");
const passed = { count: 0 };
const failed = { count: 0, labels: [] };

function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function check(condition, label) {
  if (condition) { passed.count += 1; console.log("  ok   " + label); }
  else { failed.count += 1; failed.labels.push(label); console.log("  FAIL " + label); }
}
const REVIEW_KEYS = [
  "hr-review-progress-title", "hr-review-progress-hint", "hr-review-roster-title",
  "hr-review-loading", "hr-review-load-error", "hr-review-retry", "hr-review-count",
  "hr-review-empty-cycle", "hr-review-empty-roster", "hr-review-stage-self",
  "hr-review-stage-manager", "hr-review-stage-revision", "hr-review-stage-completed",
  "hr-review-pending-you", "hr-review-employee-id", "hr-review-reviewer",
  "hr-review-reviewer-change", "hr-review-private-restricted", "hr-review-dated-evidence",
  "hr-review-evidence-empty", "hr-review-employee-input", "hr-review-employee-input-hint",
  "hr-review-manager-feedback", "hr-review-manager-feedback-hint", "hr-review-private-draft",
  "hr-review-shared", "hr-review-not-shared", "hr-review-share", "hr-review-share-feedback",
  "hr-review-save-draft", "hr-review-save-feedback", "hr-review-acknowledge",
  "hr-review-agree", "hr-review-disagree", "hr-review-agreement-separate",
  "hr-review-acknowledged", "hr-review-followups", "hr-review-followup-title",
  "hr-review-followup-owner", "hr-review-followup-due", "hr-review-followup-add",
  "hr-review-followup-empty", "hr-review-followup-required", "hr-review-followup-open",
  "hr-review-followup-done", "hr-review-followup-reopen", "hr-review-followup-owned-by",
  "hr-review-followup-due-on", "hr-review-request-revision", "hr-review-finalize",
  "hr-review-saved", "hr-review-stale", "hr-review-interrupted", "hr-review-resume",
  "hr-review-actions-error",
];

async function run() {
  /* Catalog + markup contract */
  REVIEW_KEYS.forEach((key) => {
    const langs = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    const missing = langs.filter((lang) => {
      const text = read("botlib/locales/" + lang + "/ui-apps-runtime.ftl");
      return !new RegExp("^" + key + " = ", "m").test(text);
    });
    check(missing.length === 0, "catalog " + key + " exists in all ten locales");
  });
  const html = read("botui/ui/suite/hr/hr.html");
  check(html.indexOf('data-i18n="hr-review-progress-title"') !== -1 &&
    html.indexOf('id="hrReviewRoster"') !== -1 && html.indexOf('id="hrReviewDetail"') !== -1,
    "the performance panel carries the review roster and inspector");
  check(html.indexOf("08_review_progress.js") !== -1 && html.indexOf("08b_review_progress_render.js") !== -1 &&
    html.indexOf("08c_review_progress_actions.js") !== -1,
    "the review-progress modules load in order");
  check(/id="hrReviewCount"[^>]*role="status"[^>]*aria-live="polite"/.test(html) &&
    /id="hrReviewStatus"[^>]*role="status"[^>]*aria-live="polite"/.test(html),
    "the roster count and status announce changes");
  const css = read("botui/ui/suite/hr/hr-review-progress.css");
  check(/\.hr-review-person\s*\{[^}]*min-height:\s*44px/s.test(css),
    "roster cards keep 44px touch targets");
  check(/@media \(max-width: 900px\)[\s\S]*?\.hr-review-layout\s*\{\s*grid-template-columns:\s*1fr/.test(css),
    "the roster and inspector fold to one column on narrow windows");

  const hr = makeHr(ROOT);
  const { doc, app, api, state } = hr;
  const pure = app.reviewProgress;
  check(pure.isStale(1, 2) && !pure.isStale("2", 2), "versions decide whether a save is stale");
  check(pure.validateFollowUp({ title: "x", owner_email: "a@b" }).ok === false,
    "a follow-up without a date is rejected");
  check(pure.deriveCounters([
    { stage: "completed" }, { stage: "completed" }, { stage: "manager_review" },
  ]).completed === 2, "counters derive from canonical stages");

  doc.dispatchEvent({ type: "DOMContentLoaded" });
  await flush(6);
  await api.reload("ana@example.com");

  /* Roster: identical display names, pending self-assessment, stage grouping */
  check(doc.querySelectorAll("[data-review-key]").length === 2, "the roster lists one row per employee");
  const labels = doc.querySelectorAll(".hr-review-name").map((node) => node.textContent);
  check(labels.length === 2 && labels[0] !== labels[1] && labels.every((label) => label.indexOf("Alex Kim") === 0),
    "two employees sharing a name stay distinguishable by employee id");
  check(labels.every((label) => /Alex Kim · e\d$/.test(label)), "the roster shows the id suffix for duplicate names");
  check(doc.getElementById("hrReviewCount").textContent === "0 of 2 reviews complete",
    "the cycle opens with no completed numerator");
  check(doc.querySelectorAll(".hr-review-pending").length === 1,
    "only the signed-in employee's pending input is marked");
  check(doc.getElementById("hrReviewRoster").textContent.indexOf("Self-assessment") !== -1,
    "the pending self-assessment is grouped under its stage");

  await api.open("e1");
  const detail = doc.getElementById("hrReviewDetail");
  check(detail.textContent.indexOf("Closed the Q3 launch") !== -1 &&
    detail.textContent.indexOf("2026-09-30") !== -1,
    "the person review shows dated evidence");
  const selfField = () => doc.querySelector('[data-review-section="self"]');
  check(!!selfField() && detail.textContent.indexOf("Private draft") !== -1,
    "the employee input renders as a private draft");
  check(detail.innerHTML.indexOf('data-review-action="acknowledge"') === -1,
    "a draft cannot be acknowledged before it is finalized");

  /* Private draft is not visible to the manager before sharing */
  selfField().value = "Draft A";
  doc.querySelector('[data-review-action="save-self"]').click();
  await flush(10);
  check(api.lastPost().body.share === false && api.lastPost().body.text === "Draft A",
    "saving without sharing keeps the draft private");
  await api.reload("casey@example.com");
  await api.open("e1");
  check(doc.getElementById("hrReviewDetail").textContent.indexOf("Draft A") === -1 &&
    doc.getElementById("hrReviewDetail").textContent.indexOf("Not shared yet") !== -1,
    "the reviewer sees the shared state, never the private employee draft");

  /* Explicit sharing promotes the review to manager review */
  await api.reload("ana@example.com");
  await api.open("e1");
  selfField().value = "Goals agreed";
  doc.querySelector('[data-review-share="self"]').checked = true;
  doc.querySelector('[data-review-action="save-self"]').click();
  await flush(10);
  check(api.lastPost().body.share === true, "sharing is an explicit save option");
  check(api.participant("e1").stage === "manager_review", "sharing the input moves the review to manager review");
  check(doc.getElementById("hrReviewRoster").textContent.indexOf("Manager review") !== -1,
    "the roster regroups the shared review by its new stage");
  check(doc.getElementById("hrReviewCount").textContent === "0 of 2 reviews complete",
    "sharing does not count as a completed review");

  /* Simultaneous edit: the stale save keeps local text */
  selfField().value = "Local edit kept";
  api.bump("e1");
  doc.querySelector('[data-review-action="save-self"]').click();
  await flush(10);
  check(doc.querySelector(".hr-review-notice[data-state='stale']") !== null,
    "a stale submission shows the conflict notice");
  check(selfField() && selfField().value === "Local edit kept",
    "a stale submission retains the local text");
  check(doc.getElementById("hrReviewDetail").textContent.indexOf("This review changed elsewhere") !== -1,
    "the conflict explains that the text was kept");

  /* Manager feedback, requested revision and resubmission */
  await api.reload("casey@example.com");
  await api.open("e1");
  const feedbackField = () => doc.querySelector('[data-review-section="feedback"]');
  check(!!feedbackField() && doc.getElementById("hrReviewDetail").textContent.indexOf("Goals agreed") !== -1,
    "the reviewer reads the shared employee input");
  feedbackField().value = "Needs more evidence";
  doc.querySelector('[data-review-share="feedback"]').checked = true;
  doc.querySelector('[data-review-action="save-feedback"]').click();
  await flush(10);
  check(api.lastPost().body.section === "feedback" && api.lastPost().body.share === true,
    "manager feedback saves and shares in one action");
  check(api.participant("e1").stage === "manager_review", "feedback alone does not finalize the review");
  doc.querySelector('[data-review-action="request-revision"]').click();
  await flush(10);
  check(api.participant("e1").stage === "revision_requested" &&
    doc.getElementById("hrReviewDetail").textContent.indexOf("Revision requested") !== -1,
    "the reviewer can request a revision and the stage is visible");

  await api.reload("ana@example.com");
  await api.open("e1");
  selfField().value = "Added the missing evidence";
  doc.querySelector('[data-review-share="self"]').checked = true;
  doc.querySelector('[data-review-action="save-self"]').click();
  await flush(10);
  check(api.participant("e1").stage === "manager_review", "resubmitting sends the review back to the manager");

  /* Finalize, then acknowledgment and agreement stay separate */
  await api.reload("casey@example.com");
  await api.open("e1");
  doc.querySelector('[data-review-action="finalize"]').click();
  await flush(10);
  check(api.participant("e1").stage === "completed", "finalizing completes the review");
  check(doc.getElementById("hrReviewCount").textContent === "1 of 2 reviews complete",
    "one finalized review moves the completed numerator once");

  await api.reload("ana@example.com");
  await api.open("e1");
  const acknowledgedBefore = api.participant("e1").acknowledged_at;
  doc.querySelector('[data-review-action="acknowledge"]').click();
  await flush(10);
  const ackPost = api.lastPost().body;
  check(ackPost.action === "acknowledge" && ackPost.agreement === undefined,
    "acknowledging receipt sends no agreement");
  check(api.participant("e1").agreement === "none" && api.participant("e1").acknowledged_at !== acknowledgedBefore,
    "acknowledging records receipt without setting an agreement");
  doc.querySelector('[data-review-action="disagree"]').click();
  await flush(10);
  check(api.participant("e1").agreement === "disagree" &&
    api.participant("e1").acknowledged_at === "2026-12-15T11:00:00Z",
    "disagreeing later keeps the acknowledgment distinct from agreement");
  check(doc.getElementById("hrReviewCount").textContent === "1 of 2 reviews complete",
    "acknowledgment and agreement do not change the numerator");

  /* Agreed follow-up: no private text copied; reopen leaves the review alone */
  await api.reload("casey@example.com");
  await api.open("e1");
  doc.getElementById("hrReviewFollowUpTitle").value = "Close the audit gap";
  doc.getElementById("hrReviewFollowUpOwner").value = "ana@example.com";
  doc.getElementById("hrReviewFollowUpDue").value = "2027-01-15";
  doc.querySelector('[data-review-action="add-followup"]').click();
  await flush(10);
  const followUpPost = api.lastPost().body;
  check(followUpPost.action === "add_followup" && followUpPost.title === "Close the audit gap" &&
    followUpPost.owner_email === "ana@example.com" && followUpPost.due_date === "2027-01-15",
    "the follow-up carries a goal, an owner and a date");
  check(!Object.prototype.hasOwnProperty.call(followUpPost, "text") &&
    !Object.prototype.hasOwnProperty.call(followUpPost, "feedback"),
    "the follow-up copies no private feedback text");
  check(doc.getElementById("hrReviewDetail").textContent.indexOf("Close the audit gap") !== -1,
    "the agreed follow-up is listed in the inspector");
  const reviewVersion = api.participant("e1").version;
  doc.querySelector('[data-review-action="complete-followup"]').click();
  await flush(10);
  check(state.followups.e1[0].status === "done", "a follow-up can be completed");
  doc.querySelector('[data-review-action="reopen-followup"]').click();
  await flush(10);
  check(state.followups.e1[0].status === "open", "a follow-up can be reopened");
  check(api.participant("e1").version === reviewVersion && api.participant("e1").stage === "completed",
    "reopening a follow-up does not rewrite the completed review");
  check(doc.getElementById("hrReviewCount").textContent === "1 of 2 reviews complete",
    "reopening a follow-up does not change the completed numerator");

  /* Reviewer change through HR */
  await api.reload("hr@example.com");
  await api.open("e2");
  const reviewerSelect = doc.getElementById("hrReviewReviewer");
  check(!!reviewerSelect, "HR can open the reviewer picker");
  reviewerSelect.value = "e1";
  doc.querySelector('[data-review-action="assign-reviewer"]').click();
  await flush(10);
  check(api.participant("e2").reviewer_id === "e1" &&
    api.lastPost().body.action === "assign_reviewer",
    "changing the reviewer records the chosen employee id");

  /* Interrupted save keeps the text and offers a resume */
  await api.reload("bia@example.com");
  await api.open("e2");
  selfField().value = "Unsaved local text";
  api.failSaves(true);
  doc.querySelector('[data-review-action="save-self"]').click();
  await flush(10);
  check(doc.querySelector(".hr-review-notice[data-state='interrupted']") !== null,
    "an interrupted save shows its own state");
  check(selfField() && selfField().value === "Unsaved local text" &&
    doc.querySelector('[data-review-action="resume-save"]') !== null,
    "the interrupted text and a resume action stay in the inspector");
  api.failSaves(false);
  doc.querySelector('[data-review-action="resume-save"]').click();
  await flush(10);
  check(api.lastPost().body.text === "Unsaved local text" && api.lastPost().body.share === false,
    "resuming retries the interrupted save with the same text");
  check(api.participant("e2").self_draft === "Unsaved local text",
    "the resumed save reaches the server");

  /* Empty and loading roster states */
  api.clearCycle();
  await api.reload("ana@example.com");
  check(doc.getElementById("hrReviewRoster").textContent.indexOf("No active review cycle") !== -1,
    "a missing cycle renders the empty cycle state");
  api.restoreCycle();
  await api.reload("ana@example.com");
  app.reviewProgress.state.detailStatus = "loading";
  app.reviewProgress.renderDetail();
  check(doc.getElementById("hrReviewDetail").textContent.indexOf("Loading reviews") !== -1,
    "the inspector renders its own loading state");
  app.reviewProgress.state.detailStatus = "ready";
  app.reviewProgress.renderDetail();
  app.reviewProgress.state.rosterStatus = "loading";
  app.reviewProgress.renderRoster();
  check(doc.getElementById("hrReviewRoster").textContent.indexOf("Loading reviews") !== -1 &&
    doc.getElementById("hrReviewStatus").textContent.indexOf("Loading reviews") !== -1,
    "the loading state is announced in the roster and status region");
  app.reviewProgress.state.rosterStatus = "ready";
  app.reviewProgress.renderRoster();
}

(async function main() {
  await run();
  console.log("\n" + passed.count + " passed, " + failed.count + " failed");
  if (failed.count) {
    failed.labels.forEach((label) => console.log("  FAILED: " + label));
    process.exitCode = 1;
  }
})().catch((error) => {
  console.error(error);
  console.log("\n" + passed.count + " passed, " + (failed.count + 1) + " failed");
  process.exit(1);
});
