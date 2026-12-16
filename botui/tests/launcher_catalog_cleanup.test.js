"use strict";

// #3377/#3378/#3424/#3430/#3432/#3436 — post-deploy assertion for the SERVER
// catalog builder.
//
// `botui/tests/launcher_removed_apps.test.js` guards the frontend and the raw
// Rust registry. This test goes one level up: it reads the Rust registry data
// and the shipped `.product*` profiles, applies the same classification that
// `botserver/src/apps/catalog_handler.rs` publishes on `/api/apps/catalog`,
// and proves the launcher-facing catalog cannot advertise the retired ids.
//
// Offline (default): no DB, no cargo, no network. It parses the sources.
// Live (opt-in): set GB_CATALOG_URL + GB_TEST_TOKEN to fetch the deployed
// catalog and fail on a removed id that is still pinned, printing the exact
// offending JSON entry. Run it after a deploy:
//
//   GB_CATALOG_URL=https://host GB_TEST_TOKEN=<bearer> \
//     node botui/tests/launcher_catalog_cleanup.test.js
//
// Do not edit product_matrix.py or the registry to make this pass.

const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const squash = (text) => text.replace(/\s+/g, " ");

const REMOVED = ["clock-widget", "concierge", "compliance", "templates"];
const CORE_APPS = new Set(["about", "auth", "settings"]);
const ADMIN_TITLE = "Event stream (Admin)";
const REGISTRY_FILES = [
  "botserver/src/apps/registry/entries.rs",
  "botserver/src/apps/registry/entries_extra.rs",
];

let passed = 0;
let failed = 0;
function check(condition, label, detail) {
  if (condition) {
    passed++;
    return true;
  }
  failed++;
  console.error("FAIL " + label + (detail ? ": " + detail : ""));
  return false;
}

// ---------------------------------------------------------------------------
// Registry source -> data model
// ---------------------------------------------------------------------------

function matchingBrace(source, openIndex) {
  let depth = 0;
  let inString = false;
  let escaped = false;
  for (let i = openIndex; i < source.length; i++) {
    const ch = source[i];
    if (inString) {
      if (escaped) escaped = false;
      else if (ch === "\\") escaped = true;
      else if (ch === '"') inString = false;
      continue;
    }
    if (ch === '"') inString = true;
    else if (ch === "{") depth++;
    else if (ch === "}" && --depth === 0) return i;
  }
  return -1;
}

const VISIBILITY = {
  app: "preview",
  app_always: "always",
  app_internal: "internal",
  app_admin: "admin",
};

