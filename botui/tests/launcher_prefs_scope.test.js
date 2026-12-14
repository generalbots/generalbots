"use strict";

// #3420 — launcher disabled-app preferences must be scoped to the account and
// the organization. A shared browser profile (user A → user B, org A → org B)
// used to carry the same list across every identity.

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..", "..");
const SOURCE = path.join(ROOT, "botui/ui/suite/js/launcher-apps-prefs.js");
const code = fs.readFileSync(SOURCE, "utf8");

let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) passed++;
  else {
    failed++;
    console.error("FAIL " + label);
  }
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

function makePrefs(store, session) {
  const listeners = {};
  const sandbox = {
    console,
    fetch: () => Promise.reject(new Error("offline")),
    CustomEvent: function CustomEvent(type, opts) {
      this.type = type;
      this.detail = (opts && opts.detail) || {};
    },
    localStorage: {
      getItem: store.getItem,
      setItem: store.setItem,
      removeItem: store.removeItem,
    },
    addEventListener(type, fn) {
      (listeners[type] = listeners[type] || []).push(fn);
    },
    dispatchEvent() {},
    __GB_SESSION__: session,
    GBLauncherAppsPrefs: {},
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox);
  return sandbox.GBLauncherAppsPrefs;
}

const store = makeStore();
const userA = { user_id: "user-a", org_id: "org-1" };
const userB = { user_id: "user-b", org_id: "org-1" };
const userAOtherOrg = { user_id: "user-a", org_id: "org-2" };

const prefsA = makePrefs(store, userA);
prefsA.setEnabled("mail", false);
check(prefsA.isEnabled("mail") === false, "user A disables an app");
check(store.getItem("gb_launcher_disabled_apps:org-1:user-a") !== null,
  "the preference is stored under org + account");

const prefsB = makePrefs(store, userB);
check(prefsB.isEnabled("mail") === true,
  "user B on the same device does not inherit user A's choice");

check(prefsB.disabled().length === 0, "user B starts with an empty list");

const prefsAOrg2 = makePrefs(store, userAOtherOrg);
check(prefsAOrg2.isEnabled("mail") === true,
  "the same account in another organization starts clean");
prefsAOrg2.setEnabled("mail", false);
check(store.getItem("gb_launcher_disabled_apps:org-2:user-a") !== null,
  "the second organization gets its own scoped key");

// Legacy migration: the old global key lands in the first signed-in scope and
// is removed, so it cannot leak to the next account.
const legacyStore = makeStore({
  gb_launcher_disabled_apps: JSON.stringify(["docs"]),
});
const migrated = makePrefs(legacyStore, { user_id: "user-c", org_id: "org-9" });
check(migrated.isEnabled("docs") === false, "legacy preferences migrate");
check(legacyStore.getItem("gb_launcher_disabled_apps") === null,
  "the legacy global key is removed after migration");
check(legacyStore.getItem("gb_launcher_disabled_apps:org-9:user-c") !== null,
  "the migrated list lives in the account scope");

if (failed) {
  console.error(`launcher_prefs_scope: ${failed} failed, ${passed} passed`);
  process.exit(1);
}
console.log(`launcher_prefs_scope: ${passed} checks passed`);
