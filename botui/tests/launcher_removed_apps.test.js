"use strict";

// #3377/#3378/#3424/#3430/#3432/#3436 — static launcher guard.
//
// The product removed or demoted several launcher entries. This test proves
// that no launcher surface still advertises a removed app, that the removed
// ids survive only as deep-link aliases/notices, and that the product files,
// registry and locale catalogs agree.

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

const REMOVED = ["clock-widget", "concierge", "compliance"];
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

// Launcher and discovery surfaces: none may list a removed app as an entry.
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

for (const id of REMOVED) {
  // An entry would look like `id: "<removed>"` (JS) or a data attribute.
  check(!new RegExp(`\\bid:\\s*["']${id}["']`).test(launcher),
    `no launcher entry keeps id ${id}`);
  check(launcher.indexOf(`/suite/${id}/`) === -1,
    `no launcher links /suite/${id}/`);
}

// Removed apps keep resolving through the alias map / friendly notice.
const registry = read("botui/ui/suite/js/window-manager/01_registry.js");
check(/"clock-widget":\s*"clock"/.test(registry),
  "clock-widget deep link aliases to clock (#3424)");
check(/REMOVED_APPS\s*=/.test(registry),
  "removed apps have a friendly notice map (#3430, #3432)");
check(/concierge:\s*\{/.test(registry) && /compliance:\s*\{/.test(registry),
  "concierge and compliance deep links explain the removal");
check(/PIN_ALIASES\s*=/.test(registry) && /minutes:\s*"meet"/.test(registry),
  "stored Minutes pins migrate to Meet (#3377)");
check(/APP_ALIASES\s*=/.test(registry), "deep-link alias table exists");
check(/isAdminAppId/.test(registry) && /canSeeAdminApps/.test(registry),
  "admin-only launcher visibility exists (#3436)");

// The registry API is the source of truth: no removed AppSpec remains.
const entries = read("botserver/src/apps/registry/entries.rs") +
  read("botserver/src/apps/registry/entries_extra.rs");
for (const id of REMOVED) {
  check(!new RegExp(`id:\\s*"${id}"`).test(entries),
    `Rust registry has no ${id} AppSpec`);
}
check(/id: "clock",/.test(entries) && !/clock-widget/.test(entries.replace(/\/\/.*$/gm, "")),
  "exactly one Clock registry entry (#3424)");
check(/app_internal\(AppSpec \{\s*\n\s*id: "preview"/.test(entries),
  "Preview is internal, not a launcher app (#3378)");
check(/app_internal\(AppSpec \{\s*\n\s*id: "minutes"/.test(entries),
  "Minutes is internal, not a launcher app (#3377)");
check(/app_admin\(AppSpec \{\s*\n\s*id: "events"/.test(entries) &&
  /Event stream \(Admin\)/.test(entries),
  "Events is an admin console with a truthful title (#3436)");

// Product profiles: exactly one clock id, no removed ids.
for (const file of ["botserver/.product", "botserver/.product.desktop-local"]) {
  const product = read(file);
  for (const id of REMOVED) {
    check(product.indexOf(`,${id},`) === -1 && !new RegExp(`=${id}[,\\n]`).test(product),
      `${file} does not advertise ${id}`);
  }
  const apps = ((product.match(/^apps=(.*)$/m) || [])[1] || "").split(",").map((s) => s.trim());
  check(apps.indexOf("clock") !== -1, `${file} advertises Clock (#3424)`);
  check(apps.indexOf("preview") === -1, `${file} does not pin Preview (#3378)`);
}

// The removed surfaces are gone, including the duplicate widget file.
check(!exists("botui/ui/suite/concierge"), "concierge/ directory removed (#3430)");
check(!exists("botui/ui/suite/compliance"), "compliance/ directory removed (#3432)");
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

// i18n: every catalog has the cleanup keys and no removed app keys.
for (const locale of LOCALES) {
  const apps = read(`botlib/locales/${locale}/apps.ftl`);
  check(/app-events-name = /.test(apps), `${locale}: events title key`);
  check(/app-removed-title = /.test(apps), `${locale}: removed-app title key`);
  check(/app-admin-only-title = /.test(apps), `${locale}: admin-only key`);
  for (const prefix of ["app-clock-widget-", "app-concierge-", "app-compliance-"]) {
    check(apps.indexOf(prefix) === -1, `${locale}: no ${prefix} key`);
  }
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