function parseRegistry() {
  const apps = [];
  for (const rel of REGISTRY_FILES) {
    const source = read(rel);
    const marker = /AppSpec\s*\{/g;
    let match;
    while ((match = marker.exec(source)) !== null) {
      const open = match.index + match[0].length - 1;
      const close = matchingBrace(source, open);
      if (close < 0) continue;
      const body = source.slice(open + 1, close);
      const id = (body.match(/\bid:\s*"([^"]*)"/) || [])[1];
      const title = (body.match(/\btitle:\s*"([^"]*)"/) || [])[1];
      const url = (body.match(/\burl:\s*"([^"]*)"/) || [])[1];
      // The constructor is the text immediately before `AppSpec {`, e.g.
      // app_admin(, app_internal(, app_always(, app(, optionally wrapped in
      // with_launcher_default( or requiring(...).
      const prefix = source.slice(Math.max(0, match.index - 200), match.index);
      const ctor =
        /(?:(with_launcher_default)\(\s*)?(app_admin|app_internal|app_always|app)\(\s*$/.exec(
          prefix,
        );
      if (!id || !title || !ctor) continue;
      apps.push({
        id,
        title,
        url: url || "",
        launcher_visibility: VISIBILITY[ctor[2]],
        launcher_default_flag: ctor[1] === "with_launcher_default",
      });
    }
  }
  return apps;
}

const registryApps = parseRegistry();

// ---------------------------------------------------------------------------
// The catalog mapping published by catalog_handler.rs (#2097, #3555)
// ---------------------------------------------------------------------------

function parseProfile(rel) {
  const raw = read(rel);
  const line = (key) => {
    const found = raw.match(new RegExp("^" + key + "=(.*)$", "m"));
    return found
      ? found[1]
          .split(",")
          .map((id) => id.trim())
          .filter(Boolean)
      : [];
  };
  return {
    file: rel,
    apps: line("apps"),
    preview: line("preview_apps"),
    hidden: line("hidden_apps"),
  };
}

// Mirrors the per-entry mapping in catalog_handler.rs. Availability is assumed
// true: a component-provisioning check needs the running image, which this
// offline assertion cannot know.
function buildCatalogRows(apps, profile) {
  const hidden = new Set(profile.hidden);
  const enabled = new Set(profile.apps.filter((id) => !hidden.has(id)));
  return apps.map((app) => {
    const core = CORE_APPS.has(app.id);
    const always = app.launcher_visibility === "always";
    const internalOrAdmin =
      app.launcher_visibility === "internal" ||
      app.launcher_visibility === "admin";
    const isHidden = hidden.has(app.id);
    const isEnabled = !isHidden && (core || always || enabled.has(app.id));
    return {
      id: app.id,
      title: app.title,
      launcher_visibility: app.launcher_visibility,
      discoverable: !internalOrAdmin,
      launcher_default:
        !internalOrAdmin &&
        (core || always || enabled.has(app.id) || app.launcher_default_flag),
      enabled: isEnabled,
      preview: !core && !isHidden && !isEnabled && !internalOrAdmin,
      hidden: isHidden,
    };
  });
}

const profileFiles = fs
  .readdirSync(path.join(ROOT, "botserver"))
  .filter((name) => name.startsWith(".product") && name !== ".product.matrix")
  .map((name) => path.join("botserver", name))
  .sort();

// Guard the mapping itself, not only our copy of it: if the server builder
// stops honouring discoverability, this offline test must fail too.
const catalogSource = squash(read("botserver/src/apps/catalog_handler.rs"));
check(
  catalogSource.includes("let is_internal_or_admin = !a.is_discoverable();"),
  "server catalog derives is_internal_or_admin from is_discoverable()",
);
check(
  catalogSource.includes(
    '"launcher_default": !is_internal_or_admin && (core || always || enabled.contains(id) || a.launcher_default),',
  ),
  "server catalog gates launcher_default on is_internal_or_admin",
);
check(
  catalogSource.includes('"discoverable": a.is_discoverable(),'),
  "server catalog publishes the discoverability verdict",
);
check(
  catalogSource.includes('"launcher_visibility": a.launcher_visibility,'),
  "server catalog publishes the registry visibility",
);
check(
  catalogSource.includes('"title": a.title,'),
  "server catalog publishes the registry title",
);

// ---------------------------------------------------------------------------
// Offline assertions: registry data
// ---------------------------------------------------------------------------

check(registryApps.length >= 60, "parsed the full registry", String(registryApps.length));
const registryById = new Map();
const duplicateIds = [];
for (const app of registryApps) {
  if (registryById.has(app.id)) duplicateIds.push(app.id);
  else registryById.set(app.id, app);
}
check(duplicateIds.length === 0, "registry ids are unique", duplicateIds.join(", "));

for (const id of REMOVED) {
  check(!registryById.has(id), `registry excludes retired id "${id}"`);
}

const clocks = registryApps.filter((app) => app.id === "clock");
check(clocks.length === 1, "Clock is registered exactly once (#3424)", String(clocks.length));
check(
  clocks.length === 1 && clocks[0].launcher_visibility === "always",
  "Clock is an always-visible launcher app (#3424)",
);
check(
  clocks.length === 1 && clocks[0].url === "/suite/clock/clock.html",
  "Clock keeps the single /suite/clock route (#3424)",
);

const events = registryById.get("events");
check(events != null, "Events is registered (deep link still resolves)");
check(
  events != null && events.launcher_visibility === "admin",
  "Events is admin-only (#3436)",
  events && events.launcher_visibility,
);
check(
  events != null && events.title === ADMIN_TITLE,
  `Events uses the truthful title "${ADMIN_TITLE}" (#3436)`,
  events && events.title,
);
check(
  events != null && events.launcher_visibility !== "always",
  "Events is never pinned by a launcher (#3436)",
);

for (const id of ["preview", "minutes"]) {
  const app = registryById.get(id);
  check(app != null, `${id} stays registered for deep links`);
  check(
    app != null && app.launcher_visibility === "internal",
    `${id} is app_internal, not a launcher default (#3377/#3378)`,
    app && app.launcher_visibility,
  );
}

// ---------------------------------------------------------------------------
// Offline assertions: product profiles + catalog rows
// ---------------------------------------------------------------------------

check(profileFiles.length >= 2, "found the shipped product profiles", profileFiles.join(", "));

for (const rel of profileFiles) {
  const profile = parseProfile(rel);
  const appsSet = new Set(profile.apps);
  const rows = buildCatalogRows(registryApps, profile);
  const rowsById = new Map(rows.map((row) => [row.id, row]));
  const label = path.basename(rel);

  for (const id of REMOVED) {
    check(!appsSet.has(id), `${label} apps= does not advertise "${id}"`);
    check(
      !rowsById.has(id),
      `${label} catalog cannot emit retired id "${id}"`,
      JSON.stringify(rowsById.get(id)),
    );
  }

  check(appsSet.has("clock") || rowsById.get("clock")?.hidden === true,
    `${label} accounts for Clock (#3424)`);

  for (const id of ["events", "preview", "minutes"]) {
    const row = rowsById.get(id);
    check(row != null, `${label} catalog still resolves "${id}"`);
    if (!row) continue;
    check(
      row.launcher_default === false,
      `${label} catalog does not pin "${id}" (launcher_default false)`,
      JSON.stringify(row),
    );
    check(
      row.discoverable === false,
      `${label} catalog marks "${id}" undiscoverable`,
      JSON.stringify(row),
    );
    check(
      row.preview === false,
      `${label} catalog does not expose "${id}" as a preview tile`,
      JSON.stringify(row),
    );
  }

  if (profile.apps.includes("clock")) {
    const clockRow = rowsById.get("clock");
    check(
      clockRow != null && clockRow.launcher_default === true,
      `${label} catalog pins the single Clock surface`,
      clockRow && JSON.stringify(clockRow),
    );
  }
}

// ---------------------------------------------------------------------------
// Live probe: the deployed /api/apps/catalog
// ---------------------------------------------------------------------------

const { runLiveProbe } = require("./lib/catalog_live_probe");

(async () => {
  await runLiveProbe({
    base: process.env.GB_CATALOG_URL,
    token: process.env.GB_TEST_TOKEN,
    removed: REMOVED,
    adminTitle: ADMIN_TITLE,
    check,
  });
  if (failed) {
    console.error(`launcher_catalog_cleanup: ${failed} failed, ${passed} passed`);
    process.exit(1);
  }
  console.log(`launcher_catalog_cleanup: ${passed} checks passed`);
})();
