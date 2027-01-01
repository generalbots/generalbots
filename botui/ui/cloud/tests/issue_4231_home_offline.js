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

test("Standard invitation requires exactly one organization with an explicit Free plan", function () {
  var fromOrganizations = home.planFromOrganizations;
  assert(fromOrganizations({ organizations: [{ plan: "free" }] }) === "free",
    "a single explicitly Free organization is recognized");
  assert(fromOrganizations({ organizations: [] }) === "",
    "an empty organization list is not treated as Free");
  assert(fromOrganizations({}) === "",
    "a missing organization list is not treated as Free");
  assert(fromOrganizations({ organizations: [{}] }) === "",
    "an organization with a missing plan is unknown");
  assert(fromOrganizations({ organizations: [{ plan: "" }] }) === "",
    "an organization with an empty plan is unknown");
  assert(fromOrganizations({ organizations: [{ plan: "free" }, { plan: "standard" }] }) === "",
    "multiple organizations are ambiguous even when the first is Free");
  assert(!home.standardInvitation(fromOrganizations({ organizations: [{}, { plan: "free" }] })),
    "ambiguous organizations do not produce a Standard invitation");
});

test("default bot leads regardless of response order", function () {
  var identity = home.identifyBots([
    { id: "z", name: "Later", slug: "later", created_at: "2025-01-02T00:00:00Z" },
    { id: "a", name: "First", slug: "first", is_default_for_branch: true, created_at: "2025-01-03T00:00:00Z" }
  ]);
  assert(identity.lead.id === "a", "server default marker selects the first bot");
});

test("paused bots have an explicit state and no launch or copy actions", function () {
  var rendered = home.renderHome({
    bots: [{ id: "paused-id", name: "Paused Bot", slug: "paused", is_active: false }],
    plan: "standard"
  });
  assert(/cloud-home-badge-paused|Paused/.test(rendered), "paused state is visible");
  assert(/cannot be opened right now/.test(rendered), "paused state explains why launch is unavailable");
  assert(!/data-chfb-action="open-first"/.test(rendered), "paused lead has no launch action");
  assert(!/data-chfb-action="copy"/.test(rendered), "paused lead has no copy action");
  assert(!/data-chfb-shortcut="chat"/.test(rendered), "paused lead has no chat shortcut");
});

test("narrow layouts stack lead cards and preserve readable actions", function () {
  assert(/@media \(max-width: 820px\)[\s\S]*?\.chfb-lead-grid\s*\{\s*grid-template-columns:\s*minmax\(0, 1fr\)/.test(css),
    "lead cards stack on narrow screens");
  assert(/@media \(max-width: 420px\)[\s\S]*?\.chfb-lead-grid\s*\{\s*grid-template-columns:\s*repeat\(2,\s*minmax\(0, 1fr\)\)/.test(css),
    "bot and Create remain side by side at phone width");
  assert(/@media \(max-width: 420px\)[\s\S]*?\.chfb-first-bot\s*\{[^}]*min-inline-size:\s*0/.test(css),
    "phone-width bot tile can shrink without pushing Create offscreen");
  assert(/@media \(max-width: 420px\)[\s\S]*?\.chfb-standard-actions[\s\S]*?flex-direction:\s*column/.test(css),
    "invitation actions stack on small screens");
});

test("only explicitly public active bots can be copied", function () {
  var bots = [
    { id: "private", name: "Private", slug: "private", is_public: false, is_default_for_branch: true },
    { id: "unspecified", name: "Unspecified", slug: "unspecified" },
    { id: "public", name: "Public", slug: "public", is_public: true }
  ];
  var rendered = home.renderHome({ bots: bots });
  assert((rendered.match(/data-chfb-action="copy"/g) || []).length === 1, "only one share control");
  assert(rendered.includes('data-chfb-action="copy" data-chfb-bot-id="public"'), "public bot owns it");
  assert(rendered.includes('data-chfb-action="open-first"'), "private owner launch remains available");
  assert(!home.planFromOrganizations({ is_admin: true, organizations: [{ plan: "free" }] }),
    "platform overview does not offer a customer upgrade");
});

test("unready bots cannot be opened or shared even when marked active", function () {
  ["pending", "failed"].forEach(function (status) {
    var rendered = home.renderHome({ bots: [
      { id: "a", slug: "fixture", is_public: true, is_active: true, provisioning_status: status },
      { id: "b", slug: "second", is_public: true, is_active: false, provisioning_status: status }
    ] });
    assert(rendered.includes(status === "pending" ? "Preparing your bot" : "Bot setup failed"), "real status shown");
    assert(!/data-chfb-action="(open-first|open-bot|copy)"/.test(rendered), "no launch or copy");
    assert(!rendered.includes("Open chat"), "no chat shortcut");
    assert(!rendered.includes("Paused"), "provisioning takes precedence over paused");
  });
});

test("a legacy bot without a slug opens by its encoded Suite name", function () {
  var opts = { chatBase: "https://suite.example/", platformDomain: "example" };
  var bot = { name: "UAT Bot & #1", slug: "", is_active: true };
  assert(home.buildChatUrl(bot, opts) === "https://suite.example/chat?bot=UAT%20Bot%20%26%20%231");
  assert(home.buildChatUrl({}, opts) === "");
  assert(home.renderHome({ bots: [bot] }).includes('data-chfb-action="open-first"'));
});

h.finish();
