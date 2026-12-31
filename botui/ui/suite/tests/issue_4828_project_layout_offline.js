#!/usr/bin/env node
"use strict";
/*
 * #4828 — offline static/CSS regression for the Project shell layout.
 *
 * `mindfulness.css` gives every `.gb-app` root `flex-direction: column`. The
 * project shell is a sidebar + main + details row; if that generic rule wins
 * (as it did in production), the sidebar consumes the height and collapses
 * `.project-main` / the Gantt chart to 0px, leaving bars unreachable without
 * an inline DOM workaround. This test locks the production CSS override and
 * the height chain down to `.gantt-chart` / bars.
 *
 * Run: node botui/ui/suite/tests/issue_4828_project_layout_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
const stripComments = (source) => source.replace(/\/\*[\s\S]*?\*\//g, "");

function block(source, selector) {
  const start = source.indexOf(selector);
  assert.ok(start >= 0, `missing CSS block ${selector}`);
  const open = source.indexOf("{", start + selector.length - 1);
  assert.ok(open >= 0, `missing opening brace for ${selector}`);
  let depth = 0;
  for (let i = open; i < source.length; i += 1) {
    if (source[i] === "{") depth += 1;
    if (source[i] === "}") {
      depth -= 1;
      if (depth === 0) return source.slice(open + 1, i);
    }
  }
  throw new Error(`unterminated CSS block ${selector}`);
}

function declaration(body, prop) {
  const match = body.match(new RegExp(`(?:^|;)\\s*${prop}\\s*:\\s*([^;]+)`, "i"));
  return match ? match[1].trim() : "";
}

function assertDecl(body, prop, pattern, label) {
  const value = declaration(body, prop);
  assert.ok(pattern.test(value), `${label}: ${prop} is ${JSON.stringify(value)}`);
}

function classSpecificity(selector) {
  return (selector.match(/\./g) || []).length;
}

function testRootOverrideBeatsGenericShell() {
  const layoutProject = stripComments(read("project/project-layout-project.css"));
  const mindfulness = stripComments(read("css/mindfulness.css"));
  const html = read("project/project.html");

  const rootMatch = html.match(/<div\b[^>]*class="[^"]*\bgb-app\b[^"]*\bproject-app\b[^"]*"[^>]*>/);
  assert.ok(rootMatch, "project root carries both gb-app and project-app classes");
  assert.ok(!/\bstyle\s*=/.test(rootMatch[0]), "project root has no inline layout workaround");
  assert.ok(
    html.includes('<link rel="stylesheet" href="/suite/project/project-layout.css?v=5" />'),
    "project.html loads the cache-busted project layout stylesheet"
  );
  assert.ok(
    html.includes('<link rel="stylesheet" href="/suite/project/project-engineering.css?v=2" />'),
    "project.html loads the cache-busted project engineering stylesheet"
  );
  assert.ok(
    read("project/project-layout.css").includes(
      '@import url("/suite/project/project-layout-project.css?v=5");'
    ),
    "project-layout.css imports the cache-busted project shell stylesheet"
  );

  const generic = block(mindfulness, ".gb-app {");
  assertDecl(generic, "flex-direction", /^column$/i, "mindfulness generic app shell");
  assert.ok(
    !/(?:^|\n)\s*\.gb-app\s*\{/.test(layoutProject),
    "project CSS must not globally override every .gb-app shell"
  );

  const projectRoot = block(layoutProject, ".gb-app.project-app {");
  assertDecl(projectRoot, "display", /^flex$/i, "project shell");
  assertDecl(projectRoot, "flex-direction", /^row$/i, "project shell is a row");
  assertDecl(projectRoot, "height", /^100%$/i, "project shell fills the window");
  assertDecl(projectRoot, "min-height", /^0(?:px)?$/i, "project shell can shrink");
  assertDecl(projectRoot, "overflow", /^hidden$/i, "project shell clips overflow");
  assert.ok(
    classSpecificity(".gb-app.project-app") > classSpecificity(".gb-app"),
    "project override outranks the generic .gb-app column rule regardless of load order"
  );
}

function testMainAndGanttHeightChain() {
  const layoutProject = stripComments(read("project/project-layout-project.css"));
  const layout = stripComments(read("project/project-layout.css"));

  const sidebar = block(layoutProject, ".project-sidebar {");
  assertDecl(sidebar, "display", /^flex$/i, "project sidebar");
  assertDecl(sidebar, "flex-direction", /^column$/i, "project sidebar");
  assertDecl(sidebar, "width", /^260px$/i, "project sidebar width");

  const main = block(layoutProject, ".project-main {");
  assertDecl(main, "flex", /^1(?:\s+1\s+0%)?$/i, "project main grows");
  assertDecl(main, "display", /^flex$/i, "project main");
  assertDecl(main, "flex-direction", /^column$/i, "project main stacks header + views");
  assertDecl(main, "min-width", /^0(?:px)?$/i, "project main can shrink horizontally");
  assertDecl(main, "min-height", /^0(?:px)?$/i, "project main can shrink vertically");
  assertDecl(main, "overflow-x", /^hidden$/i, "project main clips horizontal overflow");
  assertDecl(main, "overflow-y", /^auto$/i, "project main scrolls to secondary panels and short-window views");

  const header = block(layoutProject, ".project-header {");
  assertDecl(header, "flex-shrink", /^0$/i, "header keeps its natural height");
  assertDecl(header, "flex-wrap", /^wrap$/i, "header actions wrap in narrow windows");
  assertDecl(header, "min-width", /^0(?:px)?$/i, "header can shrink horizontally");

  const actions = block(layoutProject, ".project-actions {");
  assertDecl(actions, "flex", /^1\s+1\s+100%$/i, "actions take a full wrapped row");
  assertDecl(actions, "flex-wrap", /^wrap$/i, "actions wrap instead of squeezing view tabs");
  assertDecl(actions, "min-width", /^0(?:px)?$/i, "actions can shrink horizontally");

  const viewToggle = block(layoutProject, ".view-toggle {");
  assertDecl(viewToggle, "flex-wrap", /^wrap$/i, "view tabs wrap within narrow main columns");
  assertDecl(viewToggle, "max-width", /^100%$/i, "view tabs never overflow their column");

  const views = block(layoutProject, ".project-views {");
  assertDecl(views, "flex", /^1\s+0\s+360px$/i, "project views fill height with a usable minimum");
  assertDecl(views, "min-height", /^360px$/i, "project views never collapse to 0px");
  assertDecl(views, "overflow", /^hidden$/i, "project views clips overflow");

  for (const selector of [
    ".project-status-panel,",
    ".project-milestone-acceptance,",
    ".project-planning-review,",
    ".project-import-notice",
  ]) {
    assert.ok(layoutProject.includes(selector), `secondary block ${selector} is declared`);
  }
  const secondaryRule = block(
    layoutProject,
    ".project-planning-review,\n.project-status-panel,\n.project-milestone-acceptance,\n.project-import-notice {"
  );
  assertDecl(secondaryRule, "flex-shrink", /^0$/i, "secondary panels keep their natural height");
  const emptyAcceleration = block(layoutProject, ".project-acceleration:empty {");
  assertDecl(emptyAcceleration, "display", /^none$/i, "empty acceleration panel does not steal Gantt space");

  const view = block(layoutProject, ".view-container.active {");
  assertDecl(view, "display", /^flex$/i, "active view");
  assertDecl(view, "flex-direction", /^column$/i, "active view stacks toolbar + content");
  assertDecl(block(layoutProject, ".view-container {"), "height", /^100%$/i, "view fills project views");

  const ganttContainer = block(layout, ".gantt-container {");
  assertDecl(ganttContainer, "flex", /^1(?:\s+1\s+0%)?$/i, "gantt container fills active view");
  assertDecl(ganttContainer, "display", /^flex$/i, "gantt container is a row");
  assertDecl(ganttContainer, "min-height", /^220px$/i, "gantt container keeps a usable minimum height");
  assertDecl(ganttContainer, "overflow", /^hidden$/i, "gantt container clips overflow");

  const engineering = stripComments(read("project/project-engineering.css"));
  const table = block(engineering, "\n.gantt-table {");
  assertDecl(table, "width", /^min\(920px,\s*40%\)$/i, "task sheet leaves room for the Gantt chart");
  assertDecl(table, "min-width", /^112px$/i, "task sheet can shrink inside a narrow project window");
  assertDecl(table, "overflow", /^auto$/i, "task sheet scrolls its own columns");
  assert.ok(
    /@media\s*\(min-width:\s*769px\)\s*\{[\s\S]*?\.gantt-toolbar\.project-command-bar,\s*\.project-tracking-toolbar\s*\{[\s\S]*?flex-wrap:\s*nowrap;[\s\S]*?overflow-x:\s*auto;[\s\S]*?flex-shrink:\s*0;[\s\S]*?scrollbar-width:\s*none;/i.test(engineering),
    "desktop project/tracking toolbars stay compact single-row scrollers"
  );
  assert.ok(
    /\.gantt-toolbar\.project-command-bar \.form-input,[\s\S]*?\.project-tracking-toolbar \.btn-secondary\s*\{[\s\S]*?height:\s*30px;[\s\S]*?min-height:\s*30px;/i.test(engineering),
    "toolbar controls keep a compact fixed height"
  );

  const ganttChart = block(layout, ".gantt-chart {");
  assertDecl(ganttChart, "flex", /^1(?:\s+1\s+0%)?$/i, "gantt chart fills available width");
  assertDecl(ganttChart, "min-width", /^0(?:px)?$/i, "gantt chart can shrink horizontally");
  assertDecl(ganttChart, "overflow", /^auto$/i, "gantt chart scrolls to bars");

  const ganttBody = block(layout, ".gantt-chart-body {");
  assertDecl(ganttBody, "position", /^relative$/i, "gantt bar positioning context");
  assert.ok(/^[1-9]\d*px$/i.test(declaration(ganttBody, "min-height")), "gantt body has usable min-height");

  const ganttBar = block(layout, ".gantt-bar {");
  assertDecl(ganttBar, "position", /^absolute$/i, "gantt bar");
  assert.ok(/^[1-9]\d*px$/i.test(declaration(ganttBar, "height")), "gantt bars have a visible height");
}

function testProjectJsDoesNotInstallLayoutWorkaround() {
  const dir = path.join(SUITE, "project");
  const offending = fs.readdirSync(dir)
    .filter((name) => name.endsWith(".js"))
    .filter((name) => /\bstyle\.flexDirection\s*=/.test(fs.readFileSync(path.join(dir, name), "utf8")));
  assert.deepStrictEqual(offending, [], "project JS must not depend on an inline flexDirection workaround");

  const statusPanel = read("project/project-status-panel.js");
  assert.ok(
    statusPanel.includes("main.appendChild(panel)"),
    "status panel is mounted after the primary project-views canvas"
  );
  assert.ok(
    !/insertBefore\(\s*panel\s*,\s*views\s*\)/.test(statusPanel),
    "status panel must not be inserted above .project-views"
  );

  const milestones = read("project/project-milestones.js");
  assert.ok(
    milestones.includes("main.appendChild(section)"),
    "milestone acceptance panel is mounted after the primary project-views canvas"
  );
  assert.ok(
    !/insertBefore\(\s*section\s*,\s*views\s*\)/.test(milestones),
    "milestone acceptance panel must not be inserted above .project-views"
  );
}

testRootOverrideBeatsGenericShell();
testMainAndGanttHeightChain();
testProjectJsDoesNotInstallLayoutWorkaround();
console.log("PASS #4828 project layout CSS regression");
