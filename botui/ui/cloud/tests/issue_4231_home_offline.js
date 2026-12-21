"use strict";
/* #4231 — Cloud Home leads with deterministic bot identity and create action.
 * Run: node botui/ui/cloud/tests/issue_4231_home_offline.js */
var h = require("../../suite/tests/shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;
var html = fs.readFileSync(path.resolve(__dirname, "../dashboard.html"), "utf8");
var css = fs.readFileSync(path.resolve(__dirname, "../css/cloud-home-first-bot.css"), "utf8");
var home = require("../js/cloud-home-first-bot.js");

test("dashboard loads the lead bot fragment before secondary content", function () {
  var fragment = html.indexOf("/cloud/partials/home/bots");
  assert(fragment >= 0, "dashboard loads the dedicated home fragment");
  assert(fragment < html.indexOf("<!-- STATS -->"), "bot lead precedes dashboard stats");
  assert(/cloud-home-first-bot\.css/.test(html), "dashboard loads scoped home styles");
});

test("home keeps a visible create tile and useful invitation", function () {
  var rendered = home.renderHome({ bots: [{ id: "a", name: "Starter", slug: "starter" }], plan: "free" });
  assert(/class="chfb-new-bot"/.test(rendered), "new bot is a prominent tile");
  assert(/data-chfb-standard-invitation/.test(rendered), "eligible plans receive the Standard invitation");
  assert(/cloud-home-shortcuts|class="chfb-shortcuts-wrap"/.test(rendered), "home includes shortcuts");
});

test("default bot leads regardless of response order", function () {
  var identity = home.identifyBots([
    { id: "z", name: "Later", slug: "later", created_at: "2025-01-02T00:00:00Z" },
    { id: "a", name: "First", slug: "first", is_default_for_branch: true, created_at: "2025-01-03T00:00:00Z" }
  ]);
  assert(identity.lead.id === "a", "server default marker selects the first bot");
});

test("narrow layouts stack lead cards and preserve readable actions", function () {
  assert(/@media \(max-width: 820px\)[\s\S]*?\.chfb-lead-grid\s*\{\s*grid-template-columns:\s*minmax\(0, 1fr\)/.test(css),
    "lead cards stack on narrow screens");
  assert(/@media \(max-width: 420px\)[\s\S]*?\.chfb-standard-actions[\s\S]*?flex-direction:\s*column/.test(css),
    "invitation actions stack on small screens");
});

h.finish();
