"use strict";

var h = require("./00_harness");
var test = h.test;
var assert = h.assert;
var equal = h.equal;
var all = h.all;
var measure = h.measure;

var DESKTOP = "desktop.html";
var CHAT = "partials/chat.html";
var PROJECTOR = "chat/projector.html";

test("[BASELINE-OBSERVE] 224 shipped suite HTML files scanned, tests/ excluded", function () {
  var a = all();
  equal(a.files.length, 224, "HTML file count");
  assert(a.files.every(function (rel) { return rel.indexOf("tests/") !== 0 && rel.indexOf("tests/") < 0; }),
    "tests/ leaked into the scan set");
});

test("[BASELINE-OBSERVE] desktop.html: 114 script tags, 112 src, 112 blocking, 2 inline, 0 defer/async", function () {
  var d = measure(DESKTOP);
  equal(d.scripts, 114, "scripts");
  equal(d.scriptSrc, 112, "scriptSrc");
  equal(d.blockingScriptSrc, 112, "blockingScriptSrc");
  equal(d.inlineScript, 2, "inlineScript");
  equal(d.deferAsync, 0, "deferAsync");
});

test("[BASELINE-OBSERVE] desktop.html: 45 stylesheet links", function () {
  equal(measure(DESKTOP).stylesheet, 45, "stylesheet");
});

test("[BASELINE-OBSERVE] partials/chat.html: 70 script tags, 68 src, 42 blocking, 2 inline, 26 defer/async", function () {
  var c = measure(CHAT);
  equal(c.scripts, 70, "scripts");
  equal(c.scriptSrc, 68, "scriptSrc");
  equal(c.blockingScriptSrc, 42, "blockingScriptSrc");
  equal(c.inlineScript, 2, "inlineScript");
  equal(c.deferAsync, 26, "deferAsync");
});

test("[BASELINE-OBSERVE] partials/chat.html: 27 stylesheet links", function () {
  equal(measure(CHAT).stylesheet, 27, "stylesheet");
});

test("[BASELINE-OBSERVE] chat/projector.html: 2 script tags, 2 blocking, 3 stylesheets", function () {
  var p = measure(PROJECTOR);
  equal(p.scripts, 2, "scripts");
  equal(p.scriptSrc, 2, "scriptSrc");
  equal(p.blockingScriptSrc, 2, "blockingScriptSrc");
  equal(p.inlineScript, 0, "inlineScript");
  equal(p.deferAsync, 0, "deferAsync");
  equal(p.stylesheet, 3, "stylesheet");
});

test("[BASELINE-OBSERVE] suite totals: 1477 scripts, 1419 src, 1393 blocking, 58 inline, 581 stylesheets, 26 defer/async", function () {
  var t = all().total;
  equal(t.scripts, 1477, "scripts");
  equal(t.scriptSrc, 1419, "scriptSrc");
  equal(t.blockingScriptSrc, 1393, "blockingScriptSrc");
  equal(t.inlineScript, 58, "inlineScript");
  equal(t.stylesheet, 581, "stylesheet");
  equal(t.deferAsync, 26, "deferAsync");
});

test("[BASELINE-OBSERVE] entry-page graph is a subset of the suite-wide graph", function () {
  var a = all();
  var d = measure(DESKTOP);
  var c = measure(CHAT);
  var p = measure(PROJECTOR);
  assert(d.blockingScriptSrc + c.blockingScriptSrc + p.blockingScriptSrc <= a.total.blockingScriptSrc,
    "entry-page blocking scripts exceed the suite total");
  assert(d.stylesheet + c.stylesheet + p.stylesheet <= a.total.stylesheet,
    "entry-page stylesheets exceed the suite total");
  assert(d.scripts === d.scriptSrc + d.inlineScript && c.scripts === c.scriptSrc + c.inlineScript,
    "script tag decomposition is inconsistent");
});

test("[BASELINE-OBSERVE] issue-era figures (86/32 desktop, 81/19 chat) drifted from today's 105/43 and 52/25", function () {
  var d = measure(DESKTOP);
  var c = measure(CHAT);
  assert(d.blockingScriptSrc !== 86 || d.stylesheet !== 32,
    "desktop counts unexpectedly match the 2025 issue snapshot exactly");
  assert(c.blockingScriptSrc !== 81 || c.stylesheet !== 19,
    "chat counts unexpectedly match the 2025 issue snapshot exactly");
  assert(d.blockingScriptSrc === 105 && d.stylesheet === 43 &&
         c.blockingScriptSrc === 52 && c.stylesheet === 25,
    "current measured counts changed — update this observation deliberately");
});
