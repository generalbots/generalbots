#!/usr/bin/env node
"use strict";

/*
 * #3488 — Tasks: the list stays visible, the inspector folds completed steps,
 * pins the first blocked step with its reason/dependencies/next action and
 * previews any change. A stale decision reloads the step and duplicate retries
 * are impossible. Offline contract checks over the committed source.
 *
 * Run: node botui/ui/suite/tests/issue_3488_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const html = read("botui/ui/suite/tasks/tasks.html");
const data = read("botui/ui/suite/tasks/tasks-step-timeline-data.js");
const timeline = read("botui/ui/suite/tasks/tasks-step-timeline.js");
const css = read("botui/ui/suite/tasks/tasks-step-timeline.css");

/* ── List stays visible; inspector in the existing detail pane ─────────── */
check(html.includes('id="task-detail-content"'), "the step inspector uses the existing detail pane");
check(timeline.includes('document.getElementById("task-detail-content")') &&
  timeline.includes("empty.style.display = \"none\""),
  "opening the inspector keeps the task list and reveals the detail pane");
check(html.includes("task-detail-content") && !/position:\s*fixed/.test(css),
  "the inspector is not a blocking full-screen overlay");
check(timeline.includes("gb-task-inspector") && timeline.includes("Close inspector"),
  "the inspector has a named way back");

/* ── Completed steps fold; first blocked step is pinned ────────────────── */
check(timeline.includes('<details class="gb-step-done">') &&
  timeline.includes("Completed steps ({count})"),
  "completed steps fold into one summary");
check(timeline.includes("function render(task, manifest)") && timeline.includes("D.firstBlocked"),
  "the first blocked step is selected for the pinned card");
check(timeline.includes("Reason") && timeline.includes("Dependencies") &&
  timeline.includes("Next allowed action"),
  "the pinned card carries reason, dependencies and the next allowed action");
check(timeline.includes("gb-step-blocked-name") && timeline.includes("gb-step-blocked-actions"),
  "the blocked card is visible and actionable");
check(data.includes("function firstBlocked") && data.includes("isBlocked"),
  "blocked/failed/awaiting statuses are recognised");
check(timeline.includes("What is blocking this step?"), "the pinned card offers the requested question");

/* ── Preview before approve/retry and no duplicate retry ──────────────── */
check(timeline.includes("data-gb-step-preview") && timeline.includes("renderPreview(blocked)"),
  "a preview is required before approve/retry");
check(timeline.includes("Preview change") && timeline.includes("This re-runs the task"),
  "the preview states the effect of the change");
check(timeline.includes("A single-step retry is not available") ||
  timeline.includes("tasks-step-targeted-unsupported"),
  "an unsupported targeted retry is explained instead of faked");
check(timeline.includes("if (STATE.inFlight[taskId])") &&
  timeline.includes("A retry is already running for this step"),
  "a second click cannot start two retries");
check(timeline.includes("STATE.inFlight[taskId] = true") &&
  timeline.includes("STATE.inFlight[taskId] = false"),
  "the in-flight guard is released only after the attempt finishes");

/* ── Stale decision: reload, keep the selection and preserve the note ─── */
check(timeline.includes("function stale()") &&
  timeline.includes("This step changed since you opened it"),
  "a stale snapshot is refused with a clear message");
check(timeline.includes("D.snapshot(STATE.manifest, blocked)") &&
  timeline.includes("D.snapshot(fresh, blockedNow) !== expected"),
  "the decision compares the snapshot it previewed");
check(timeline.includes("stale();") && timeline.includes("load(taskId)"),
  "a stale decision reloads the current step");
check(timeline.includes("sessionStorage.setItem(SELECTION_KEY") &&
  timeline.includes("restoreSelection"),
  "the selected task and step survive a refresh");
check(timeline.includes("details.open = true") && timeline.includes("scrollIntoView"),
  "returning to the selected step reopens its history");
check(timeline.includes("aria-label") && timeline.includes("role=\"alert\""),
  "the stale/duplicate notice is announced");

/* ── Contextual Chat: task + step only, no logs/payloads, no send ─────── */
check(html.includes("/suite/js/entity-chat.js") && html.includes("/suite/css/entity-chat.css"),
  "Tasks uses the shared Assistant panel style");
check(timeline.includes('GBEntityChat.handoff("tasks"') &&
  timeline.includes('"Task {task}, step {step}"'),
  "Chat receives only the task and step reference");
check(!/payload|console\.|logs?\b|manifest\.items/i.test(timeline.split("function askBlocking")[1].split("function onClick")[0]),
  "no logs or payloads travel with the Chat context");
check(timeline.includes("gb-chat-return-context") &&
  timeline.includes('app: "tasks"') && timeline.includes("params: { task: taskId, step: stepId"),
  "the return selection is remembered in memory");
check(timeline.includes("checkAccess: function () { return Boolean(currentTaskId()); }"),
  "access is rechecked before resolving the reference");
check(!/sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(/.test(timeline),
  "the handoff never sends automatically");

/* ── Assistant style, keyboard and inline guidance ────────────────────── */
check(html.includes("tasks-step-timeline.js") && css.includes(".gb-step"),
  "the timeline stylesheet is loaded with the module");
check(!/(^|[^.\w$])alert\s*\(/.test(timeline + data),
  "Tasks uses inline guidance, not blocking alerts");
check(timeline.includes('tabindex="0"') && timeline.includes("data-step-id"),
  "timeline rows are keyboard focusable");
check(timeline.includes("aria-label") && timeline.includes("role=\"status\""),
  "the inspector names its region and status");

/* Runtime proof of the pure step model. */
const sandbox = { window: {} };
sandbox.window.gbT = function (key, fallback) { return fallback || key; };
vm.createContext(sandbox);
vm.runInContext(data, sandbox);
const D = sandbox.window.GBTasksTimelineData;
check(typeof D.firstBlocked === "function", "the step model loads in a plain VM");
check(D.isBlocked("blocked") && D.isBlocked("failed") && D.isBlocked("awaiting"),
  "blocked states include blocked, failed and awaiting");
const steps = D.collectSteps({ items: [{ name: "Run", steps: [
  { name: "one", status: "done" },
  { name: "two", status: "blocked", detail: "Needs approval", depends_on: ["one"] },
  { name: "three", status: "pending" }
] }] });
const blocked = D.firstBlocked(steps, { status: "blocked" }, null);
check(blocked && blocked.name === "two" && blocked.detail === "Needs approval" &&
  blocked.deps[0] === "one", "the first blocked step keeps its reason and dependency");
const snapshot = D.snapshot({ status: "running", completed_steps: 1 }, blocked);
check(D.snapshot({ status: "running", completed_steps: 2 }, blocked) !== snapshot,
  "a changed manifest snapshot is detected as stale");

console.log("issue_3488_offline: " + passed + " checks passed");
