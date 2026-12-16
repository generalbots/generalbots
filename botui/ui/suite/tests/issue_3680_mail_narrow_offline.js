"use strict";
/* #3680 — Mail follows its shell container in a narrow app window so the
 * drawer/toolbar fit a 360px window even when the browser viewport is wide.
 * Run: node botui/ui/suite/tests/issue_3680_mail_narrow_offline.js */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;
var css = fs.readFileSync(path.resolve(__dirname, "../mail/mail/12_mail_narrow.css"), "utf8");
var js = fs.readFileSync(path.resolve(__dirname, "../mail/modules/12_mail_ui.js"), "utf8");
var manifest = fs.readFileSync(path.resolve(__dirname, "../mail/mail.css"), "utf8");

test("the compact mail drawer follows the mail shell container", function () {
  assert(/12_mail_narrow\.css/.test(manifest), "the compact container rules are imported");
  assert(/container:\s*mail-shell\s*\/\s*inline-size/.test(css), "the shell is a named container");
  assert(/@container mail-shell \(max-width: 720px\)[\s\S]*?\.mail-layout[\s\S]*?grid-template-columns:\s*minmax\(0,\s*1fr\)/.test(css),
    "the layout collapses to one column in the container");
  assert(/@container mail-shell[\s\S]*?\.mail-mobile-actions\s*\{[^}]*display:\s*flex/.test(css),
    "the drawer toggle stays reachable");
  assert(/@container mail-shell[\s\S]*?\.mail-sidebar\s*\{[^}]*position:\s*fixed/.test(css),
    "the sidebar becomes an off-canvas drawer");
});

test("mail detects a narrow app window without a narrow browser viewport", function () {
  assert(/shell\.clientWidth <= 720/.test(js), "mobile() checks the shell width");
  assert(/ResizeObserver/.test(js) && /shellObserver/.test(js), "app-window resizes reapply the rail state");
});

h.finish();
