"use strict";

var h = require("./00_harness");

var BOOT = "botui/ui/suite/monitoring/monitoring.html";
var MON_DIR = "botui/ui/suite/monitoring";
var PARTIAL_DIR = "botui/ui/suite/monitoring/partials/";
var PARTIAL_PREFIX = "/suite/monitoring/partials/";
var BOOT_REF = PARTIAL_PREFIX + "01_live_view.html";
var CHAIN_REF = PARTIAL_PREFIX + "02_grid_view.html";
var LOCAL = "botui/src/ui_server/local_static.rs";
var PROXY = "botui/src/ui_server/proxy.rs";
var ROUTER = "botui/src/ui_server/mod.rs";
var RUNNER = "botui/ui/suite/tests/webtest-office-fidelity.js";
var GUARD = "botui/ui/suite/tests/webtest-office-fidelity/99_monitoring_partials_route.js";

function contains(src, needle, msg) {
  h.assert(src.indexOf(needle) !== -1,
    (msg || "source must contain") + " <" + needle + ">");
}
function countIn(src, needle) { return src.split(needle).length - 1; }

function partialRefs(src) {
  var marker = 'hx-get="' + PARTIAL_PREFIX;
  var refs = [];
  var at = 0;
  while (true) {
    var start = src.indexOf(marker, at);
    if (start === -1) break;
    var end = src.indexOf('"', start + marker.length);
    h.assert(end !== -1, "unterminated partial hx-get at offset " + start);
    refs.push(PARTIAL_PREFIX + src.slice(start + marker.length, end));
    at = end + 1;
  }
  return refs;
}

function htmlFiles(dir, out) {
  h.fs.readdirSync(dir).forEach(function (name) {
    var full = h.path.join(dir, name);
    if (h.fs.statSync(full).isDirectory()) htmlFiles(full, out);
    else if (name.slice(-5) === ".html") out.push(full);
  });
  return out;
}

h.staticTest("#2961 Monitoring partials 01_live_view and 02_grid_view ship as non-trivial HTML", function () {
  [BOOT_REF, CHAIN_REF].forEach(function (url) {
    var rel = PARTIAL_DIR + url.slice(PARTIAL_PREFIX.length);
    h.assert(h.fileExistsRepo(rel), "missing shipped partial <" + rel + ">");
    var src = h.readRepo(rel);
    h.assert(src.length > 500, rel + " must be a non-trivial HTML fragment");
    h.assert(src.indexOf("<") !== -1 && src.indexOf(">") !== -1,
      rel + " must contain HTML markup");
  });

  var bootRefs = partialRefs(h.readRepo(BOOT));
  h.assertEqual(bootRefs.length, 1,
    "the Monitoring boot document must issue exactly one partial request");
  h.assertEqual(bootRefs[0], BOOT_REF,
    "the boot partial URL must not be renamed or stale");

  var live = h.readRepo(PARTIAL_DIR + "01_live_view.html");
  h.assert(partialRefs(live).indexOf(CHAIN_REF) !== -1,
    "01_live_view.html must chain to 02_grid_view.html");
});

h.staticTest("#2961 every Monitoring partial reference resolves; no stale URL or ?v= query", function () {
  var files = htmlFiles(h.path.join(h.REPO_DIR, MON_DIR), []);
  h.assertGreater(files.length, 2, "the Monitoring surface must hold its HTML files");
  var refs = [];
  files.forEach(function (file) {
    var src = h.fs.readFileSync(file, "utf8");
    partialRefs(src).forEach(function (url) {
      refs.push(url);
      h.assert(url.indexOf("?") === -1,
        "no query string on <" + url + "> in " + h.path.relative(h.REPO_DIR, file));
      var name = url.slice(PARTIAL_PREFIX.length);
      h.assert(name.indexOf("/") === -1 && name.length > 0,
        "partial URL must name a file directly under the partial dir: <" + url + ">");
      h.assert(h.fileExistsRepo(PARTIAL_DIR + name),
        "unresolved partial <" + url + "> referenced by " + h.path.relative(h.REPO_DIR, file));
    });
  });
  h.assert(refs.indexOf(BOOT_REF) !== -1 && refs.indexOf(CHAIN_REF) !== -1,
    "the boot and chained partials must both be referenced somewhere in the surface");
});

h.staticTest("#2961 Monitoring partials are covered by the local-first serving chain", function () {
  var local = h.readRepo(LOCAL);
  contains(local, '"partials"', 'LOCAL_SEGMENTS must include the partials suffix');
  contains(local, '".html"', 'STATIC_SUFFIXES must include .html');
  contains(local, "(_, Some(segment)) if LOCAL_SEGMENTS.contains(&segment)",
    "the /suite/<dir>/partials/<file> shape must be accepted locally");
  contains(local, "pub fn is_local_suite_asset(", "the local-asset predicate must ship");
  contains(local, "pub async fn try_serve_local_suite_asset(", "the local-serving entry point must ship");

  var proxy = h.readRepo(PROXY);
  var call = "crate::ui_server::local_static::try_serve_local_suite_asset(&uri, &method).await";
  h.assertEqual(countIn(proxy, call), 1, "proxy_api must consult the local helper once");
  h.assert(proxy.indexOf("return local;") > proxy.indexOf(call),
    "a local hit must be returned before the backend proxy");

  var router = h.readRepo(ROUTER);
  h.assertEqual(countIn(router, '.route("/suite/:dir/partials/*path", any(proxy_api))'), 2,
    "the generic partials proxy route must exist in both embed and non-embed branches");
});

