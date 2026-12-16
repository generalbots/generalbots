"use strict";
/* #4053 — changing the selected instant after a manual note marks the draft
 * stale, "Return to now" keeps that warning, and refreshing the time block
 * updates the shared instant while carrying the note exactly once.
 * Run: node botui/ui/suite/tests/issue_4053_clock_draft_refresh_offline.js */
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function addId(doc, id, tag) {
  var el = doc.createElement(tag || "div");
  el.id = id;
  doc._ids[id] = el;
  return el;
}

function clockSandbox() {
  var doc = makeDocument();
  addId(doc, "gb-clock-root");
  addId(doc, "gb-clock-calendar-draft");
  addId(doc, "gb-clock-draft-text", "textarea");
  addId(doc, "gb-clock-calendar", "button");
  addId(doc, "gb-clock-refresh-draft", "button");
  addId(doc, "gb-clock-copy-draft", "button");
  addId(doc, "gb-clock-open-calendar", "button");
  addId(doc, "gb-clock-compare-status", "p");
  addId(doc, "gb-clock-now", "button");
  doc._ids["gb-clock-calendar-draft"].hidden = true;
  doc._ids["gb-clock-refresh-draft"].hidden = true;
  var copied = [];
  var sandbox = makeSandbox(doc);
  sandbox.context.location = { search: "", href: "", pathname: "/" };
  sandbox.context.URLSearchParams = URLSearchParams;
  sandbox.context.navigator = { clipboard: { writeText: function (text) { copied.push(text); return Promise.resolve(); } } };
  load("clock/clock-shared.js", sandbox);
  load("clock/clock-compare.js", sandbox);
  return { context: sandbox.context, doc: doc, copied: copied };
}

function occurrences(text, needle) {
  return text.split(needle).length - 1;
}

test("the stale draft survives Return to now and refresh keeps the note once", async function () {
  var run = clockSandbox();
  var api = run.context.GBClockCompare;
  var draft = run.doc._ids["gb-clock-draft-text"];
  var panel = run.doc._ids["gb-clock-calendar-draft"];
  var status = run.doc._ids["gb-clock-compare-status"];
  var refresh = run.doc._ids["gb-clock-refresh-draft"];
  var note = "North site - bring report";

  api.state.zones.push({ id: "Asia/Tokyo" });
  api.state.manual.push("Asia/Tokyo");
  api.setInstant(new Date("2026-12-07T09:00:00Z"));

  run.doc._ids["gb-clock-calendar"].click();
  assert(panel.hidden === false, "the draft panel opens");
  assert(draft.value.indexOf("2026-12-07 18:00") !== -1,
    "the first draft carries the selected 09:00Z time in Tokyo:\n" + draft.value);

  draft.value += "\n" + note;
  api.setInstant(new Date("2026-12-07T15:00:00Z"));
  assert(status.textContent.indexOf("selected time changed") !== -1,
    "changing the time marks the draft stale");
  assert(refresh.hidden === false, "the Refresh action is offered");
  assert(draft.value.indexOf("2026-12-07 18:00") !== -1,
    "the stale snapshot is not silently rewritten");

  run.doc._ids["gb-clock-now"].click();
  assert(status.textContent.indexOf("selected time changed") !== -1,
    "Return to now keeps the stale warning (#4053)");
  assert(refresh.hidden === false, "Refresh stays available after Return to now");

  api.setInstant(new Date("2026-12-07T15:00:00Z"));
  refresh.click();
  assert(draft.value.indexOf("2026-12-07 18:00") === -1,
    "refresh replaces the old 09:00 block");
  assert(draft.value.indexOf("2026-12-08 00:00") !== -1,
    "refresh uses the selected 15:00Z instant in Tokyo:\n" + draft.value);
  assert(occurrences(draft.value, note) === 1,
    "the manual note appears exactly once after refresh");
  assert(refresh.hidden === true, "the stale action clears after refresh");
  assert(status.textContent.indexOf("Time block updated") !== -1,
    "refresh confirms the update");

  run.doc._ids["gb-clock-copy-draft"].click();
  await new Promise(function (resolve) { setTimeout(resolve, 0); });
  assert(run.copied.length === 1, "Copy writes the draft once");
  assert(run.copied[0] === draft.value, "Copy uses the refreshed draft text");
  assert(occurrences(run.copied[0], note) === 1, "Copy carries the note exactly once");
  assert(run.copied[0].indexOf("2026-12-08 00:00") !== -1,
    "Copy carries the selected instant in the pinned zone");
});

test("an untouched generated draft updates automatically without a stale warning", function () {
  var run = clockSandbox();
  var api = run.context.GBClockCompare;
  var draft = run.doc._ids["gb-clock-draft-text"];
  var status = run.doc._ids["gb-clock-compare-status"];

  api.state.manual.push("Asia/Tokyo");
  api.setInstant(new Date("2026-12-07T09:00:00Z"));
  run.doc._ids["gb-clock-calendar"].click();
  api.setInstant(new Date("2026-12-07T15:00:00Z"));

  assert(draft.value.indexOf("2026-12-08 00:00") !== -1,
    "an untouched preview follows the new instant:\n" + draft.value);
  assert(status.textContent.indexOf("selected time changed") === -1,
    "no stale warning is shown for a generated preview");
});

h.finish();
