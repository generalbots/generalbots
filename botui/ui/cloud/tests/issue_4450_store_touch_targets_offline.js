"use strict";
/* #4450 — Store calculator choices remain usable as phone touch targets. */
var h = require("../../suite/tests/shared_ui_harness");
var fs = require("fs");
var path = require("path");
var profileCss = fs.readFileSync(path.resolve(__dirname, "../css/cloud-store-partials/01_store-right.css"), "utf8");
var packageCss = fs.readFileSync(path.resolve(__dirname, "../css/cloud-store-partials/02_calc-vps-btn.css"), "utf8");
var test = h.test, assert = h.assert;

test("Store profile and package choices meet the 44px touch target", function () {
  var profile = profileCss.match(/\.calc-prof-btn\s*\{([^}]*)\}/);
  var pkg = packageCss.match(/\.calc-pkg-btn\s*\{([^}]*)\}/);
  assert(profile && /min-height:\s*44px/.test(profile[1]), "profile controls have 44px minimum height");
  assert(pkg && /min-height:\s*44px/.test(pkg[1]), "package controls have 44px minimum height");
  assert(/\.calc-prof-btn:focus-visible\s*\{[^}]*outline:\s*2px solid var\(--id-accent\)/.test(profileCss),
    "profile controls expose a visible keyboard focus ring");
  assert(/\.calc-pkg-btn:focus-visible\s*\{[^}]*outline:\s*2px solid var\(--id-accent\)/.test(packageCss),
    "package controls expose a visible keyboard focus ring");
});

h.finish();
