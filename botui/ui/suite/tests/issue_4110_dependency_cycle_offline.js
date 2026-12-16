#!/usr/bin/env node
"use strict";

/*
 * #4110 — Tasks dependency links must reject self-links, duplicates and
 * cycles, and explain the exact path in reading order before committing.
 *
 * Runs the shipped model with a Design/Build/Review fixture plus the wiring
 * checks for the inspector, the atomic API route and all ten catalogs. No
 * server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4110_dependency_cycle_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const TASKS = path.join(ROOT, "botui/ui/suite/tasks");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function loadModel() {
  const sandbox = {
    console,
    Object,
    Array,
    String,
    Number,
    Boolean,
    window: {
      GBTasksTimelineData: {
        t(key, fallback, params) {
          let text = String(fallback == null ? key : fallback);
          Object.keys(params || {}).forEach((name) => {
            text = text.split("{" + name + "}").join(String(params[name]));
          });
          return text;
        },
      },
    },
  };
  vm.runInNewContext(read("botui/ui/suite/tasks/tasks-dependencies-model.js"), sandbox);
  return sandbox.window.GBTasksDependenciesModel;
}

function loadView(model) {
  const sandbox = {
    console,
    Object,
    Array,
    String,
    Number,
    Boolean,
    window: { GBTasksDependenciesModel: model },
  };
  vm.runInNewContext(read("botui/ui/suite/tasks/tasks-dependencies-view.js"), sandbox);
  return sandbox.window.GBTasksDependenciesView;
}

const M = loadModel();
const tasks = [
  { id: "design", title: "Design", status: "in_progress", dependencies: [] },
  { id: "build", title: "Build", status: "todo", dependencies: ["design"] },
  { id: "review", title: "Review", status: "todo", dependencies: ["build"] },
  { id: "docs", title: "Docs", status: "todo", dependencies: [] },
  { id: "legacy", title: "Legacy", status: "todo", dependencies: [{ id: "design" }] },
  { id: "orphan", title: "Orphan", status: "todo", dependencies: ["ghost"] },
];
const index = M.indexTasks(tasks);

/* ── The canonical path and the proposed edge ─────────────────────────── */
const chain = M.pathFollowingPrerequisites(index, "review", "design");
check(Array.isArray(chain) && chain.join(">") === "review>build>design",
  "review follows build back to design along the prerequisite edges");

const cycle = M.validateAdd(index, "design", [], "review");
check(cycle.ok === false && cycle.code === "cycle",
  "adding review as design's prerequisite is refused as a cycle");
check(cycle.cycle.join(">") === "design>review>build>design",
  "the cycle is returned in reading order, starting at the edited task");
check(M.cycleText(index, cycle.cycle) === "Design \u2192 Review \u2192 Build \u2192 Design",
  "the cycle renders Design → Review → Build → Design");

const validFourth = M.validateAdd(index, "design", [], "docs");
check(validFourth.ok === true,
  "an unrelated fourth prerequisite is accepted after removing the cycle edge");
check(M.validateSet(index, "design", ["review"]).code === "cycle",
  "committing the full proposed set validates the cycle again");
check(M.validateSet(index, "design", ["docs"]).ok === true,
  "a valid full set passes the commit validation");

/* ── Self, duplicate and unavailable links ────────────────────────────── */
check(M.validateAdd(index, "design", [], "design").code === "self",
  "a task cannot be its own prerequisite");
check(M.validateAdd(index, "build", ["design"], "design").code === "duplicate",
  "an existing prerequisite cannot be linked twice");
check(M.validateAdd(index, "design", [], "ghost").code === "unavailable",
  "a candidate outside the visible graph is unavailable");
check(M.validateSet(index, "design", ["design"]).code === "self",
  "the full-set validator also refuses a self link");

/* ── Upstream/downstream are two readings of the same edges ───────────── */
const buildLinks = M.linkModel(index, "build");
check(buildLinks.upstream.length === 1 && buildLinks.upstream[0].id === "design",
  "build lists design as an upstream prerequisite");
