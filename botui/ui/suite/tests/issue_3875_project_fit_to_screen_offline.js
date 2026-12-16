"use strict";
/* #3875 — Fit to Screen chooses a scale that actually fits the full date range
 * instead of only resetting the horizontal scroll.
 * Run: node botui/ui/suite/tests/issue_3875_project_fit_to_screen_offline.js */
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function projectSandbox(width) {
  var doc = makeDocument();
  var chart = doc.createElement("div");
  chart.className = "gantt-chart";
  chart.clientWidth = width;
  chart.scrollLeft = 300;
  doc.querySelector = function (selector) { return selector === ".gantt-chart" ? chart : null; };
  var sandbox = makeSandbox(doc);
  sandbox.context.location = { search: "", href: "", pathname: "/" };
  sandbox.context.URLSearchParams = URLSearchParams;
  var chosen = [];
  var alerts = [];
  load("project/project-gantt.js", sandbox);
  load("project/project-state_a.js", sandbox);
  sandbox.context.zoomGantt = function (zoom) { chosen.push(zoom); };
  sandbox.context.projectAlert = function (message) { alerts.push(message); };
  return { context: sandbox.context, chart: chart, chosen: chosen, alerts: alerts };
}

test("Fit to Screen picks a scale whose width fits the long fixture", function () {
  var run = projectSandbox(696);
  run.context.currentTasks = [
    { start_date: "2026-01-01", end_date: "2026-02-10" },
    { start_date: "2026-12-01", end_date: "2026-12-01", milestone: true },
  ];
  run.context.fitGanttToScreen();
  assert(run.chosen.length === 1, "one scale is selected");
  assert(run.chosen[0] === "quarter", "the 335-day range falls back to Quarter (got " + run.chosen[0] + ")");
  var days = run.context.ganttDateRange(run.context.currentTasks).days;
  var px = run.context.GANTT_PX_PER_DAY[run.chosen[0]];
  assert(days * px <= 696, "the chosen scale fits the 696px viewport: " + days + " × " + px + "px");
  assert(run.chart.scrollLeft === 0, "the view returns to the start");
});

test("a short range keeps the finest fitting scale", function () {
  var run = projectSandbox(696);
  run.context.currentTasks = [{ start_date: "2026-01-01", end_date: "2026-01-10" }];
  run.context.fitGanttToScreen();
  assert(run.chosen[0] === "day", "a ten-day range fits at Day (got " + run.chosen[0] + ")");
});

test("an empty project gives a disabled-style explanation, not a fake fit", function () {
  var run = projectSandbox(696);
  run.context.currentTasks = [];
  run.context.fitGanttToScreen();
  assert(run.chosen.length === 0, "no scale is applied without tasks");
  assert(run.alerts.length === 1 && /Load a project with tasks/.test(run.alerts[0]),
    "the empty state explains why Fit did nothing");
  assert(run.chart.scrollLeft === 300, "the existing scroll position is untouched");
});

h.finish();
