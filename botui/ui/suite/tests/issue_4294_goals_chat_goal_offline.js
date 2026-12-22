#!/usr/bin/env node
"use strict";
/*
 * #4294 — direct Goals app must load the shared Chat goal handoff helper so
 * "Plan in Chat" uses GBEntityChat.planGoal instead of falling back unavailable.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/goals/goals.html");
const base = html.indexOf('<script src="/suite/js/entity-chat.js"></script>');
const goal = html.indexOf('<script src="/suite/js/entity-chat-goal.js?v=1"></script>');
assert.ok(base >= 0, "goals loads entity-chat.js");
assert.ok(goal > base, "goals loads entity-chat-goal.js after entity-chat.js");
assert.match(html, /01_state_utils\.js\?v=3/);
assert.match(html, /02_shell\.js\?v=5/);
assert.match(html, /20b_growth_plan_view\.js\?v=2/);
assert.match(html, /20c_growth_plan_draft\.js\?v=2/);
const helper = read("botui/ui/suite/js/entity-chat-goal.js");
assert.match(helper, /chat\.planGoal = planGoal;/);
assert.match(helper, /chat\.attachGoal = attachGoal;/);
const view = read("botui/ui/suite/goals/modules/20b_growth_plan_view.js");
assert.match(view, /window\.GBEntityChat\.planGoal\(question\)/);
const draft = read("botui/ui/suite/goals/modules/20c_growth_plan_draft.js");
assert.match(draft, /includedUnitIds/);
assert.match(draft, /visibleObjectives = \(draft\.objectives \|\| \[\]\)\.filter\(inScope\)/);
assert.match(draft, /visibleContributions = \(draft\.contributions \|\| \[\]\)\.filter\(inScope\)/);
assert.match(view, /G\.status\(""\);/);
const shell = read("botui/ui/suite/goals/modules/02_shell.js");
assert.ok(!/^\s*gbLog\./m.test(shell), "shell must not reference undefined gbLog");

console.log("issue 4294 Goals direct chat goal handoff: PASS");
