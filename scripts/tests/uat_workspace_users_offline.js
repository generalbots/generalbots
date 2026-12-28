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
const usersInsert = source.indexOf(
  "INSERT INTO users (id, username, email, password_hash, is_active, is_admin, created_at, updated_at)"
);
const membershipInsert = source.indexOf("INSERT INTO user_organizations");

assert(usersInsert >= 0, "UAT provisioner creates local users rows");
assert(membershipInsert > usersInsert, "local users rows precede memberships");
assert(source.includes("SELECT id, split_part(email, '@', 1), email, '', true, false"));
assert(source.includes("FROM fixtures ON CONFLICT (id) DO NOTHING"));
assert(source.includes("passwordless Directory authentication remains the source of login truth"));

console.log("PASS: Directory identities are provisioned before UAT memberships");
