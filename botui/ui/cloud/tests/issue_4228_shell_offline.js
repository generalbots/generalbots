"use strict";
/* #4228 — Shared Cloud drawer remains usable and non-blocking on mobile.
 * Run: node botui/ui/cloud/tests/issue_4228_shell_offline.js */
var h = require("../../suite/tests/shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;
var css = fs.readFileSync(path.resolve(__dirname, "../css/cloud-shell/04_responsive.css"), "utf8");
var nav = fs.readFileSync(path.resolve(__dirname, "../js/cloud-shell-nav.js"), "utf8");

test("closed mobile navigation cannot intercept page input", function () {
  assert(/\.cloud-shell \.mgmt-sidebar\.cloud-rail\s*\{[^}]*pointer-events:\s*none/.test(css),
    "the closed drawer ignores pointer input");
  assert(/\.cloud-shell\.is-drawer-open \.mgmt-sidebar\.cloud-rail\s*\{[^}]*pointer-events:\s*auto/.test(css),
    "the open drawer accepts pointer input");
});

test("drawer overlay controls remain above the navigation layer", function () {
  assert(/\.cloud-shell\.is-drawer-open \.cloud-menu-button\s*\{[^}]*z-index:\s*61/.test(css),
    "the menu control stays above the drawer");
  assert(/setupDrawer\(\)/.test(nav) && /api\.closeDrawer\(true\)/.test(nav),
    "drawer close controls retain their close behavior");
});

test("mobile drawer announces modal state and restores the navigation landmark", function () {
  assert(/state\.rail\.setAttribute\('role', 'dialog'\)/.test(nav),
    "opening the drawer exposes dialog semantics");
  assert(/state\.rail\.setAttribute\('aria-modal', 'true'\)/.test(nav),
    "the open drawer is announced as modal");
  assert(/state\.rail\.setAttribute\('role', 'navigation'\)/.test(nav) &&
    /state\.rail\.removeAttribute\('aria-modal'\)/.test(nav),
    "closing the drawer restores the navigation landmark");
  assert(/event\.key === 'Escape'.*?api\.closeDrawer\(true\)/s.test(nav),
    "Escape closes the drawer and returns focus to its invoker");
  assert(/target\.focus\(\)/.test(nav) && /state\.lastFocus = null/.test(nav),
    "drawer close restores the recorded focus target and clears it");
  assert(/state\.lastFocus = state\.menuButton && document\.contains\(state\.menuButton\)/.test(nav),
    "focus returns to the menu button even after pointer activation");
});

test("brand and short footer labels preserve a 44px target on both axes", function () {
  [["01_base.css", ".cloud-rail-brand"], ["02_nav.css", ".cloud-shell .cloud-footer-links a"]]
    .forEach(function (entry) {
      var source = fs.readFileSync(path.resolve(__dirname, "../css/cloud-shell", entry[0]), "utf8");
      var rule = source.split(entry[1] + " {")[1].split("}")[0];
      assert(rule.includes("min-width: 44px") && rule.includes("min-height: 44px"),
        entry[1] + " retains the full touch area");
    });
});

h.finish();
