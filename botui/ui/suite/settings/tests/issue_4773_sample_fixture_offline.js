#!/usr/bin/env node
"use strict";

/* #4773 — Settings fixture is sample-identity scoped, deterministic and
   documented without claiming that shared startup invokes it. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../..");
function read(relative) { return fs.readFileSync(path.join(root, relative), "utf8"); }

const fixture = read("botserver/crates/botsettings/src/sample_fixture.rs");
const rbac = read("botserver/crates/botsettings/src/sample_fixture/rbac.rs");
const docs = read("botbook/src/07-user-interface/apps/settings.md");

for (const field of ["SAMPLE_ORG_ID", "SAMPLE_BRANCH_ID", "SAMPLE_BOT_ID", "SAMPLE_ADMIN_USER_ID", "SAMPLE_MEMBER_USER_ID"]) {
  assert.match(fixture, new RegExp(field), `${field} is pinned to the dedicated sample identity`);
}
assert.match(fixture, /scope is not the dedicated sample tenant/);
assert.match(fixture, /user_is_sample_member\(conn, scope\.admin_user_id\)/);
assert.match(fixture, /include_member_assignment\(member_exists, member_in_sample_org\)/);
assert.match(fixture, /conn\.transaction::<\(\), FixtureTxError, _>/);
assert.match(fixture, /sample settings fixture transaction failed/);
assert.match(fixture, /missing_or_out_of_scope_member_is_not_assigned/);
assert.match(fixture, /SAMPLE_AI_PROVIDER/);
assert.match(fixture, /'expired', NULL, 'sample', NULL, NULL/);
assert.match(fixture, /seed_app_permission/);
assert.match(fixture, /seed_memory/);
assert.match(rbac, /WHERE id = \$1/);
assert.match(rbac, /row\.name != name \|\| !row\.is_active/);
assert.match(rbac, /role ID collision/);
assert.match(rbac, /group ID collision/);
assert.match(rbac, /permission ID collision/);
assert.match(rbac, /ON CONFLICT \(id\) DO NOTHING/);
assert.doesNotMatch(rbac, /WHERE lower\(btrim\(name\)\)/, "fixture does not adopt unrelated global RBAC rows by name");
assert.match(docs, /the fixture never creates a user/i);
assert.match(docs, /roll back together on a collision or write failure/);
assert.match(docs, /does not create provider credentials/);
console.log("issue 4773 Settings sample fixture offline: PASS");
