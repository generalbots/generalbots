"use strict";

var h = require("./00_harness");

var OWNER = "botui/ui/suite/identity/theme.js";
var MANAGER = "botui/ui/suite/js/theme-manager.js";
var ACCENT = "botui/ui/suite/identity/accent.js";
var SIDEBAR = "botui/ui/suite/js/sidebar_b_events.js";
var VIEWPORT = "botui/ui/suite/js/mobile-viewport.js";
var LOCK = "botui/ui/suite/js/lock-screen.js";
var OWNED = [OWNER, MANAGER, ACCENT, SIDEBAR, VIEWPORT, LOCK];

var LAYOUT_READS = ["getComputedStyle", "getBoundingClientRect",
  "offsetWidth", "offsetHeight", "scrollTop", "clientWidth", "clientHeight"];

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
function countIn(src, needle) { return src.split(needle).length - 1; }

h.staticTest("#2933 theme swap completes in the stylesheet load callback", function () {
  var owner = h.readRepo(OWNER);
  var paint = span(owner, "function paint(", "function syncFrame(");
  var onload = span(paint, "link.onload = () => {", "link.onerror =");
  var onerror = span(paint, "link.onerror = () => {", "doc.head.appendChild(link);");
  var stale = "if (sheets.get(doc)?.link !== link) return;";
  ordered(paint, ['const old = doc.getElementById("theme-css");', 'link.media = "not all";',
    "sheets.set(doc, { link, done });", "doc.head.appendChild(link);"],
    "capture the old sheet before staging the new sheet");
  ordered(onload, [stale, 'link.media = "all";', 'link.id = "theme-css";',
    "old?.remove();", "applyAttributes(", "done(true);"],
    "activate the current sheet and publish state in the same callback");
  ordered(onerror, [stale, "sheets.delete(doc);", "link.remove();", "done(false);"],
    "discard only the failed pending sheet");
  absent(onerror, "applyAttributes(", "failure never applies the rejected theme");
  absent(onerror, "old?.remove();", "failure keeps the active sheet");

  var update = span(owner, "function update(", "function boot(");
  ordered(update, ["paint(document, next", "if (ok)", "active = resolved;",
    'window.dispatchEvent(new CustomEvent("gb:themechange"'],
    "announce the resolved state only after paint succeeds");
  contains(h.readRepo(MANAGER), 'window.addEventListener("gb:themechange", updateDropdown);',
    "the desktop selector consumes the published state");
});

h.staticTest("#2933 the shipped theme path resolves and paints without layout reads", function () {
  [OWNER, MANAGER, ACCENT].forEach(function (path) {
    var src = h.readRepo(path);
    LAYOUT_READS.concat(["getPropertyValue(", "setTimeout", "requestAnimationFrame", "requestIdleCallback",
      "GBThemeScheme"]).forEach(function (read) {
      absent(src, read, path + " cannot measure or defer the theme swap");
    });
  });
  var owner = h.readRepo(OWNER);
  var apply = span(owner, "function applyAttributes(", "function stylesheet(");
  contains(apply, 'root.setAttribute("data-theme", state.accent);', "one accent writer");
  contains(apply, 'root.setAttribute("data-color-scheme", state.resolvedScheme);', "write the resolved scheme");
  contains(apply, "window.GBIdentity?.applyChoice(root, state.custom, state.resolvedScheme);",
    "custom accents share the layout-free path");
  var resolve = span(owner, "function resolve(", "function hasSheet(");
  contains(resolve, "osDark = !!media?.matches", "OS polarity comes from the media query");
});