check(buildLinks.downstream.some((link) => link.id === "review"),
  "build lists review as a downstream dependent");
const designLinks = M.linkModel(index, "design");
check(designLinks.upstream.length === 0,
  "design has no upstream links in the fixture");
check(designLinks.downstream.map((link) => link.id).sort().join(",") === "build,legacy",
  "both object-shaped and string-shaped edges appear as downstream links");
const orphan = M.linkModel(index, "orphan").upstream[0];
check(orphan.available === false && orphan.title === "",
  "an inaccessible prerequisite is marked unavailable without leaking a name");

/* ── The searchable picker ────────────────────────────────────────────── */
const byTitle = M.searchTasks(index, "design", [], "rev");
check(byTitle.length === 1 && byTitle[0].id === "review",
  "the picker searches titles case-insensitively");
const byId = M.searchTasks(index, "design", [], "doc");
check(byId.length === 1 && byId[0].id === "docs",
  "the picker also matches task ids");
check(M.searchTasks(index, "design", [], "").length === 0,
  "an empty query does not dump the whole task list");
check(M.searchTasks(index, "design", [], "design").every((task) => task.id !== "design"),
  "the edited task is never offered as a candidate");

/* ── Drafts survive navigation and compare as sets ────────────────────── */
check(M.sameSet(["a", "b"], ["b", "a"]) === true, "link order does not make a draft dirty");
check(M.draftCount({ baseline: ["a"], links: ["a", "b"] }) === 1,
  "the draft count reports the unsaved additions");

/* ── Markup: the draft link is visible and the cycle is explained ─────── */
const V = loadView(M);
const draft = {
  links: ["docs"],
  baseline: [],
  query: "rev",
  previewId: "",
  notice: "",
  noticeKind: "",
  saving: false,
};
const markup = V.sectionHtml({
  task: tasks[0],
  draft,
  index,
  dirty: true,
  error: false,
  returnTo: "",
  returnDirty: false,
});
check(markup.includes('data-gb-dep-remove="docs"') && markup.includes("Docs"),
  "an unsaved addition appears in the upstream list with its remove action");
check(markup.includes("Blocked by (upstream)") && markup.includes("Blocks (downstream)"),
  "the editor distinguishes upstream from downstream links");
check(markup.includes("Save dependencies") && !markup.includes("data-gb-dep-save=\"1\" disabled"),
  "a valid dirty draft enables the save action");

const cycleDraft = {
  links: [],
  baseline: [],
  query: "",
  previewId: "review",
  notice: "",
  noticeKind: "",
  saving: false,
};
const cycleMarkup = V.sectionHtml({
  task: tasks[0],
  draft: cycleDraft,
  index,
  dirty: false,
  error: false,
  returnTo: "",
  returnDirty: false,
});
check(cycleMarkup.includes("Design \u2192 Review \u2192 Build \u2192 Design"),
  "the preview shows the proposed cycle before anything is saved");
check(cycleMarkup.includes('data-gb-dep-goto="build"'),
  "the cycle preview navigates to the offending dependency");
check(cycleMarkup.includes('role="alert"'),
  "a cycle preview is announced as an alert");

/* ── Wiring: inspector, controller and atomic route ──────────────────── */
const html = read("botui/ui/suite/tasks/tasks.html");
const timeline = read("botui/ui/suite/tasks/tasks-step-timeline.js");
const controller = read("botui/ui/suite/tasks/tasks-dependencies.js");
const view = read("botui/ui/suite/tasks/tasks-dependencies-view.js");
const css = read("botui/ui/suite/tasks/tasks-dependencies.css");
const route = read("botserver/crates/bottasks/src/task_api/dependencies.rs");
const graph = read("botserver/crates/bottasks/src/task_api/dependency_graph.rs");
const lib = read("botserver/crates/bottasks/src/lib.rs");

