#!/usr/bin/env node
"use strict";
/* #4773 — Settings only exposes admin sections for exact admin role names. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../settings/settings-preferences.js"),
  "utf8"
);
const start = source.indexOf("    function currentUserIsAdmin() {");
const end = source.indexOf("\n\n    function applySettingsRbac()", start);
assert.ok(start >= 0 && end > start, "currentUserIsAdmin remains available");

let user = {};
const context = {
  localStorage: {
    getItem(key) {
      if (key === "gb-user") return JSON.stringify(user);
      if (key === "management_is_admin") return "false";
      return null;
    }
  },
  console: { error() {} }
};
vm.runInNewContext(source.slice(start, end) + "\nthis.check = currentUserIsAdmin;", context);

for (const role of ["admin", "administrator", "role-admin", "super_admin"]) {
  user = { roles: [role] };
  assert.equal(context.check(), true, `${role} is an admin role`);
}
for (const role of ["not-admin", "supervisor", "customer-admin-assistant"]) {
  user = { roles: [role] };
  assert.equal(context.check(), false, `${role} is not an admin role`);
}

console.log("issue 4773 Settings exact admin roles: PASS");
