"use strict";

var h = require("./00_harness");

var SETTINGS = "botui/ui/suite/settings";
var PREVIEW = "botui/ui/suite/settings/main/08_preview.js";
var P01 = "botui/ui/suite/settings/partials/01_profile_security.html";
var P03 = "botui/ui/suite/settings/partials/03_appearance_storage.html";
var P06 = "botui/ui/suite/settings/partials/06_dialogs.html";
var RUNNER = "botui/ui/suite/tests/webtest-office-fidelity.js";
var GUARD = "botui/ui/suite/tests/webtest-office-fidelity/79_settings_showtoast_boot.js";

var GUARD_LINE = 'if (typeof showToast === "function") window.showToast = showToast;';
var ASSIGN = "window.showToast = showToast;";
var CALL = "showToast" + "(";
var QCALL = "window." + "showToast" + "(";

function contains(src, needle, msg) {
  h.assert(src.indexOf(needle) !== -1, (msg || "source must contain") + " <" + needle + ">");
}
function countIn(src, needle) { return src.split(needle).length - 1; }

function htmlFiles(dir, out) {
  h.fs.readdirSync(dir).forEach(function (name) {
    var full = h.path.join(dir, name);
    if (h.fs.statSync(full).isDirectory()) htmlFiles(full, out);
    else if (name.slice(-5) === ".html") out.push(full);
  });
  return out;
}

function hxOnAttrs(src) {
  var out = [];
  var at = 0;
  while (true) {
    var i = src.indexOf("hx-on", at);
    if (i === -1) break;
    var q = src.indexOf('="', i);
    h.assert(q !== -1 && q - i < 40, "hx-on without a quoted value at " + i);
    var end = src.indexOf('"', q + 2);
    h.assert(end !== -1, "unterminated hx-on value at " + i);
    out.push({ offset: i, value: src.slice(q + 2, end) });
    at = end + 1;
  }
  return out;
}

h.staticTest("showToast boot guard: every inline hx-on toast call is window-guarded", function () {
  var files = htmlFiles(h.path.join(h.REPO_DIR, SETTINGS), []);
  h.assert(files.length > 10, "the Settings surface must ship its HTML partials");
  var sites = 0;
  files.forEach(function (file) {
    var src = h.fs.readFileSync(file, "utf8");
    var rel = h.path.relative(h.REPO_DIR, file);
    hxOnAttrs(src).forEach(function (attr) {
      if (attr.value.indexOf(CALL) === -1) return;
      sites++;
      h.assertEqual(countIn(attr.value, CALL), countIn(attr.value, QCALL),
        "unguarded bare showToast call in " + rel + ": " + attr.value);
      h.assert(attr.value.indexOf("window.showToast &&") !== -1 ||
        attr.value.indexOf("&& window.showToast)") !== -1,
        "inline toast call must be guarded in " + rel + ": " + attr.value);
    });
  });
  h.assertGreater(sites, 3, "at least four inline toast call sites must be covered by the scan");
});

h.staticTest("showToast boot guard: the four named sites and the DNS site are guarded in place", function () {
  var p01 = h.readRepo(P01);
  var p03 = h.readRepo(P03);
  var p06 = h.readRepo(P06);
  var sites = [
    [p01, 'hx-on::after-request="if (event.detail.successful) { var m = window.gbT ? window.gbT(\'settings-profile-saved\', \'Profile updated\') : \'Profile updated\'; window.showToast && window.showToast(m); }"', "01 profile save"],
    [p01, 'hx-on::after-request="window.gbSettingsPasswordResult && window.gbSettingsPasswordResult(event)"', "01 password change"],
    [p01, 'hx-on::after-request="htmx.trigger(\'#sessions-list\', \'load\'); window.showToast && ' + QCALL, "01 revoke sessions guard"],
    [p03, 'hx-on::after-request="if (event.detail.successful && window.showToast) window.showToast((window.gbT || function (k, f) { return f; })(\'settings-notifications-saved\'', "03 notifications saved guard"],
    [p06, 'hx-on::after-request="if(event.detail.successful) { document.getElementById(\'register-dns-modal\').close(); window.showToast && ' + QCALL, "06 DNS guard"],
  ];
  sites.forEach(function (site) {
    contains(site[0], site[1], site[2] + " inline handler must be window-guarded");
  });
  contains(p03, "'settings-notifications-saved', 'Notification preferences saved'",
    "site 03 must reuse the existing i18n key and English fallback");
  h.assertEqual(countIn(p03, "'settings-notifications-saved'"), 1,
    "site 03 must not duplicate the i18n key");
});

h.staticTest("showToast boot guard: 08_preview.js cannot clobber the global with undefined", function () {
  var preview = h.readRepo(PREVIEW);
  h.assertEqual(countIn(preview, ASSIGN), 1, "08_preview.js must assign the global exactly once");
  var at = preview.indexOf(ASSIGN);
  h.assert(at !== -1, "08_preview.js must still install the full showToast implementation");
  h.assert(preview.indexOf(GUARD_LINE) !== -1,
    "the showToast assignment must be guarded by a typeof-function check");
  h.assertEqual(preview.indexOf(GUARD_LINE) + GUARD_LINE.length, at + ASSIGN.length,
    "the guarded line is the single showToast assignment");
  contains(preview, "var showToast = S.showToast;", "the full implementation is still sourced from S.showToast");
  contains(preview, "togglePreviewMode", "08_preview.js API preserved");
  contains(preview, "gb-preview-changed", "08_preview.js preview wiring preserved");
});

h.staticTest("showToast boot guard is wired in and stays small and scoped", function () {
  var src = h.readRepo(GUARD);
  h.assert(src.length > 3000, "guard must be a non-trivial assertion set");
  h.assert(src.split("\n").length < 450, "guard must stay under 450 lines");
  var runner = h.readRepo(RUNNER);
  contains(runner, 'require("./webtest-office-fidelity/79_settings_showtoast_boot");',
    "the guard must be registered in webtest-office-fidelity.js to run in CI");
  [P01, P03, P06, PREVIEW].forEach(function (path) {
    var lines = h.readRepo(path).split("\n").length;
    h.assert(lines < 450, path + " must stay under 450 lines, got " + lines);
  });
  h.assertEqual(countIn(h.readRepo(P01), "window.showToast && " + QCALL), 2,
    "both profile/security toast calls are preserved");
});

h.note("showToast boot regression: every inline hx-on toast call in the Settings surface is guarded with window.showToast, and 08_preview.js no longer clobbers an existing global. Live Chrome settings-open smoke test (zero pageerrors) still belongs to the driver; no browser/server/cargo used here.");
