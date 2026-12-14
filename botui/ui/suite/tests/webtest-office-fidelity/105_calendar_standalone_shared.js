"use strict";

var h = require("./00_harness");

var HTML = "botui/ui/suite/calendar/calendar.html";
var CAL = "botui/ui/suite/calendar/calendar.js";
var SHARED_A = "botui/ui/suite/js/gb-shared_a.js";
var SHARED_B = "botui/ui/suite/js/gb-shared_b.js";

function src(rel) { return h.readRepo(rel); }
function at(text, needle) { return text.indexOf(needle); }

h.staticTest("Calendar direct page loads the suite formatter before calendar.js", function () {
  var html = src(HTML);
  var a = at(html, "/suite/js/gb-shared_a.js");
  var b = at(html, "/suite/js/gb-shared_b.js");
  var cal = at(html, "/suite/calendar/calendar.js");

  h.assert(a !== -1, "calendar.html must load /suite/js/gb-shared_a.js");
  h.assert(b !== -1, "calendar.html must load /suite/js/gb-shared_b.js");
  h.assert(a < b, "canonical order is gb-shared_a.js then gb-shared_b.js");
  h.assert(b < cal, "the shared formatter must load before calendar.js uses it");

  var calSrc = src(CAL);
  h.assert(calSrc.indexOf("gbFormatDate(") !== -1,
    "non-vacuity: calendar.js still renders dates through gbFormatDate");

  var shared = src(SHARED_B);
  h.assert(/window\.gbFormatDate = gbFormatDate;/.test(shared),
    "gb-shared_b.js is the canonical owner of window.gbFormatDate");
  h.assert(/window\.gbFormatTime = gbFormatTime;/.test(shared),
    "gb-shared_b.js also owns the window.gbFormatTime used by the hour gutter");
});

h.staticTest("Calendar direct page never dereferences a shell-only i18n global", function () {
  var calSrc = src(CAL);
  h.assert(calSrc.indexOf("typeof window.gbT === 'function'") !== -1,
    "the loader guards window.gbT instead of assuming the desktop shell");
  var gbTCalls = (calSrc.match(/window\.gbT\s*\(/g) || []).length;
  h.assertEqual(gbTCalls, 1, "only the guarded t() helper reaches window.gbT");
  h.assert(/typeof window\.gbT === 'function' \? window\.gbT\(key, fallback\) : fallback/.test(calSrc),
    "the t() helper returns the English fallback without an i18n runtime");
  h.assert(calSrc.indexOf("'Sign in to your General Bots account'") !== -1 &&
    calSrc.indexOf("'Calendar unavailable'") !== -1,
    "both status messages keep their English fallback text");
});
