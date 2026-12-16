"use strict";
/* #3684 — the shared zones carry a concise 09:00-17:00 working-hours band.
 * Run: node botui/ui/suite/tests/issue_3684_clock_workband_offline.js */
var h = require("./shared_ui_harness");
var test = h.test, assert = h.assert;

function addId(doc, id, tag) { var el = doc.createElement(tag || "div"); el.id = id; doc._ids[id] = el; return el; }

function sandbox() {
  var doc = h.makeDocument();
  ["gb-clock-root", "gb-clock-calendar-draft", "gb-clock-draft-text", "gb-clock-calendar",
    "gb-clock-refresh-draft", "gb-clock-copy-draft", "gb-clock-open-calendar", "gb-clock-compare-status",
    "gb-clock-now", "gb-clock-workband", "gb-clock-zones", "gb-clock-pin-empty", "gb-clock-strip-range"].forEach(function (id) {
    addId(doc, id, id.indexOf("text") !== -1 ? "textarea" : "div");
  });
  var box = h.makeSandbox(doc);
  box.context.location = { search: "", href: "", pathname: "/" };
  box.context.URLSearchParams = URLSearchParams;
  h.load("clock/clock-shared.js", box);
  h.load("clock/clock-compare.js", box);
  return { doc: doc, api: box.context.GBClockCompare };
}

test("the band names the range and each pinned zone's current time", function () {
  var run = sandbox();
  run.api.state.zones.push({ id: "America/New_York" });
  run.api.state.manual.push("America/New_York");
  run.api.state.zones.push({ id: "Asia/Tokyo" });
  run.api.state.manual.push("Asia/Tokyo");
  run.api.setInstant(new Date("2026-03-08T19:30:00Z"));
  var text = run.doc._ids["gb-clock-workband"].textContent;
  assert(text.indexOf("Working hours 09:00–17:00") !== -1, "the band names 09:00–17:00:\n" + text);
  assert(text.indexOf("America/New_York 15:30 within") !== -1, "New York is inside working hours:\n" + text);
  assert(text.indexOf("Asia/Tokyo 04:30 outside") !== -1, "Tokyo is outside working hours:\n" + text);
});

h.finish();
