"use strict";
/* #3686 — Campaigns and Social keep their header, tabs and layout inside a
 * narrow app window by following the app container, not the viewport.
 * Run: node botui/ui/suite/tests/issue_3686_narrow_offline.js */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;
var campaigns = fs.readFileSync(path.resolve(__dirname, "../campaigns/campaigns-studio.css"), "utf8");
var social = fs.readFileSync(path.resolve(__dirname, "../social/social-composer.css"), "utf8");

test("the campaign header follows the campaign container", function () {
  assert(/\[data-gb-app="campaigns"\]\s*\{\s*container:\s*campaigns-content/.test(campaigns),
    "Campaigns is a named container");
  assert(/@container campaigns-content \(max-width: 720px\)[\s\S]*?\.xrm-header\s*\{[^}]*flex-wrap:\s*wrap/.test(campaigns),
    "the campaign header wraps in a compact container");
  assert(/@container campaigns-content[\s\S]*?\.xrm-tabs\s*\{[^}]*overflow-x:\s*auto/.test(campaigns),
    "campaign tabs stay reachable");
});

test("the social header and publishing layout follow the social container", function () {
  var socialRoot = social.match(/\[data-gb-app="social"\]\s*\{[\s\S]*?\}/);
  assert(socialRoot && /container:\s*social-content/.test(socialRoot[0]),
    "Social is a named container");
  assert(/@container social-content \(max-width: 900px\)[\s\S]*?\.social-layout\s*\{[^}]*minmax\(0,\s*1fr\)/.test(social),
    "the social layout becomes one column");
  assert(/@container social-content \(max-width: 600px\)[\s\S]*?\.social-header\s*\{[^}]*flex-direction:\s*column/.test(social),
    "the social header stacks");
  assert(/@container social-content[\s\S]*?\.btn-new-post\s*\{[^}]*width:\s*100%/.test(social),
    "the new-post action fits the compact header");
  assert(/@container social-content \(max-width: 520px\)[\s\S]*?\.social-inline-destination\s*\{[^}]*flex-direction:\s*column/.test(social),
    "the inline composer stacks its destination selectors");
});

h.finish();
