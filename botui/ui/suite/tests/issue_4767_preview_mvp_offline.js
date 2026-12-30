"use strict";
/* #4767 — Preview MVP offline contract.
 * Run: node botui/ui/suite/tests/issue_4767_preview_mvp_offline.js */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;

function read(rel) {
  return fs.readFileSync(path.resolve(__dirname, rel), "utf8");
}

var openJs = read("../js/preview-window/99_open.js");
var actionsJs = read("../js/preview-window/05_actions.js");
var recentJs = read("../js/preview-window/04_recent.js");
var partial = read("../partials/preview.html");
var fixtureRs = read("../../../../botserver/crates/botagent/src/preview_fixture.rs");
var seedRs = read("../../../../botserver/crates/botsampledata/src/db/seed_preview.rs");
var botbook = read("../../../../botbook/src/07-user-interface/apps/preview.md");

test("watch keeps polling and records updated versions in recent previews", function () {
  assert(openJs.indexOf("N.recents.record(state, signature, byId(\"gbPreviewBody\"))") !== -1, "poll updates recent preview version");
  assert(openJs.indexOf("state.stable === STABLE_CYCLES") !== -1, "stable reads keep watching");
  assert(!/if \(state\.stable === STABLE_CYCLES\)[\s\S]{0,160}stop\(\);/.test(openJs), "stable reads no longer stop polling");
  assert(openJs.indexOf("preview-up-to-date-watching") !== -1, "live watching status is localized");
  assert(recentJs.indexOf("gb-preview-recent:v1:") !== -1, "recent previews stay account/workspace scoped");
});

test("open opens the artifact in a new tab and the fixture is wired", function () {
  assert(actionsJs.indexOf("function openInTab()") !== -1, "open-in-tab handler exists");
  assert(actionsJs.indexOf('link.target = "_blank"') !== -1, "open uses a new browser tab");
  assert(openJs.indexOf("open.onclick = openInTab") !== -1, "Open button uses the new-tab handler");
  assert(partial.indexOf("05_actions.js?v=2") !== -1, "partial loads the action module");
  assert(partial.indexOf("99_open.js?v=12") !== -1, "partial cache-busts the preview script");
  assert(fixtureRs.indexOf("FILE_PDF") !== -1 && fixtureRs.indexOf("FILE_PNG") !== -1 && fixtureRs.indexOf("FILE_TEXT") !== -1, "PDF/PNG/text fixtures exist");
  assert(fixtureRs.indexOf("output/sample-notes.txt") !== -1 && fixtureRs.indexOf("Version: 2") !== -1, "text watch fixture has two versions");
  assert(fixtureRs.indexOf("data->>'preview_fixture'") !== -1, "fixture is scoped to the seeded conversation");
  assert(seedRs.indexOf("preview_fixture") !== -1 && seedRs.indexOf("ON CONFLICT (id) DO NOTHING") !== -1, "seed is idempotent and marked");
  assert(seedRs.indexOf("vmfile:") !== -1 && seedRs.indexOf("sample-report.pdf") !== -1, "chat message links the sample artifacts");
});

test("all ten locale catalogs carry the new preview status", function () {
  var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  locales.forEach(function (locale) {
    var text = read("../../../../botlib/locales/" + locale + "/preview.ftl");
    assert(text.indexOf("preview-up-to-date-watching = ") !== -1, locale + " has the preview status key");
  });
});

test("botbook documents the watch and sample fixture behavior", function () {
  assert(botbook.indexOf("Sample data") !== -1, "botbook documents sample data");
  assert(botbook.indexOf("three stable reads") === -1, "botbook no longer claims early watch stop");
  assert(botbook.indexOf("sample-notes.txt") !== -1, "botbook names the sample text fixture");
});

h.finish();
