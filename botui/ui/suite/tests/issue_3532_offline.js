"use strict";
/* #3532 — the compare surface keeps one shared instant for pinned zones and
 * hands only the manual selection plus that time to Chat.
 * Run: node botui/ui/suite/tests/issue_3532_offline.js */
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function compareSandbox() {
  var doc = makeDocument();
  var root = doc.createElement("div");
  root.id = "gb-clock-root";
  doc.body.appendChild(root);
  var sandbox = makeSandbox(doc);
  sandbox.context.location = { search: "", href: "", pathname: "/" };
  sandbox.context.URLSearchParams = URLSearchParams;
  load("clock/clock-shared.js", sandbox);
  load("clock/clock-compare.js", sandbox);
  return sandbox.context;
}

test("the compare view starts without a stale pinned zone or fixed instant", function () {
  var context = compareSandbox();
  var api = context.GBClockCompare;
  assert(!!api, "GBClockCompare is exposed");
  assert(api.state.zones.length === 0, "no unpinned zone is preloaded");
  assert(api.state.manual.length === 0, "Chat starts with no manual zone");
});

test("pinned zones share the instant and the draft lists each local day", function () {
  var context = compareSandbox();
  var api = context.GBClockCompare;
  api.setInstant(new Date("2026-11-12T12:00:00Z"));
  api.state.zones.push({ id: "Asia/Tokyo" });
  api.state.manual.push("Asia/Tokyo");
  var draft = api.draftText();
  assert(draft.indexOf("Asia/Tokyo: 2026-11-12 21:00 GMT+9") !== -1,
    "draft carries the pinned zone date, time and offset:\n" + draft);
  assert(draft.indexOf("does not send invitations") !== -1,
    "draft is explicitly review-only");
});

test("Chat context carries only the manual zones and the shared time", function () {
  var context = compareSandbox();
  var api = context.GBClockCompare;
  api.setInstant(new Date("2026-11-12T12:00:00Z"));
  api.state.zones.push({ id: "Asia/Tokyo" });
  api.state.manual.push("Asia/Tokyo");
  var line = api.chatContext();
  assert(line.indexOf("Asia/Tokyo") !== -1, "manual zone is named");
  assert(line.indexOf("2026-11-12T") === -1, "time is human formatted");
  assert(line.indexOf("Calendar") === -1, "calendar content is excluded");
  var detected = Intl.DateTimeFormat().resolvedOptions().timeZone;
  assert(!detected || line.indexOf(detected) === -1, "detected location is excluded");
});

test("the compact widget view has no compare timer or strip", function () {
  var html = src("clock/clock.html");
  var css = src("clock/clock.css");
  var js = src("clock/clock-compare.js");
  assert(js.indexOf("if (widgetView) return;") !== -1,
    "compare returns before starting its timer in the widget view");
  assert(css.indexOf(".gb-clock-compact-view .gb-clock-compare{display:none}") !== -1,
    "compact view hides the compare surface");
  assert(html.indexOf("id=\"gb-clock-compare\"") !== -1, "main Clock keeps the compare surface");
});

h.finish();
