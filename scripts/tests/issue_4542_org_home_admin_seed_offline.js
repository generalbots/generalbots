#!/usr/bin/env node
"use strict";
/*
 * #4542 — Organization Home admin seed fixture. Verifies the boot seed's
 * admin owner membership, role-aware landing settings and org-home page
 * properties so live UAT can edit Organization Home and use admin seeding.
 * Offline source check only.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const seed = read("botserver/crates/botsampledata/src/db/seed_calendar.rs");
for (const marker of [
  "fn product_owner_member_id(branch: Uuid) -> Uuid",
  "format!(\"{branch}:member:product:owner\")",
  'default_landing\\":\\"organization_home',
  'default_landing_admin\\":\\"organization_home',
  "UPDATE aiworkspaces SET settings",
  "COALESCE(settings, '{}'::jsonb) ? 'default_landing'",
  "COALESCE(settings, '{}'::jsonb) ? 'default_landing_admin'",
  "INSERT INTO aiworkspace_members",
  "(id, workspace_id, user_id, role, invited_by, joined_at)",
  "VALUES ($1, $2, $3, 'owner', $3, NOW())",
  "ON CONFLICT DO NOTHING",
  "\"org_home\": true",
  "\"welcome\": true",
  "\"show_on_desktop\": true",
  "NOT (properties ? 'org_home')",
  "Organization Home",
]) {
  assert.ok(seed.includes(marker), "Org Home admin seed misses " + marker);
}

const workspacesSeed = read("botserver/crates/botworkspaces/src/seed.rs");
assert.ok(workspacesSeed.includes("0x4790_0000_0000_4000_8000_0000_0000_0001"),
  "botsampledata matches the Workspace fixture UUID namespace");
assert.ok(workspacesSeed.includes("member:product:owner"),
  "owner membership key matches the Workspace fixture");
assert.ok(workspacesSeed.includes("pub(crate) fn welcome_properties()"));
assert.ok(workspacesSeed.includes("\"org_home\": true"));

const orgHome = read("botserver/crates/botworkspaces/src/org_home.rs");
for (const marker of [
  "workspace_current_context",
  "can_admin",
  "default_landing_admin",
  "effective_default_landing",
  "seed_organization_home",
  "WorkspaceRole::Owner | WorkspaceRole::Admin",
]) {
  assert.ok(orgHome.includes(marker), "Org Home handler contract misses " + marker);
}
const docs = read("botbook/src/07-user-interface/apps/workspace.md");
assert.ok(docs.includes("Organization Home admin fixture"));
assert.ok(docs.includes("issue_4542_org_home_admin_seed_offline.js"));
assert.ok(docs.includes("default_landing_admin"));
const uat = read("UAT.md");
assert.ok(uat.includes("issue_4542_org_home_admin_seed_offline.js"));

console.log("issue 4542 Organization Home admin seed fixture: PASS");