h.staticTest("#2961 guard is wired into the harness and stays a small focused static check", function () {
  var src = h.readRepo(GUARD);
  h.assert(src.length > 2500, "guard must be a non-trivial assertion set");
  h.assert(src.split("\n").length < 450, "guard must stay under 450 lines");
  var runner = h.readRepo(RUNNER);
  contains(runner, 'require("./webtest-office-fidelity/99_monitoring_partials_route");',
    "the guard must be registered in webtest-office-fidelity.js to run in CI");
});

h.staticTest("#3385 live view has no decorative SMIL motion and exposes provenance hooks", function () {
  var live = h.readRepo(PARTIAL_DIR + "01_live_view.html");
  h.assertEqual(countIn(live, "<animateMotion"), 0,
    "decorative packet motion must be removed; movement implies traffic");
  contains(live, 'data-telemetry-value="sessions"', "metric values must be telemetry targets");
  contains(live, 'data-telemetry-meta="sessions"', "every tile needs a source/last-sample line");
  contains(live, 'id="telemetry-status"', "the view needs a live/stale/offline status region");
  contains(live, 'aria-live="polite"', "status writes must be announced politely");
  contains(live, "/suite/monitoring/live-telemetry.js", "the telemetry poller must ship with the partial");
  contains(live, 'data-telemetry-retry', "a stopped feed must offer an explicit retry");
});

h.staticTest("#3551 every live tile opens a timestamped drilldown with history and actions", function () {
  var live = h.readRepo(PARTIAL_DIR + "01_live_view.html");
  contains(live, 'id="telemetry-drilldown"', "the drilldown panel must ship with the live partial");
  contains(live, 'data-drilldown-readings', "the drilldown needs a readings list");
  contains(live, 'data-drilldown-transitions', "the drilldown needs a status-change list");
  contains(live, 'data-drilldown-trace', "the drilldown needs a source-trace list");
  contains(live, 'data-drilldown-actions', "the drilldown needs an action row");
  contains(live, 'aria-live="polite"', "drilldown status writes must be announced");
  contains(live, "/suite/monitoring/telemetry-drilldown.css", "the drilldown stylesheet must ship");
  contains(live, "/suite/monitoring/live-drilldown.js", "the drilldown script must ship");

  var drill = h.readRepo(MON_DIR + "/live-drilldown.js");
  contains(drill, '"/api/monitoring/live/tile/"', "the tile endpoint URL must be the committed one");
  contains(drill, "data-drillable", "tiles and service nodes must be marked focusable");
  contains(drill, 'setAttribute("role", "button")', "a tile must be reachable as a button");
  contains(drill, "AbortController", "in-flight drilldown reads must be abortable");
  contains(drill, 'event.key === "Escape"', "the drilldown must close with Escape");
  h.assert(drill.split("\n").length < 450, "the drilldown script must stay under 450 lines");
});

h.staticTest("#3551 the tile endpoint and its bounded history are registered server-side", function () {
  var lib = h.readRepo("botserver/crates/botmonitoring/src/lib.rs");
  contains(lib, '"/api/monitoring/live/tile/:id"', "the drilldown route must be registered");
  contains(lib, "tile_drilldown::tile::<S>", "the route must point at the drilldown handler");
  contains(lib, "pub mod tile_history;", "the history store must be part of the crate");

  var history = h.readRepo("botserver/crates/botmonitoring/src/tile_history.rs");
  contains(history, "WINDOW_SECONDS", "history must declare its retention window");
  contains(history, "SAMPLED_STATUS", "archived collector points must be labelled honestly");
  contains(history, "pub(super) fn transitions", "history must expose status changes");

  var drilldown = h.readRepo("botserver/crates/botmonitoring/src/tile_drilldown.rs");
  contains(drilldown, 'stage: "observe"', "the trace must timestamp the observation");
  contains(drilldown, 'stage: "classify"', "the trace must timestamp the freshness decision");
  contains(drilldown, "available:", "an unprobed tile must report itself unavailable");
  contains(drilldown, "monitoring-tile-action-retry", "the handler must offer a retry action");
});

h.staticTest("#3551 all ten locale catalogs translate the drilldown keys", function () {
  var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  var keys = [
    "monitoring-tile-title",
    "monitoring-tile-readings",
    "monitoring-tile-transitions",
    "monitoring-tile-trace",
    "monitoring-tile-action-retry",
    "monitoring-tile-stage-observe"
  ];
  locales.forEach(function (locale) {
    var catalog = h.readRepo("botlib/locales/" + locale + "/suite-system.ftl");
    keys.forEach(function (key) {
      contains(catalog, key + " =", locale + " must translate " + key);
    });
  });
});

h.note("#2961: static guard only — the 404'd partial ships and is locally served by current code; a stale deployed botui/static root is the host-side cause. No browser, server, cargo or host evidence asserted here. A host-reachable runner must confirm GET /suite/monitoring/partials/01_live_view.html is 200 after the current botui binary and suite tree are deployed.");
