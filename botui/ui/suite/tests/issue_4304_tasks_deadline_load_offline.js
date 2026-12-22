#!/usr/bin/env node
"use strict";
/*
 * #4304 — the step-timeline module replaces window.loadTaskDetails; it must
 * still load the deadline follow-up section so reply/ETA/blocker controls
 * render for the selected task.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const timeline = read("botui/ui/suite/tasks/tasks-step-timeline.js");
assert.match(timeline, /window\.loadTaskDetails = load;/);
const loadFn = timeline.match(/function load\(taskId\) \{[\s\S]*?if \(STATE\.taskId/);
assert.ok(loadFn, "timeline load function present");
assert.match(loadFn[0], /window\.GBTasksDeadlineResponse\.load\(taskId\)/,
  "timeline load must delegate to the deadline response loader (#4304)");

const html = read("botui/ui/suite/tasks/tasks.html");
assert.match(html, /tasks-step-timeline\.js\?v=2/);
assert.match(html, /id="task-deadline-section"/);
assert.match(read("botui/ui/suite/tasks/tasks-deadline-response.js"),
  /window\.GBTasksDeadlineResponse = \{\s*load: load,/);

console.log("issue 4304 Tasks deadline follow-up load: PASS");
