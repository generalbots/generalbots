"use strict";

var h = require("./00_harness");

var SCROLL = "botui/ui/suite/chat/messages/10_scroll.js";
var THEME = "botui/ui/suite/identity/theme.js";
var OWNED = [SCROLL, THEME];

var LAYOUT = ["getComputedStyle", "getBoundingClientRect", "offsetWidth",
  "offsetHeight", "offsetTop", "scrollTop", "scrollHeight", "clientHeight",
  "clientWidth", "innerText"];

function contains(src, needle, msg) {
  h.assert(src.indexOf(needle) !== -1, (msg || "source must contain") + " <" + needle + ">");
}
function absent(src, needle, msg) {
  h.assert(src.indexOf(needle) === -1,
    (msg || "source must not contain") + " <" + needle + "> :: " + src.slice(0, 200));
}
function span(src, startMarker, endMarker) {
  var start = src.indexOf(startMarker);
  h.assert(start !== -1, "missing start marker <" + startMarker + ">");
  var end = src.indexOf(endMarker, start + startMarker.length);
  h.assert(end !== -1, "missing end marker <" + endMarker + ">");
  h.assert(end > start, "empty span between <" + startMarker + "> and <" + endMarker + ">");
  return src.slice(start, end);
}
function ordered(spanText, markers, msg) {
  var last = -1;
  markers.forEach(function (marker) {
    var at = spanText.indexOf(marker);
    h.assert(at !== -1, (msg || "span") + " must contain <" + marker + ">");
    h.assert(at > last, (msg || "span") + " order broken at <" + marker + ">");
    last = at;
  });
}
function noLayout(text, label) {
  LAYOUT.forEach(function (read) {
    absent(text, read, label + " must not force layout: <" + read + ">");
  });
}
function countIn(src, needle) { return src.split(needle).length - 1; }

h.staticTest("#2933 boot marker idle callback only flips an arming flag", function () {
  var src = h.readRepo(SCROLL);
  var sched = span(src, "function scheduleScrollbarMarkers() {", "function initScrollbarMarkers() {");
  contains(sched, "if (gbMarkersBootPending) {", "boot branch is gated by a pending flag");
  var boot = span(sched, "if (gbMarkersBootPending) {",
    "// #2933 — marker rebuild was a 129-158 ms rAF handler; run it on idle.");
  contains(boot, "window.gbIdle(function () {", "boot work stays on the shared idle scheduler");
  contains(boot, "gbMarkersRefreshQueued = false;", "the coalescing flag is released on idle");
  contains(boot, 'box.dataset.gbMarkersArmed = "1";', "boot only flips a data flag");
  contains(boot, "gbMarkersBootPending = false;", "boot consumes its one-shot pending flag");
  contains(boot, "return;", "the cheap branch never falls through to the rebuild");
  noLayout(boot, "the boot idle callback");
  contains(sched, "window.gbIdle(function () { gbMarkersRefreshQueued = false; gbRefreshScrollbarMarkers(); });",
    "the full rebuild stays pinned on the non-boot branch");
});

h.staticTest("#2933 marker geometry reads move to the single rAF scroll pass", function () {
  var src = h.readRepo(SCROLL);
  var sync = span(src, "function gbSyncMarkerOverlay() {", "function scheduleMarkerSync() {");
  contains(sync, "if (!overlay) {", "a missing overlay arms the geometry pass");
  contains(sync, "if (!gbMarkersBootPending) gbRefreshScrollbarMarkers();",
    "the rebuild runs on the scroll rAF pass, off the boot path");
  contains(sync, "var top = messages.scrollTop;", "scroll geometry is read in the rAF pass");
  contains(sync, "var height = messages.clientHeight;", "client height is read in the rAF pass");
  var frame = span(src, "function scheduleMarkerSync() {", "/* #2933 — idle scheduler");
  contains(frame, "requestAnimationFrame(function () { gbMarkerSyncQueued = false; gbSyncMarkerOverlay(); });",
    "one coalesced rAF pass per scroll burst");
  var init = span(src, "function initScrollbarMarkers() {", "if (document.readyState === \"loading\") {");
  contains(init, 'messages.addEventListener("scroll", scheduleMarkerSync, { passive: true });',
    "scroll uses the coalesced rAF sync");
  contains(init, "if (changed) scheduleScrollbarMarkers();",
    "mutation triggers the coalesced rebuild");
});

h.staticTest("#2933 first paint applies shared Appearance before app and frame work", function () {
  var owner = h.readRepo(THEME);
  var boot = span(owner, "function boot() {", "function preview(");
  ordered(boot, ["if (booted) return;", "booted = true;", "applyAttributes(document, active);",
    "if (hasSheet(active.accent))", "document.write(", "watchFrames(document);",
    'document.addEventListener("DOMContentLoaded"'],
    "resolve first paint synchronously and scan open frames once the DOM exists");
  contains(boot, '<link rel="stylesheet" id="theme-css"', "the parser blocks paint on the chosen accent");
  var apply = span(owner, "function applyAttributes(", "function stylesheet(");
  [boot, apply].forEach(function (source) {
    noLayout(source, "theme boot");
    absent(source, "getPropertyValue(", "theme boot does not read CSS tokens");
    absent(source, "setTimeout", "theme boot is synchronous");
  });
  ["desktop.html", "assistant/assistant.html"].forEach(function (file) {
    var head = span(h.readSuite(file), "<head>", "</head>");
    ordered(head, ["/suite/public/themes/default.css", "/suite/identity/theme.js",
      "window.GBThemeState.boot()"], file + " loads the base tokens and shared resolver before paint");
    absent(head, "/suite/js/theme-scheme.js", "the shell cannot boot the old layout-reading bridge");
  });
});

h.staticTest("#2933 non-vacuity: small modules, APIs and pinned literals survive", function () {
  OWNED.forEach(function (path) {
    var src = h.readRepo(path);
    var lines = src.split("\n").length;
    h.assert(lines < 450, path + " must stay under 450 lines, got " + lines);
    h.assert(src.length > 500, path + " must remain a non-trivial shipped module");
  });
  var scroll = h.readRepo(SCROLL);
  h.assertEqual(countIn(scroll, "gbT("), 2, "no new i18n key in the scroll module");
  contains(scroll, "function scrollToBottom(animate) {", "scroll API preserved");
  contains(scroll, "window.gbIdle = function (fn) {", "guard 68 idle helper preserved");
  contains(scroll, "gbIdle(function () { gbMarkersRefreshQueued = false; gbRefreshScrollbarMarkers(); });",
    "guard 68/75 rebuild callback literal survives");
  var resolver = h.readRepo(THEME);
  absent(resolver, "gbT(", "the resolver owns state and contains no user-facing copy");
  contains(resolver, "window.GBThemeState = window.GBTheme = api;", "shared theme API preserved");
});

h.note("FOLLOW-UP #2933: browser profiling still covers boot markers and the first-paint Appearance path.");
