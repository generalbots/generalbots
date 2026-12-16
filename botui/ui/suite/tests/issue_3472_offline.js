#!/usr/bin/env node
"use strict";

/*
 * #3472 — Vibe run context, split review and guarded deploy, offline contract.
 *
 * Pins the shipped source: a run's output is archived per project and restored
 * on switch, the run context bar sits beside Run with a quick project switcher,
 * the review is a split diff with prev/next and a collapsible output pane whose
 * collapse restores focus, Deploy needs an inline confirmation, and Chat only
 * receives a reviewed context with a snippet opt-in.
 *
 * Run: node botui/ui/suite/tests/issue_3472_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

const runState = read("vibe/run/01_state.js");
const contextBar = read("vibe/vibe-run-context.js");
const review = read("vibe/vibe-run-review.js");
const html = read("partials/vibe.html");

/* 1. A slow run keeps its output under the project that started it. */
assert(/var projectOutputs = \{\}/.test(runState), "each project owns an output slot");
assert(/function snapshotOutput\(projectId\)/.test(runState) &&
    /run: state\.run,/.test(runState) && /events: state\.events\.slice\(\)/.test(runState),
    "snapshot captures the run, its events and its metrics");
assert(/function restoreOutput\(projectId\)/.test(runState) &&
    /state\.events = saved\.events\.slice\(\)/.test(runState), "restore brings back that project's output");
assert(/gb:vibe-project/.test(runState) &&
    /snapshotOutput\(previous\)/.test(runState) && /restoreOutput\(next\)/.test(runState),
    "switching the navigator snapshots the old project and restores the new one");
assert(/\["running", "pending", "awaiting_approval"\]/.test(runState) && /startPolling\(\)/.test(runState),
    "a still-active archived run resumes polling when restored");
assert(/window\.VibeRunArchive = \{\s*snapshot: snapshotOutput,/.test(runState));

/* 2. Project, branch and active file stay visible next to Run. */
assert(/vibeRunQuickProject/.test(contextBar) && /syncQuickProjects/.test(contextBar),
    "the quick switcher mirrors the project select");
assert(/projectName\(\)/.test(contextBar) && /branchName\(\)/.test(contextBar) &&
    /activeFile\(\)/.test(contextBar), "the context line shows project, branch and file");
assert(/vibeRunContext/.test(contextBar) && /vibe-shell-tb-run-group/.test(contextBar),
    "the context bar is mounted beside the Run group");
assert(/vibe-review-run-project/.test(contextBar) && /vibe-review-deploy-project/.test(contextBar),
    "Run and Deploy are labelled as separate actions");

/* 3. Deploy requires an explicit inline confirmation, never a browser alert. */
assert(/function deployConfirmation\(button\)/.test(contextBar) &&
    /button\.dataset\.vibeDeployConfirmed = "1"/.test(contextBar),
    "the deploy button arms a second click");
assert(/vibeDeployConfirm/.test(contextBar) && /row\.remove\(\)/.test(contextBar),
    "the confirmation is inline and removable");
assert(/cancel\.addEventListener\("click", function \(\) \{\s*row\.remove\(\);\s*button\.focus\(\)/.test(contextBar),
    "cancelling returns focus to the Deploy button");
assert(!/window\.alert|window\.confirm/.test(contextBar) && !/window\.alert|window\.confirm/.test(review),
    "no blocking browser dialogs in the review path");

/* 4. Split diff, change navigation and a collapsible output pane. */
assert(/function pairDiff\(diff\)/.test(review) && /left/.test(review) && /right/.test(review),
    "the diff is rendered in two aligned columns");
assert(/vibeReviewNext/.test(review) && /vibeReviewPrev/.test(review) && /function navigate\(/.test(review),
    "next/previous change navigation is wired");
assert(/function toggleCollapse\(/.test(review) && /hadFocus && current/.test(review) &&
    /button\.focus\(\{ preventScroll: true \}\)/.test(review),
    "collapsing restores focus to the collapsed control");
assert(/vibeOutputToggle/.test(review) && /vibeOutputWrap/.test(review), "the output pane collapses");
assert(/vibe-review-recovery/.test(review) && /output is preserved/.test(review),
    "a failed run keeps its output and offers recovery");
assert(/aria-expanded/.test(review), "the collapse state is exposed");

/* 5. Chat gets a reviewed context, opt-in snippet and a live recheck. */
assert(/vibeReviewSnippet/.test(review) && /includeSnippet/.test(review),
    "source snippets are opt-in");
assert(/vibe-review-ask-context/.test(review) && /slug|\.replace\(\/\[\^a-z0-9_\.:-\]\+\/g, "-"\)/.test(review));
assert(/recheck: stillThere/.test(review) && /String\(window\.currentProjectId \|\| ""\) === askedProject/.test(review),
    "access to the project is rechecked when the reference is resolved");
assert(!/execution|execute/.test(review.slice(review.indexOf("function askAboutChange"), review.indexOf("function bindReview"))),
    "Chat only asks; it never runs or deploys");

/* 6. The app loads the modules that implement the above. */
assert(/vibe-run-review\.js/.test(html) && /vibe-run-context\.js/.test(html));
assert(/vibe\/run\/01_state\.js/.test(html) || /run\/01_state\.js/.test(html));

console.log("issue_3472_offline: all checks passed (per-project output, diff review, guarded deploy)");
