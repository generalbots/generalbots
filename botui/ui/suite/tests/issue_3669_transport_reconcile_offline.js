#!/usr/bin/env node
"use strict";
/*
 * #3669 — the app transport registry and the window-manager app registry are
 * one contract, not two parallel lists.
 *
 * - js/app-transport.js exposes GBAppTransport.of(appId) ->
 *   stateful | hybrid | htmx-first | unknown.
 * - The 25 #2337 classifications stay the source of truth and keep their
 *   14 stateful / 5 hybrid / 6 htmx-first split.
 * - Every id in the 71-app APPS_REGISTRY either resolves to a known transport
 *   or is explicitly listed in GBAppTransport.unaudited with a reason.
 * - Nothing is classified twice and the registry itself has no duplicate id.
 * - The window manager reads the lookup (window creation, app refresh) instead
 *   of guessing from injected markup.
 *
 * Offline only: reads the shipped JS and runs the lookup in the shared tiny
 * sandbox. No server, browser, network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_3669_transport_reconcile_offline.js
 */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");

var test = h.test;
var assert = h.assert;
var SUITE = path.resolve(__dirname, "..");

/* Independent copy of the #2337 verdicts. A silent edit to app-transport.js
 * must fail this test, not agree with itself. */
var EXPECTED = {
  chat: "stateful",
  drive: "stateful",
  browser: "stateful",
  clock: "stateful",
  jukebox: "stateful",
  player: "stateful",
  calculator: "stateful",
  notes: "stateful",
  notepad: "stateful",
  photos: "stateful",
  timer: "stateful",
  weather: "stateful",
  integrations: "stateful",
  preview: "stateful",
  docs: "hybrid",
  sheet: "hybrid",
  slides: "hybrid",
  tasks: "hybrid",
  calendar: "hybrid",
  paper: "htmx-first",
  xrm: "htmx-first",
  billing: "htmx-first",
  products: "htmx-first",
  vault: "htmx-first",
  mail: "htmx-first"
};
var ALLOWED = ["stateful", "hybrid", "htmx-first", "unknown"];
var EXPECTED_COUNTS = { stateful: 14, hybrid: 5, "htmx-first": 6 };

function readSource(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}
function ids(list) {
  var seen = {};
  var dupes = [];
  list.forEach(function (id) {
    if (seen[id]) dupes.push(id);
    seen[id] = true;
  });
  return { unique: Object.keys(seen), dupes: dupes };
}
function countValues(map) {
  var counts = {};
  Object.keys(map).forEach(function (id) {
    var value = map[id];
    counts[value] = (counts[value] || 0) + 1;
  });
  return counts;
}

/* Registry ids come from the shipped APPS_REGISTRY literal. */
var registrySource = readSource("js/window-manager/01_registry.js");
var registryStart = registrySource.indexOf("const APPS_REGISTRY = [");
var registryEnd = registrySource.indexOf("];", registryStart);
assert(registryStart >= 0 && registryEnd > registryStart, "APPS_REGISTRY literal not found");
var registryIds = [];
var entryRe = /\{ id: "([^"]+)"/g;
var entry = null;
while ((entry = entryRe.exec(registrySource.slice(registryStart, registryEnd))) !== null) {
  registryIds.push(entry[1]);
}
assert(registryIds.length === 71, "expected 71 registry apps, found " + registryIds.length);

/* Load the shipped lookup and the window-manager app actions. */
var sandbox = h.makeSandbox(h.makeDocument());
h.load("js/app-transport.js", sandbox);
h.load("js/window-manager/08_app_actions.js", sandbox);
var transport = sandbox.raw.GBAppTransport;
var actions = sandbox.raw.GBAppActions;
assert(transport && typeof transport.of === "function", "GBAppTransport.of is missing");

/* Source facts for the duplicate/conflict checks. */
var transportSource = readSource("js/app-transport.js");
var classRe = /"([a-z0-9-]+)"\s*:\s*"(stateful-exception|hybrid|htmx-first)"/g;
var classHits = {};
var match = null;
while ((match = classRe.exec(transportSource)) !== null) {
  classHits[match[1]] = (classHits[match[1]] || 0) + 1;
}
var unknownBlock = /var unauditedIds = \[([\s\S]*?)\];/.exec(transportSource);
assert(unknownBlock, "unauditedIds list not found");
var unknownHits = {};
var unknownRe = /"([^"]+)"/g;
while ((match = unknownRe.exec(unknownBlock[1])) !== null) {
  unknownHits[match[1]] = (unknownHits[match[1]] || 0) + 1;
}

test("GBAppTransport exposes one lookup over the four documented values", function () {
  ["of", "reason", "isUnknown"].forEach(function (name) {
    assert(typeof transport[name] === "function", "missing GBAppTransport." + name);
  });
  assert(ALLOWED.join(",") === transport.values.join(","), "values differ: " + transport.values.join(","));
});

