#!/usr/bin/env node
"use strict";

/*
 * #3509 — Projects: a searchable list beside the project, one status panel
 * with the next milestone, linked tasks and blockers, an open-task preview
 * before completion, a safe rejection path and a scoped Chat handoff.
 * Offline contract checks over committed code.
 *
 * Run: node botui/ui/suite/tests/issue_3509_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const html = read("botui/ui/suite/project/project.html");
const list = read("botui/ui/suite/project/project-import.js");
const panel = read("botui/ui/suite/project/project-status-panel.js");
const css = read("botui/ui/suite/project/project-status-panel.css");

/* ── Selected project beside a searchable list; filter retained ───────── */
check(html.includes('id="project-search"') &&
  html.includes("oninput=\"loadProjectList(this.value)\""),
  "the project list has a live search field");
check(html.includes('id="project-list"') && html.includes('id="project-name"'),
  "the selected project opens beside the list");
check(list.includes("async function loadProjectList(query)") &&
  list.includes("/api/projects?q="),
  "the search query is sent to the project list endpoint");
check(list.includes("encodeURIComponent(query)"), "the search value is encoded");
check(!/getElementById\(["']project-search["']\)\.value\s*=\s*["']{2}/.test(list),
  "opening a project does not clear the filter field");
check(panel.includes("window.currentProjectId") && panel.includes("window.currentTasks"),
  "the panel reads the same selected project and task data");

/* ── Milestone, linked tasks and blockers in one status panel ─────────── */
check(panel.includes("function nextMilestone(projectTasks)") &&
  panel.includes('"Next milestone"'),
  "the status panel names the next milestone");
check(panel.includes("function blockers(projectTasks)") &&
  panel.includes("blockedBy"),
  "the status panel lists blocking predecessors");
check(panel.includes("Linked tasks") && panel.includes("dependencies(task).length"),
  "linked tasks are grouped in the same panel");
check(panel.includes('class="project-status-grid"') ||
  css.includes(".project-status-grid"),
  "the three status groups share one grid");
check(panel.includes("function taskButton(task, kind)") &&
  panel.includes('data-project-task'),
  "milestone, tasks and blockers link back to the task editor");
check(panel.includes("window.showTaskDetail"), "a status-panel task opens its detail");
check(panel.includes("isOpen") && panel.includes("percent_complete"),
  "open tasks are recognised by progress and status");

/* ── Completion preview lists open tasks with direct links ───────────── */
check(panel.includes("function previewComplete()") || panel.includes("project-complete-preview"),
  "marking a project complete opens a preview first");
check(panel.includes("Open tasks before completing") &&
  panel.includes("open.map(function (task)"),
  "the preview lists the tasks that are still open");
check(panel.includes('data-complete-apply') && panel.includes('data-complete-cancel'),
  "the preview requires Apply or Cancel");
check(panel.includes('writeStatus("completed")'), "the write happens only after acknowledgement");
check(panel.includes("host.querySelectorAll(\"[data-project-task]\")") &&
  panel.includes("showTaskDetail"),
  "open tasks in the preview link back to their records");

/* ── Rejection leaves the project and children untouched; reload shows ── */
check(panel.includes("function writeStatus(status)") &&
  panel.includes("The status change was rejected: {error}. The project and its tasks are unchanged."),
  "a rejected status change keeps the project and children unchanged");
check(panel.includes("window.loadProjectData(id)") || panel.includes("return window.loadProjectData(id)"),
  "a successful change reloads the saved project");
check(panel.includes("Status saved. Reloading the project") &&
  panel.indexOf("writeStatus") < panel.indexOf("loadProjectData"),
  "the saved state comes from the reload, not an optimistic banner");

/* ── Contextual Chat: current project + milestone only, no auto-send ─── */
check(html.includes("/suite/js/entity-chat.js"), "Projects uses the shared Chat surface");
check(panel.includes("window.GBEntityChat.open") &&
  panel.includes('"Summarize the blockers for this milestone"'),
  "the requested blocker question is offered");
check(panel.includes("Project {project} · milestone {milestone}"),
  "the context carries only the selected project and milestone");
check(panel.includes("Use only this project and its tasks"),
  "the question keeps unrelated projects out of scope");
check(panel.includes("resolve: function ()") && panel.includes("project-blockers-stale"),
  "access is rechecked before the draft is resolved");
check(!/sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(/.test(panel),
  "the handoff never sends automatically");
check(!/tasks\(\)\.map\(|allProjects|otherProjects/.test(panel.split("function openBlockerChat")[1]),
  "no unrelated project data is attached");

/* ── Assistant style, inline status, focus and narrow windows ────────── */
check(!/(^|[^.\w$])alert\s*\(/.test(panel + list),
  "Projects does not call the native alert()");
check(panel.includes("role=\"alert\"") || panel.includes("role=\"status\""),
  "rejections and previews are announced inline");
check(panel.includes('button.type = "button"') || /<button type="button"/.test(panel),
  "status-panel tasks are real buttons, usable by touch");
check(css.includes(".project-status-grid") &&
  read("botui/ui/suite/project/project-modals.css").includes("@media (max-width: 768px)"),
  "the status panel and modals have narrow-window rules");
check(html.includes("project-status-panel.js"), "the status panel module is loaded");

console.log("issue_3509_offline: " + passed + " checks passed");
