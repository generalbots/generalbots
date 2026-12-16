#!/usr/bin/env node
"use strict";

/*
 * #3420 — Desktop launcher disabled-app preferences are scoped to the
 * account *and* the organization.
 *
 * Executes the committed botui/ui/suite/js/launcher-apps-prefs.js against a
 * deterministic in-memory localStorage and session. Covers the acceptance
 * bullets that have a committed surface:
 *
 *   - user A disables an app; user B on the same device is independent;
 *   - the same account in another organization is independent;
 *   - session changes drop the cached id list and reload the new scope;
 *   - the organization returned by /api/auth/me refines the scope;
 *   - the legacy global key migrates once into the first signed-in scope and
 *     is removed so it cannot leak to the next identity.
 *
 * Run: node botui/ui/suite/tests/issue_3420_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SOURCE = path.join(ROOT, "botui/ui/suite/js/launcher-apps-prefs.js");
const CODE = fs.readFileSync(SOURCE, "utf8");

let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function flush() {
  return new Promise((resolve) => setImmediate(resolve));
}

function makeStore(initial) {
  const data = Object.assign({}, initial || {});
  return {
    data,
    getItem(key) {
      return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
    },
    setItem(key, value) {
      data[key] = String(value);
    },
    removeItem(key) {
      delete data[key];
    },
  };
}

function makeWorld(store, session) {
  const listeners = {};
  const events = [];
  const world = {
    session: Object.assign({}, session),
    authOrg: null,
  };
  function CustomEvent(type, options) {
    this.type = type;
    this.detail = (options && options.detail) || {};
  }
  const sandbox = {
    console,
    CustomEvent,
    fetch() {
      return Promise.resolve({
        ok: true,
        json() {
          return Promise.resolve(
            world.authOrg ? { organization_id: world.authOrg } : {}
          );
        },
      });
    },
    localStorage: {
      getItem(key) {
        return store.getItem(key);
      },
      setItem(key, value) {
        store.setItem(key, value);
      },
      removeItem(key) {
        store.removeItem(key);
      },
    },
    addEventListener(type, fn) {
      (listeners[type] = listeners[type] || []).push(fn);
    },
    dispatchEvent(event) {
      events.push(event);
      (listeners[event.type] || []).forEach((fn) => fn(event));
    },
    GBLauncherAppsPrefs: {},
    __GB_SESSION__: world.session,
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(CODE, sandbox, { filename: SOURCE });

  world.prefs = sandbox.GBLauncherAppsPrefs;
  world.setSession = function (next) {
    world.session = Object.assign({}, next);
    sandbox.__GB_SESSION__ = world.session;
  };
  world.setAuthOrg = function (org) {
    world.authOrg = org;
  };
  world.sessionReady = function () {
    sandbox.dispatchEvent(new CustomEvent("gb:session:ready"));
  };
  world.events = events;
  return world;
}

async function main() {
  /* ── Account isolation inside one organization ──────────────────────── */
  const store = makeStore();
  const worldA = makeWorld(store, { user_id: "user-a", org_id: "org-1" });
  await flush();
  const prefsA = worldA.prefs;
  prefsA.setEnabled("mail", false);
  check(prefsA.isEnabled("mail") === false, "user A disables mail");
  check(
    store.getItem("gb_launcher_disabled_apps:org-1:user-a") === '["mail"]',
    "the list is stored under both org and account"
  );

  const worldB = makeWorld(store, { user_id: "user-b", org_id: "org-1" });
  await flush();
  check(worldB.prefs.isEnabled("mail") === true,
    "user B does not inherit user A's disabled app");
  check(worldB.prefs.disabled().length === 0, "user B starts with an empty list");

  /* ── The same account in another organization is isolated ───────────── */
  const worldAOrg2 = makeWorld(store, { user_id: "user-a", org_id: "org-2" });
  await flush();
  check(worldAOrg2.prefs.isEnabled("mail") === true,
    "the same account in another organization starts clean");
  worldAOrg2.prefs.setEnabled("mail", false);
  check(
    store.getItem("gb_launcher_disabled_apps:org-2:user-a") === '["mail"]',
    "the second organization gets its own scoped key"
  );
  check(
    store.getItem("gb_launcher_disabled_apps:org-1:user-a") === '["mail"]',
    "the first organization's key is unchanged"
  );

  /* ── A session change drops the cached list and reloads the new scope ─ */
  worldA.setSession({ user_id: "user-b", org_id: "org-1" });
  worldA.sessionReady();
  await flush();
  check(worldA.prefs.isEnabled("mail") === true,
    "an in-session account switch immediately drops the cached A list");
  check(
    worldA.prefs.scopedStorageKey() === "gb_launcher_disabled_apps:org-1:user-b",
    "the in-session switch moves to user B's scoped key"
  );
  worldA.setSession({ user_id: "user-a", org_id: "org-1" });
  worldA.sessionReady();
  await flush();
  check(worldA.prefs.isEnabled("mail") === false,
    "switching back to A restores A's own scoped list");
  check(
    worldA.prefs.scopedStorageKey() === "gb_launcher_disabled_apps:org-1:user-a",
    "the cache is recomputed from the session each time"
  );

  /* ── /api/auth/me refines the organization for cloud sessions ───────── */
  worldA.setSession({ user_id: "user-b", org_id: "org-1" });
  worldA.setAuthOrg("org-9-cloud");
  worldA.sessionReady();
  await flush();
  await flush();
  check(
    worldA.prefs.scopedStorageKey() ===
      "gb_launcher_disabled_apps:org-9-cloud:user-b",
    "the organization from /api/auth/me refines the scope"
  );
  check(worldA.prefs.isEnabled("mail") === true,
    "the cloud organization does not inherit either local organization's list"
  );
  worldA.prefs.setEnabled("calendar", false);
  check(
    store.getItem("gb_launcher_disabled_apps:org-9-cloud:user-b") ===
      '["calendar"]',
    "the refined scope persists under the server organization"
  );

  /* ── Legacy migration is one-way and cannot leak sideways ───────────── */
  const legacyStore = makeStore({
    gb_launcher_disabled_apps: JSON.stringify(["docs"]),
  });
  const migrated = makeWorld(legacyStore, { user_id: "user-c", org_id: "org-9" });
  await flush();
  check(migrated.prefs.isEnabled("docs") === false,
    "the legacy global list migrates into the first signed-in scope");
  check(legacyStore.getItem("gb_launcher_disabled_apps") === null,
    "the legacy global key is removed after migration");
  check(
    legacyStore.getItem("gb_launcher_disabled_apps:org-9:user-c") === '["docs"]',
    "the migrated list lives under org + account"
  );

  // If a scoped list already exists, a stale global key is removed rather
  // than overwriting or leaking into the current identity.
  const mixedStore = makeStore({
    gb_launcher_disabled_apps: JSON.stringify(["docs"]),
    "gb_launcher_disabled_apps:org-1:user-a": JSON.stringify(["mail"]),
  });
  const mixed = makeWorld(mixedStore, { user_id: "user-a", org_id: "org-1" });
  await flush();
  check(mixed.prefs.isEnabled("mail") === false,
    "an existing scoped list wins over the legacy list");
  check(mixed.prefs.isEnabled("docs") === true,
    "the stale legacy list is not merged into an existing scope");
  check(mixedStore.getItem("gb_launcher_disabled_apps") === null,
    "the stale legacy key is removed so the next identity cannot inherit it");

  // The migration carries data only; the key itself never changes roles or
  // grants visibility. A malformed legacy value is ignored and cleared.
  const malformedStore = makeStore({ gb_launcher_disabled_apps: "{not json" });
  const malformed = makeWorld(malformedStore, { user_id: "user-d", org_id: "org-3" });
  await flush();
  check(malformed.prefs.disabled().length === 0,
    "a malformed legacy list yields no disabled apps");
  check(malformedStore.getItem("gb_launcher_disabled_apps") === null,
    "a malformed legacy key is still cleared");

  console.log(`issue_3420_offline: ${passed} checks passed`);
}

main().catch((error) => {
  console.error("FAIL " + error.message);
  process.exit(1);
});
