"use strict";

// #3377/#3378/#3424/#3436 — static launcher guard.
//
// Proves the registry carries only live app ids, the browser ships no legacy
// alias or removed-app maps, and the product files, registry and locale
// catalogs agree on the current surface.

const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));

let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) passed++;
  else {
    failed++;
    console.error("FAIL " + label);
  }
}

const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

// Launcher and discovery surfaces.
const LAUNCHER_FILES = [
  "botui/ui/suite/js/window-manager/01_registry.js",
  "botui/ui/suite/js/window-manager/05_start_menu.js",
  "botui/ui/suite/js/window-manager/06_deeplinks.js",
  "botui/ui/suite/js/sidebar-apps.js",
  "botui/ui/suite/js/command-palette.js",
  "botui/ui/suite/js/spotlight.js",
  "botui/ui/suite/js/pinned-launcher.js",
  "botui/ui/suite/js/widget-registry.js",
  "botui/ui/suite/js/launcher-apps-prefs.js",
  "botui/ui/suite/desktop.html",
];
const launcher = LAUNCHER_FILES.map(read).join("\n");

// No legacy alias or removed-app map may survive in the registry.
const registry = read("botui/ui/suite/js/window-manager/01_registry.js");
check(!/APP_ALIASES\s*=/.test(registry), "no deep-link alias table in the registry");
check(!/APP_ALIAS_PARAMS\s*=/.test(registry), "no alias params table in the registry");
check(!/PIN_ALIASES\s*=/.test(registry), "no pin alias table in the registry");
check(!/REMOVED_APPS\s*=/.test(registry), "no removed-app notice map in the registry");
check(/isAdminAppId/.test(registry) && /canSeeAdminApps/.test(registry),
  "admin-only launcher visibility exists (#3436)");
check(!new RegExp("clock" + "-widget").test(launcher), "no legacy clock widget id in launcher surfaces");

// The registry API is the source of truth: one Clock entry, no duplicate tile.
const entries = read("botserver/src/apps/registry/entries.rs") +
  read("botserver/src/apps/registry/entries_extra.rs");
check(/id: "clock",/.test(entries) && !new RegExp("clock" + "-widget").test(entries.replace(/\/\/.*$/gm, "")),
  "exactly one Clock registry entry (#3424)");
check(/app_internal\(AppSpec \{\s*\n\s*id: "preview"/.test(entries),
  "Preview is internal, not a launcher app (#3378)");
check(/app_internal\(AppSpec \{\s*\n\s*id: "minutes"/.test(entries),
  "Minutes is internal, not a launcher app (#3377)");
check(/app_admin\(AppSpec \{\s*\n\s*id: "events"/.test(entries) &&
  /Event stream \(Admin\)/.test(entries),
  "Events is an admin console with a truthful title (#3436)");

// Product profiles keep the single Clock id.
for (const file of ["botserver/.product", "botserver/.product.desktop-local"]) {
  const product = read(file);
  const apps = ((product.match(/^apps=(.*)$/m) || [])[1] || "").split(",").map((s) => s.trim());
  check(apps.indexOf("clock") !== -1, `${file} advertises Clock (#3424)`);
  check(apps.indexOf("preview") === -1, `${file} does not pin Preview (#3378)`);
}

// Removed surfaces stay gone.
check(!exists("botui/ui/suite/widgets/clock.html"), "duplicate widget/clock.html removed (#3424)");
check(!exists("botui/ui/suite/events/events-launcher.js"),
  "events self-registration launcher removed (#3436)");
check(read("botui/ui/suite/desktop.html").indexOf("events-launcher.js") === -1,
  "desktop does not load the events launcher (#3436)");

// One Clock implementation serves the widget as well.
const clockHtml = read("botui/ui/suite/clock/clock.html");
const clockJs = read("botui/ui/suite/clock/clock.js");
check(/clock\.js/.test(clockHtml) && /widget=1/.test(clockJs),
  "Clock app renders the widget view (#3424)");
check(/clock\/clock\.html\?widget=1/.test(read("botui/ui/suite/js/widget-registry.js")),
  "desktop widget uses the Clock app (#3424)");
check(/migrate\(/.test(read("botui/ui/suite/js/widget-registry.js")),
  "stored widget layouts migrate to clock (#3424)");

// #3420 — preferences are scoped by organization AND account.
const prefs = read("botui/ui/suite/js/launcher-apps-prefs.js");
check(/SCOPED_PREFIX/.test(prefs) && /org/.test(prefs) && /user/.test(prefs),
  "disabled-app preferences are scoped by organization and account");
check(/gb:session:ready/.test(prefs), "preferences reload on session change");
check(/migrateLegacy/.test(prefs), "old global preferences migrate once");

// #3377 — Minutes is embedded in the meeting details.
const meetTemplates = read("botui/ui/suite/meet/meet-templates.js");
const meetMinutes = read("botui/ui/suite/meet/meet-minutes.js");
check(/minutes-panel/.test(meetTemplates) &&
  /minutes\/fragments\/meeting\//.test(meetMinutes),
  "Meet meeting details embed Minutes");
check(/suite\/minutes\/fragments\/upcoming/.test(meetTemplates),
  "Meet's scheduled meetings use the real Minutes data");
const minutesRoutes = read("botserver/crates/botuifragments/src/ui_fragments/minutes_app.rs");
check(/fragments\/meeting\/:id/.test(minutesRoutes),
  "meeting-minutes fragment route is registered");

// i18n: every catalog has the current cleanup keys.
for (const locale of LOCALES) {
  const apps = read(`botlib/locales/${locale}/apps.ftl`);
  check(/app-events-name = /.test(apps), `${locale}: events title key`);
  check(/app-admin-only-title = /.test(apps), `${locale}: admin-only key`);
  const meet = read(`botlib/locales/${locale}/meet.ftl`);
  check(/meet-minutes = /.test(meet) && /meet-minutes-empty = /.test(meet),
    `${locale}: Meet minutes keys`);
  const minutes = read(`botlib/locales/${locale}/suite-apps-extra.ftl`);
  check(/minutes-meeting-heading = /.test(minutes) && /minutes-meeting-open = /.test(minutes),
    `${locale}: embedded Minutes keys`);
}

if (failed) {
  console.error(`launcher_removed_apps: ${failed} failed, ${passed} passed`);
  process.exit(1);
}
console.log(`launcher_removed_apps: ${passed} checks passed`);
