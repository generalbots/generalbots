"use strict";

/* #4742 — /api/auth/me can preserve role capitalization from its session. */

const fs = require("fs");
const path = require("path");
const assert = require("assert");

const registryPath = path.join(__dirname, "..", "ui", "suite", "js", "window-manager", "01_registry.js");
const source = fs.readFileSync(registryPath, "utf8");

function loadWindowManager(session, profile) {
  const window = {
    __GB_SESSION__: session,
    location: { search: "" },
    GBSession: { isAuthenticated: () => !!(session && session.is_authenticated) },
    GBUserProfile: profile,
    addEventListener() {},
    dispatchEvent() {},
  };
  const document = { addEventListener() {}, hidden: true };
  new Function("window", "document", source)(window, document);
  return window.__GBWindowManager;
}

assert.strictEqual(
  loadWindowManager({ is_authenticated: true, role: "Admin" }).canSeeAdminApps(),
  true,
  "authenticated admin role capitalization from /api/auth/me must show admin apps"
);
assert.strictEqual(
  loadWindowManager({ is_authenticated: true, roles: [" User "] }).canSeeAdminApps(),
  false,
  "ordinary authenticated roles must not show admin apps"
);
assert.strictEqual(
  loadWindowManager({ is_authenticated: false }).canSeeAdminApps(),
  false,
  "absent or unauthenticated roles must not show admin apps"
);

console.log("#4742 admin launcher role case: PASS");
