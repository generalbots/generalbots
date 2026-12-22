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
const helper = read("botui/ui/suite/js/entity-chat-goal.js");
assert.match(helper, /chat\.planGoal = planGoal;/);
assert.match(helper, /chat\.attachGoal = attachGoal;/);
const view = read("botui/ui/suite/goals/modules/20b_growth_plan_view.js");
assert.match(view, /window\.GBEntityChat\.planGoal\(question\)/);

console.log("issue 4294 Goals direct chat goal handoff: PASS");
