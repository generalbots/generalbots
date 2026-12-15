#!/usr/bin/env node
"use strict";

/*
 * #4126 — the desktop launcher footer showed a literal `U` and the generic
 * "User" for every signed-in profile, so two accounts were indistinguishable
 * next to the logout action.
 *
 * This loads the shipped launcher profile module (and the start-menu builder
 * that consumes it) in a Node vm and pins the contract:
 *   1. the label/initials come from the profile record;
 *   2. a profile without a display name falls back to the email local part;
 *   3. the generic label survives only while the identity is unresolved;
 *   4. two profiles render distinct labels/initials and never the shared "U";
 *   5. an open launcher repaints when the active profile changes;
 *   6. the rail publishes the snapshot and the menu delegates to it.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4126_launcher_profile_identity_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var createDocument = require("../../../tests/lib/mini_dom.js").createDocument;

var SUITE = path.resolve(__dirname, "..");
var passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function makeApp() {
  var doc = createDocument();
  var listeners = Object.create(null);
  var window = {
    document: doc,
    APPS_REGISTRY: [],
    productConfig: null,
    gbT: function (key, fallback) { return fallback; },
    addEventListener: function (type, fn) {
      (listeners[type] || (listeners[type] = [])).push(fn);
    },
    removeEventListener: function (type, fn) {
      listeners[type] = (listeners[type] || []).filter(function (item) { return item !== fn; });
    },
    dispatchEvent: function (event) {
      (listeners[event.type] || []).slice().forEach(function (fn) { fn(event); });
      return true;
    },
  };
  window.window = window;
  var WM = {
    APPS_REGISTRY: [],
    CATEGORY_LABELS: {},
    isCoreAppId: function () { return false; },
    isPreviewId: function () { return false; },
    canSeeAdminApps: function () { return false; },
    defineMethods: function (proto, methods) {
      Object.keys(methods).forEach(function (name) { proto[name] = methods[name]; });
    },
  };
  WM.WindowManager = function WindowManager() {};
  window.__GBWindowManager = WM;
  window.console = { error: function () {}, warn: function () {}, log: function () {} };
  window.setTimeout = function () { return 0; };
  window.clearTimeout = function () {};
  window.Intl = Intl;
  window.CustomEvent = function CustomEvent(type, init) {
    return { type: type, detail: init && init.detail };
  };
  vm.createContext(window);
  vm.runInContext(readSuite("js/window-manager/05a_start_menu_user.js"), window, {
    filename: "05a_start_menu_user.js",
  });
  vm.runInContext(readSuite("js/window-manager/05_start_menu.js"), window, {
    filename: "05_start_menu.js",
  });
  return { window: window, document: doc, WM: WM, profile: window.GBStartMenuUser };
}

function mountFooter(app) {
  var footer = app.document.createElement("div");
  footer.className = "start-menu-footer";
  footer.innerHTML = app.WM.startMenuUserFooterHTML() +
    '<div class="start-menu-power" role="button"></div>';
  app.document.body.appendChild(footer);
  return footer;
}

function footerState(app) {
  return {
    avatar: app.document.getElementById("startMenuAvatar").textContent,
    name: app.document.getElementById("startMenuUserName").textContent,
    aria: app.document.querySelector(".start-menu-user").getAttribute("aria-label"),
  };
}

var app = makeApp();
var profile = app.profile;

var maria = { display_name: "Maria Silva", email: "maria.silva@example.test" };
var joao = { display_name: "João Pereira", email: "joao.pereira@example.test" };

profile.setUser(maria);
var first = profile.current();
check(first.name === "Maria Silva", "the launcher names the signed-in profile, got " + first.name);
check(first.initials === "MS", "initials come from the profile record, got " + first.initials);
check(first.resolved === true, "a profile record resolves the label");

profile.setUser(joao);
var second = profile.current();
check(second.name === "João Pereira", "the second profile keeps its own name, got " + second.name);
check(second.initials === "JP", "the second profile keeps its own initials, got " + second.initials);
check(second.name !== first.name && second.initials !== first.initials,
  "two signed-in profiles never collapse onto one shared label/initial");

var emailOnly = { email: "ana.costa@example.test" };
profile.setUser(emailOnly);
var fromEmail = profile.current();
check(fromEmail.name === "Ana Costa", "a bare record falls back to the email local part, got " + fromEmail.name);
check(fromEmail.initials === "AC", "the email fallback also yields initials, got " + fromEmail.initials);
check(fromEmail.name !== "User", "the generic label is not used while an email exists");

profile.setUser({ username: "beatriz.alves" });
check(profile.current().name === "Beatriz Alves", "username is the next fallback before the generic label");
check(profile.current().initials === "BA", "the username fallback yields its own initials");

profile.setUser(null);
var unresolved = profile.current();
check(unresolved.name === "User", "the generic label is reserved for an unresolved identity");
check(unresolved.resolved === false, "an unresolved identity is reported as such");

profile.setUser({ display_name: "Élodie Müller" });
var unicode = profile.current();
check(unicode.initials === "ÉM", "Unicode initials stay whole, got " + unicode.initials);
profile.setUser({ display_name: "𐐀na 𐐁mes" });
check(profile.current().initials === "𐐀𐐁", "astral initials are not split into surrogate halves");
profile.setUser({ display_name: "Ana   Maria   Silva" });
check(profile.current().name === "Ana Maria Silva", "extra whitespace in the profile record is collapsed");

// The footer the launcher actually renders, before and after a switch.
app = makeApp();
profile = app.profile;
profile.setUser(maria);
mountFooter(app);
var renderedFirst = footerState(app);
check(renderedFirst.name === "Maria Silva", "the footer shows the profile name");
check(renderedFirst.avatar === "MS", "the avatar shows the profile initials");
check(renderedFirst.aria === "Maria Silva", "the account group is labelled with the current user");
check(app.WM.startMenuUserFooterHTML().indexOf('>U<') === -1,
  "the footer never renders the shared literal U");

profile.setUser(joao);
var renderedSecond = footerState(app);
check(renderedSecond.name === "João Pereira", "switching profile repaints an open launcher");
check(renderedSecond.avatar === "JP", "switching profile repaints the initials");
check(renderedSecond.name !== renderedFirst.name, "the repaint names the newly active account");
check(renderedSecond.aria === "João Pereira", "the accessible label follows the switch");

// A profile event is what the rail dispatches after /api/auth/me resolves.
app = makeApp();
profile = app.profile;
profile.setUser(maria);
mountFooter(app);
app.window.dispatchEvent({ type: "gb:user-profile", detail: { user: joao } });
check(footerState(app).name === "João Pereira", "the rail's profile event repaints the footer");
app.window.dispatchEvent({ type: "gb:session:ready", detail: { authenticated: true } });
check(footerState(app).name === "User", "a session change drops the previous account's name first");
app.window.dispatchEvent({ type: "gb:user-profile", detail: { user: maria } });
check(footerState(app).name === "Maria Silva", "the footer adopts the refreshed identity");

// A menu built after the rail already resolved (no event in flight) still
// adopts the snapshot when it opens.
app = makeApp();
profile = app.profile;
app.window.GBUserProfile = joao;
mountFooter(app);
check(footerState(app).name === "User", "an unpublished snapshot starts on the generic label");
profile.ensure();
check(footerState(app).name === "João Pereira", "opening the launcher adopts the rail's snapshot");
check(footerState(app).avatar === "JP", "adopting the snapshot also paints the initials");

// The launcher builder itself must delegate, not hardcode.
var builder = Object.create(app.WM.WindowManager.prototype);
builder.getRecentApps = function () { return []; };
profile.setUser(maria);
var htmlA = builder._buildStartMenuHTML();
profile.setUser(joao);
var htmlB = builder._buildStartMenuHTML();
check(htmlA.indexOf("Maria Silva") !== -1 && htmlA.indexOf("MS") !== -1,
  "the start-menu HTML renders the active profile");
check(htmlB.indexOf("João Pereira") !== -1 && htmlB.indexOf("JP") !== -1,
  "rebuilt start-menu HTML renders the new active profile");
check(htmlA !== htmlB, "two profiles never produce the same launcher footer");
check(htmlA.indexOf('start-menu-avatar">U<') === -1, "the hardcoded U initial is gone");

var menuSrc = readSuite("js/window-manager/05_start_menu.js");
check(menuSrc.indexOf("WM.startMenuUserFooterHTML()") !== -1,
  "the start menu delegates the footer to the profile module");
check(menuSrc.indexOf("WM.startMenuUserEnsure()") !== -1,
  "opening the launcher asks the rail to revalidate the identity");
check(menuSrc.indexOf("start-menu-avatar\">U<") === -1, "no literal U initial remains in the builder");

var railSrc = readSuite("js/sidebar_a_core.js");
check(railSrc.indexOf('window.dispatchEvent(new CustomEvent("gb:user-profile"') !== -1,
  "the rail publishes the resolved profile");
check(railSrc.indexOf("window.GBUserProfile = user || null;") !== -1,
  "the rail keeps the snapshot for surfaces that render first");

check(readSuite("desktop.html").indexOf("/suite/js/window-manager/05a_start_menu_user.js") !== -1,
  "the desktop shell loads the launcher profile module");

console.log("issue_4126_launcher_profile_identity_offline: " + passed + " checks passed");
