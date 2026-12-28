#!/usr/bin/env node
"use strict";
/* #4744 — the create form must not render an unbounded/global owner list. */
const assert = require("node:assert/strict");
const fs = require("node:fs");

const source = fs.readFileSync(
  "botserver/crates/botanalytics/src/goals_ui_form.rs",
  "utf8",
);

assert.match(source, /const MAX_OWNER_OPTIONS: i64 = 100;/,
  "owner rendering has an explicit upper bound");
assert.match(source, /JOIN user_organizations uo ON uo\.user_id = u\.id/,
  "owner candidates are organization-scoped");
assert.match(source, /JOIN bots b ON b\.org_id = uo\.org_id/,
  "owner candidates follow the active bot organization");
assert.match(source, /LIMIT \{MAX_OWNER_OPTIONS\}/,
  "the SQL applies the owner bound before rendering HTML");
assert.doesNotMatch(source, /users::table\s*\.select\(\(users::id, users::username\)\)/,
  "the form no longer loads every user into the modal");

console.log("issue 4744 Goals owner scope/bound checks passed");
