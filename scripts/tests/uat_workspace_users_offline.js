#!/usr/bin/env node
"use strict";

// The local UAT provisioner must materialize Directory identities in the
// relational users table before it creates user_organizations memberships.
// This is intentionally source-only: it needs no server, database, browser or
// Chromium and remains safe to run from a cold checkout.

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../..");
const source = fs.readFileSync(path.join(root, "scripts/uat_workspace.py"), "utf8");
const usersInsert = source.indexOf("INSERT INTO users (");
const membershipInsert = source.indexOf("INSERT INTO user_organizations");
assert(usersInsert >= 0, "UAT provisioner creates local users rows");
assert(membershipInsert > usersInsert, "local users rows precede memberships");
const users = source.slice(usersInsert, membershipInsert);
assert(users.includes("SELECT id, split_part(email, '@', 1), email, 'directory-session-only', true"));
assert.match(users, /FROM fixtures\s+ON CONFLICT \(id\) DO UPDATE SET email = EXCLUDED.email, is_active = true;/);
assert.doesNotMatch(users, /is_admin|password_hash\s*=/);
assert.match(users, /DELETE FROM user_organizations[\s\S]*?org_id <> '\{org\}'\s+RETURNING 'renew';/);
const memberships = source.slice(membershipInsert);
assert(memberships.includes("SELECT id,'{org}','member',true FROM fixtures"));
assert(memberships.includes("ON CONFLICT (user_id,org_id) DO UPDATE"));
assert(memberships.includes("user_organizations.role IS DISTINCT FROM EXCLUDED.role"));
assert(memberships.includes("user_organizations.is_default IS DISTINCT FROM EXCLUDED.is_default"));
assert(memberships.includes("RETURNING 'renew';"));
assert(memberships.includes('if "renew" in created.stdout.splitlines():'));
assert(memberships.includes('(run / "renew").touch()'));
assert(source.includes("RAISE EXCEPTION 'Local fixture identity or organization mismatch'"));
console.log("PASS: Directory identities precede scoped memberships and changes request new sessions");