h.staticTest("#2933 sidebar and viewport keep idle deferral with a setTimeout fallback", function () {
  var sidebar = h.readRepo(SIDEBAR);
  var init = span(sidebar, "function init() {", "if (document.readyState === \"loading\") {");
  contains(sidebar, "function deferIdle(fn) {", "sidebar keeps its defer helper");
  contains(sidebar, "window.requestIdleCallback(fn, { timeout: 800 })", "sidebar keeps idle time");
  contains(sidebar, "window.setTimeout(fn, 1)", "sidebar keeps the timer fallback");
  contains(init, "deferIdle(fns.renderApps || window.renderApps || function () {});",
    "rail render stays on idle");
  ordered(init, ["deferIdle(fns.renderApps", "loadHistory();"],
    "idle scheduling precedes critical history work");
  absent(init, "\n    (fns.renderApps || window.renderApps)();",
    "no synchronous rail render was restored");

  var viewport = h.readRepo(VIEWPORT);
  contains(viewport, "function queueKeyboard(root, open) {", "keyboard flag stays coalesced");
  contains(viewport, "window.requestIdleCallback(fn, { timeout: 800 })", "viewport keeps idle time");
  contains(viewport, "window.setTimeout(fn, 1)", "viewport keeps the timer fallback");
  contains(viewport, "deferIdle(function () { keyIdle = 0; root.classList.toggle(\"gb-keyboard-open\", keyState); });",
    "keyboard class toggles on idle, not in the event");
  contains(viewport, "vv.addEventListener(\"resize\", schedule)", "resize is coalesced");
  contains(viewport, "vv.addEventListener(\"scroll\", schedule)", "scroll is coalesced");
  absent(viewport, "vv.addEventListener(\"resize\", apply)", "no direct apply() per resize event");
  var schedule = span(viewport, "function schedule() {", "function start() {");
  contains(schedule, "window.requestAnimationFrame", "one apply per frame");
});

h.staticTest("#2933 lock visibility handler never constructs the overlay", function () {
  var src = h.readRepo(LOCK);
  var vis = span(src, "function onVisibilityChange() {", "function listenTauri() {");
  contains(vis, "var hidden = document.hidden;", "the handler reads only a cheap flag inline");
  contains(vis, "deferIdle(function () {", "its work runs on idle");
  absent(vis, "buildOverlay(", "no overlay build on the visibility path");
  absent(vis, "ensureOverlay(", "no lazy build on the visibility path");
  absent(vis, "innerHTML", "no markup parse on the visibility path");
  absent(vis, "appendChild(", "no node insertion on the visibility path");
  absent(vis, "setInterval(", "no timer is armed on the visibility path");
  absent(vis, "focus(", "no layout-forcing focus on the visibility path");
  LAYOUT_READS.forEach(function (read) {
    absent(vis, read, "the visibility path never reads layout: <" + read + ">");
  });
  contains(vis, "if (getState() === \"locked\") { if (!isLocked()) lock(\"restore\"); }",
    "restore still happens, off the event path");

  h.assertEqual(countIn(src, "buildOverlay("), 2,
    "the dialog is constructed in exactly one place (definition + one call)");
  var ensure = span(src, "function ensureOverlay() {", "function setReason(reason) {");
  contains(ensure, "if (overlayEl && overlayEl.isConnected) return overlayEl;", "building is once-only");
  contains(ensure, "overlay.hidden = true;", "the cached node starts hidden");
  var setLocked = span(src, "function setLocked(on, reason) {", "function unlock() {");
  contains(setLocked, "overlay.hidden = false;", "lock flips the cached node visible");
  contains(setLocked, "overlay.hidden = true;", "unlock flips the cached node hidden");
  absent(setLocked, "innerHTML", "lock/unlock never reparses markup");
  var tick = span(src, "function tick() {", "function setStatus(");
  LAYOUT_READS.forEach(function (read) {
    absent(tick, read, "the clock tick never reads layout: <" + read + ">");
  });
});

h.staticTest("#2933 non-vacuity: owned modules stay small, shipped and API-stable", function () {
  OWNED.forEach(function (path) {
    var src = h.readRepo(path);
    var lines = src.split("\n").length;
    h.assert(lines < 450, path + " must stay under 450 lines, got " + lines);
    h.assert(src.length > 500, path + " must remain a non-trivial shipped module");
  });
  [SIDEBAR, VIEWPORT].forEach(function (path) {
    var src = h.readRepo(path);
    absent(src, "gbT(", path + " must not introduce a user-facing literal");
    absent(src, "data-i18n", path + " must not introduce a raw i18n key");
  });
  contains(h.readRepo(MANAGER), "window.ThemeManager = api;", "theme selector API preserved");
  contains(h.readRepo(OWNER), "window.GBThemeState = window.GBTheme = api;", "shared and legacy APIs preserved");
  contains(h.readRepo(SIDEBAR), "window.GBSidebar = {", "sidebar API preserved");
  contains(h.readRepo(VIEWPORT), "window.MobileViewport = MobileViewport;", "viewport API preserved");
  contains(h.readRepo(LOCK), "window.LockScreen = { init: init, lock: lock,", "lock API preserved");
});

h.note("FOLLOW-UP #2933: browser CPU profiling still covers boot, theme switch and unlock.");