test("the legacy GB_APP_TRANSPORT global still classifies exactly the 25 #2337 apps", function () {
  var legacy = sandbox.raw.GB_APP_TRANSPORT;
  assert(legacy && typeof legacy === "object", "GB_APP_TRANSPORT is missing");
  var keys = Object.keys(legacy);
  assert(keys.length === 25, "expected 25 legacy classifications, found " + keys.length);
  var counts = countValues(Object.keys(legacy).reduce(function (out, id) {
    out[id] = legacy[id] === "stateful-exception" ? "stateful" : legacy[id];
    return out;
  }, {}));
  assert(counts.stateful === EXPECTED_COUNTS.stateful, "stateful count " + counts.stateful);
  assert(counts.hybrid === EXPECTED_COUNTS.hybrid, "hybrid count " + counts.hybrid);
  assert(counts["htmx-first"] === EXPECTED_COUNTS["htmx-first"], "htmx-first count " + counts["htmx-first"]);
});

test("every one of the 25 classifications matches app-transport.js", function () {
  Object.keys(EXPECTED).forEach(function (id) {
    assert(Object.prototype.hasOwnProperty.call(transport.classifications, id),
      "missing classification: " + id);
    assert(transport.of(id) === EXPECTED[id],
      id + ": of() = " + transport.of(id) + ", expected " + EXPECTED[id]);
    assert(transport.reason(id) === "", id + ": known app carries an unknown reason");
  });
  assert(Object.keys(transport.classifications).length === 25,
    "classification map grew past the #2337 contract");
});

test("the source has no duplicate or conflicting classification", function () {
  var classIds = Object.keys(classHits);
  classIds.forEach(function (id) {
    assert(classHits[id] === 1, "duplicate classification in source: " + id);
  });
  assert(classIds.length === 25, "source has " + classIds.length + " classification ids");
  Object.keys(unknownHits).forEach(function (id) {
    assert(unknownHits[id] === 1, "duplicate unknown entry: " + id);
  });
  classIds.forEach(function (id) {
    assert(!unknownHits[id], "conflict: " + id + " is both classified and unaudited");
  });
  assert(transport.of("chat") === "stateful", "stateful-exception must normalize to stateful");
  assert(transport.of("not-a-real-app") === "unknown", "an unregistered id must be unknown");
});

test("every registry app resolves to a known transport or an explicit unknown", function () {
  var seen = ids(registryIds);
  assert(seen.dupes.length === 0, "duplicate registry ids: " + seen.dupes.join(","));
  var unknown = [];
  seen.unique.forEach(function (id) {
    var value = transport.of(id);
    assert(ALLOWED.indexOf(value) !== -1, id + ": invalid transport " + value);
    if (value !== "unknown") return;
    unknown.push(id);
    assert(Object.prototype.hasOwnProperty.call(transport.unaudited, id),
      id + " is unknown without an explicit unaudited entry");
    assert(typeof transport.reason(id) === "string" && transport.reason(id).length > 0,
      id + " is unknown without a reason");
  });
  assert(unknown.length === 46, "expected 46 explicit unknown apps, found " + unknown.length);
  assert(unknown.indexOf("translation") !== -1, "translation must stay explicitly unknown until audited");
});

test("the window manager reads the lookup instead of guessing transport", function () {
  var openSource = readSource("js/window-manager/02_class_core.js");
  var actionsSource = readSource("js/window-manager/08_app_actions.js");
  assert(openSource.indexOf("appTransportOf") !== -1,
    "window creation does not stamp the transport contract");
  assert(actionsSource.indexOf("GBAppTransport.of") !== -1,
    "app actions do not read GBAppTransport.of");
  assert(actionsSource.indexOf("transport !== \"htmx-first\"") !== -1,
    "refresh still reloads an iframe without consulting the transport");
  assert(actions && typeof actions.transport === "function", "GBAppActions.transport is missing");
  assert(actions.transport("chat") === "stateful", "GBAppActions.transport(chat)");
  assert(actions.transport("docs") === "hybrid", "GBAppActions.transport(docs)");
  assert(actions.transport("mail") === "htmx-first", "GBAppActions.transport(mail)");
  assert(actions.transport("translation") === "unknown", "GBAppActions.transport(translation)");
  assert(actions.transport("not-a-real-app") === "unknown", "GBAppActions.transport(unknown id)");
});

var unknownApps = registryIds.filter(function (id) {
  return transport.of(id) === "unknown";
});
var grouped = {};
unknownApps.forEach(function (id) {
  var why = transport.reason(id);
  grouped[why] = grouped[why] || [];
  grouped[why].push(id);
});
console.log("\ntransport: 25 classified, " + unknownApps.length + " explicitly unknown");
console.log("unknown apps: " + unknownApps.join(", "));
Object.keys(grouped).forEach(function (why) {
  console.log("  " + grouped[why].length + " app(s) => " + why);
  if (grouped[why].length <= 3) console.log("    " + grouped[why].join(", "));
});
h.finish();
