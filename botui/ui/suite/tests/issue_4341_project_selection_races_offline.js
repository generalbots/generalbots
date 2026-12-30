"use strict";
/* #4341 — newly created and restored project identity must survive async list
 * and branch responses, while toolbar actions wait for branch identity. */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");
var ROOT = path.resolve(__dirname, "../../../..");
var projects = fs.readFileSync(path.join(ROOT, "botui/ui/suite/vibe/agents/02_projects.js"), "utf8");
var controls = fs.readFileSync(path.join(ROOT, "botui/ui/suite/vibe/vibe-shell/toolbar/03_controls.js"), "utf8");
var creator = fs.readFileSync(path.join(ROOT, "botui/ui/suite/vibe/vibe-new-project.js"), "utf8");
var build = fs.readFileSync(path.join(ROOT, "botui/ui/suite/vibe/vibe-shell/toolbar/05_build.js"), "utf8");
var test = h.test, assert = h.assert;

test("creation reconciles canonical project through shared selector and blocks actions until branches load", function () {
  assert(creator.indexOf("reconcileCreatedProject(canonical)") !== -1,
    "created project is registered with toolbar before selection");
  assert(creator.indexOf('applyProjectSelection(canonical, true, { source: "create" })') !== -1,
    "creation uses the normal canonical selection path");
  assert(controls.indexOf("function selectionReady()") !== -1 &&
    controls.indexOf("!branch || branch.disabled || !branch.value") !== -1,
    "target actions require a resolved branch");
  assert(build.indexOf("selectionReady()") !== -1,
    "toolbar command readiness is tied to canonical selection");
});

test("late project-list response cannot replace a newer selection", function () {
  assert(projects.indexOf("var sequence = ++vibeProjectsLoadSequence") !== -1,
    "project list requests carry an increasing generation");
  assert(projects.indexOf("if (sequence !== vibeProjectsLoadSequence) return") !== -1,
    "stale project list response is discarded");
  assert(creator.indexOf('source: "create"') !== -1,
    "selection event records creation source for reconciliation");
});

test("slow branch response for prior project cannot overwrite history-restored selection", function () {
  assert(controls.indexOf("var request = { project: String(pid || \"\"), sequence: ++branchLoadSequence }") !== -1,
    "branch request captures project and sequence");
  assert(controls.indexOf("request.sequence !== branchLoadSequence || request.project !== String(S.projectId() || \"\")") !== -1,
    "both success and failure paths verify current project and request generation");
  assert(projects.indexOf("applyProjectSelection(preferred || projects[0], true, { source: \"list\" })") !== -1,
    "history preference is applied from the canonical loaded project row");
  assert(controls.indexOf("syncQuickProjectsExternal()") !== -1,
    "project transitions resynchronize quick selector");
});

test("selection clears environment left by the previous project", function () {
  assert(projects.indexOf("window.vibeEnvironment = env;\n    window.currentEnvironment = env;") !== -1,
    "both environment aliases are replaced even when the selected project has no environment");
});

h.finish();