check(html.includes("tasks-dependencies-model.js") &&
  html.includes("tasks-dependencies-view.js") &&
  html.includes("tasks-dependencies.js") &&
  html.includes("tasks-dependencies.css"),
  "tasks.html loads the dependency model, view, controller and stylesheet");
check(timeline.includes('id="gb-task-dependencies"') &&
  timeline.includes("GBTasksDependencies.render"),
  "the inspector renders the dependency editor next to the step timeline");
check(timeline.includes('data-task-id="') && timeline.includes("gb-task-inspector"),
  "the inspector exposes the selected task id");
check(controller.includes("/blocked-by") && controller.includes('method: "PUT"'),
  "the controller commits through the dedicated blocked-by route");
check(controller.includes("tasks-dependency-stale") &&
  controller.includes("sameSet(latest.dependencies, draft.baseline)"),
  "a stale graph is detected and the draft is kept for review");
check(controller.includes("tasks-dependency-save-failed") &&
  controller.includes("draft.links = draft.links.filter"),
  "a failed save keeps the draft and drops only a vanished candidate");
check(controller.includes("STATE.returnTo") && view.includes("tasks-dependency-return"),
  "navigating to the offending dependency keeps a way back to the draft");
check(route.includes("pg_advisory_xact_lock") &&
  route.includes("conn.transaction") &&
  route.includes("validate_dependency_set"),
  "the route validates the latest graph inside one locked transaction");
check(route.includes('"dependency_unavailable"') === false &&
  graph.includes('"dependency_unavailable"'),
  "the shared validator names the unavailable refusal");
check(graph.includes('"dependency_cycle"') && graph.indexOf("cycle_from") > 0,
  "the backend refuses cycles and returns the path");
check(lib.includes("/api/tasks/:id/blocked-by") &&
  lib.includes("put(handle_replace_dependencies)"),
  "bottasks registers the blocked-by write route");

/* ── Styles: touch targets and no horizontal overflow ────────────────── */
check(css.includes("min-height: 44px") && css.includes("@media (max-width: 639px)"),
  "the mobile layout gives 44 px targets and stacks the two link columns");
check(css.includes("grid-template-columns: minmax(0, 1fr)") &&
  css.includes("overflow-wrap: anywhere"),
  "long titles wrap instead of widening the page");

/* ── Catalogs: every used key exists in all ten locales ───────────────── */
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const keys = Array.from(new Set(
  (controller.match(/tasks-dependency-[a-z-]+/g) || [])
    .concat(view.match(/tasks-dependency-[a-z-]+/g) || [])
)).sort();
check(keys.length >= 25, "the editor uses the full dependency key set");
locales.forEach((locale) => {
  const catalog = read(`botlib/locales/${locale}/ui-productivity.ftl`);
  keys.forEach((key) => {
    assert.ok(new RegExp(`^${key} = .+`, "m").test(catalog), `${locale}: missing ${key}`);
  });
  check(!/auto-[a-z]/.test(catalog.slice(catalog.indexOf("# #4110"))),
    `${locale}: no auto-generated catalog keys`);
});
const pt = read("botlib/locales/pt-BR/ui-productivity.ftl");
const en = read("botlib/locales/en/ui-productivity.ftl");
check(/tasks-dependency-cycle = .*\{path\}/.test(pt) &&
  /tasks-dependency-cycle = .*\{path\}/.test(en),
  "English and pt-BR keep the {path} placeholder for the cycle message");
check(/tasks-dependency-unavailable-removed = .{80,}/.test(pt),
  "pt-BR carries the long removal notice instead of an English stub");

/* ── Keep this regression inside the file-size contract ──────────────── */
check(fs.readFileSync(__filename, "utf8").split("\n").length < 450,
  "the regression stays under 450 lines");

console.log(`issue_4110_dependency_cycle_offline: ${passed} checks passed`);
