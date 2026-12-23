#!/usr/bin/env node
"use strict";
/*
 * #4656 — People contact profile calendar events must accept both xrm_contacts
 * and legacy directory rows whose org_id holds the branch id, while keeping
 * the tenant/branch boundary strict.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const helper = read("botserver/crates/botxrm/src/calendar_service_helpers.rs");
assert.match(helper, /self\.branch_id != row_branch_id/);
assert.match(helper, /self\.org_id == row_org_id \|\| row_org_id == row_branch_id/);
assert.match(helper, /directory_rows_with_branch_as_org_stay_safe_for_same_branch/);
assert.match(helper, /assert!\(scope\.owns\(branch_id, branch_id\)\)/);
assert.match(helper, /assert!\(!scope\.owns\(other_branch, other_branch\)\)/);
assert.match(read("botserver/crates/botxrm/src/calendar_routes.rs"), /\/api\/contacts\/:contact_id\/events/);
assert.match(read("botui/ui/suite/people/modules/people-state/06b_relationship_history_view.js"), /calendar: "\/api\/contacts\/" \+ id \+ "\/events\?limit=100"/);
console.log("issue 4656 contact calendar events scope: PASS");
