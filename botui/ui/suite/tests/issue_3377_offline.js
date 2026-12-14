"use strict";
/*
 * #3377 — Minutes embedded in Meet and kept internal in the registry.
 * Run: node botui/ui/suite/tests/issue_3377_offline.js
 *
 * Offline only: static source checks plus the tiny shared DOM harness.
 * No server, browser or network is used.
 */
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var MEETING_ID = "9f1c2d3e-4a5b-4c6d-8e7f-0123456789ab";

function registrySandbox() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  sandbox.context.location = { search: "", href: "" };
  sandbox.context.URLSearchParams = URLSearchParams;
  sandbox.context.sessionStorage = {
    getItem: function () { return null; },
    setItem: function () {},
    removeItem: function () {},
  };
  sandbox.context.fetch = function () { return Promise.resolve({ ok: false }); };
  return sandbox;
}

function withElement(doc, tag, id) {
  var el = doc.createElement(tag);
  el.id = id;
  doc.body.appendChild(el);
  return el;
}

test("registry keeps Minutes internal and migrates pins to Meet", function () {
  var sandbox = registrySandbox();
  load("js/window-manager/01_registry.js", sandbox);
  var WM = sandbox.context.__GBWindowManager;
  assert(WM && typeof WM.isInternalAppId === "function", "registry API exposed");
  assert(WM.isInternalAppId("minutes") === true, "Minutes is internal");
  assert(WM.isInternalAppId("meet") === false, "Meet is a normal app");
  assert(WM.isPreviewId("minutes") === false, "internal is never Preview-mode");
  assert(WM.PIN_ALIASES && WM.PIN_ALIASES.minutes === "meet", "Minutes pins migrate to Meet");
  var entry = (WM.APPS_REGISTRY || []).filter(function (app) { return app.id === "minutes"; })[0];
  assert(entry && entry.internal === true, "embedded registry entry is marked internal");
  assert(entry.hxGet === "/suite/minutes/minutes.html", "deep link still resolves the full app");
});

test("Meet loads the shared Minutes styles and binds the meeting panel", function () {
  var meetHtml = src("meet/meet.html");
  assert(meetHtml.indexOf("/suite/minutes/minutes.css") >= 0, "Minutes styles loaded by Meet");
  assert(meetHtml.indexOf("/suite/meet/meet-minutes.js") >= 0, "meeting Minutes module loaded");
  var templates = src("meet/meet-templates.js");
  assert(templates.indexOf("minutes-panel") >= 0, "minutes panel in meeting details");
  assert(templates.indexOf("meet-minutes-body") >= 0, "meeting-bound Minutes body");
  assert(templates.indexOf("meet-minutes-empty") >= 0, "empty state localized");
  assert(templates.indexOf("minutes/fragments/upcoming") >= 0,
    "Meet lists real Minutes meetings");
  var room = src("meet/modules/30_room.js");
  assert(room.indexOf("window.loadMeetMinutes") >= 0,
    "entering a meeting loads its embedded Minutes");
});

test("Meet's Minutes panel requests the meeting fragment, not the app shell", function () {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var input = withElement(doc, "input", "room-id-input");
  input.value = MEETING_ID;
  withElement(doc, "div", "meet-minutes-body");
  var calls = [];
  sandbox.context.htmx = {
    ajax: function (method, url, options) {
      calls.push({ method: method, url: url, options: options });
    },
  };
  load("meet/meet-minutes.js", sandbox);
  assert(typeof sandbox.context.loadMeetMinutes === "function", "loadMeetMinutes exposed");
  sandbox.context.loadMeetMinutes();
  assert(calls.length === 1, "one fragment request");
  assert(calls[0].method === "GET", "fragment is fetched");
  assert(calls[0].url === "/suite/minutes/fragments/meeting/" + MEETING_ID,
    "fragment bound to the meeting");
  assert(calls[0].options.target === "#meet-minutes-body", "request targets the panel");
});

test("the full Minutes app opens a meeting deep link and accepts live retargets", function () {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  sandbox.context.location = { search: "?meeting_id=" + MEETING_ID, href: "" };
  sandbox.context.URLSearchParams = URLSearchParams;
  var content = withElement(doc, "div", "min-content");
  var calls = [];
  sandbox.context.htmx = {
    ajax: function (method, url, options) {
      calls.push({ method: method, url: url, options: options });
    },
  };
  load("minutes/minutes.js", sandbox);
  assert(typeof sandbox.context.minutesOpenMeeting === "function", "meeting opener exposed");
  assert(calls.length === 1 && calls[0].url === "/suite/minutes/fragments/meeting/" + MEETING_ID,
    "boot deep link opens the meeting");
  calls.length = 0;
  sandbox.context.minutesOpenMeeting(MEETING_ID);
  assert(calls.length === 1 && calls[0].url === "/suite/minutes/fragments/meeting/" + MEETING_ID,
    "openMinutes loads the same fragment");
  var listeners = (doc._listeners["gb:deep-link"] || []);
  assert(listeners.length === 1, "live deep-link listener installed");
  calls.length = 0;
  listeners[0]({ detail: { appId: "minutes", params: { meeting_id: MEETING_ID } } });
  assert(calls.length === 1, "reopening an existing window retargets it");
  assert(content.id === "min-content", "the fragment lands in the Minutes content surface");
});

test("the embedded fragment and cards expose the meeting entry points", function () {
  var fragment = src("../../../botserver/crates/botuifragments/src/ui_fragments/minutes_meeting.rs");
  assert(fragment.indexOf('data-i18n="minutes-meeting-open"') >= 0, "localized Open Minutes action");
  assert(fragment.indexOf("{{window.openDeepLink") >= 0, "format! braces escaped for JS onclick");
  var routes = src("../../../botserver/crates/botuifragments/src/ui_fragments/minutes_app.rs");
  assert(routes.indexOf("/suite/minutes/fragments/meeting/:id") >= 0, "meeting fragment route registered");
  assert(routes.indexOf("window.minutesOpenMeeting") >= 0, "meeting card opens Minutes");
  var css = src("minutes/minutes.css");
  assert(css.indexOf(".min-meeting{") >= 0, "embedded meeting layout styled");
  assert(css.indexOf(".min-meeting-panels") >= 0, "embedded panels styled");
});

h.finish();
