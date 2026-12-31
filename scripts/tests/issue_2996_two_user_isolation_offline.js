#!/usr/bin/env node
"use strict";
/*
 * #2996 — offline day-7 regression and identity-isolation contract checks.
 *
 * Source/fixture metadata only: no server, browser or cargo runs and it never
 * claims live UAT. Live regression PASS and cross-user isolation evidence
 * remain required from two real browser sessions.
 *
 * Run: node scripts/tests/issue_2996_two_user_isolation_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const manifest = JSON.parse(
  read("scripts/tests/fixtures/issue_2996_two_user_uat.json")
);
const uat = read(manifest.matrix.path);
const uatFlat = uat.replace(/\s+/g, " ");
let checks = 0;
let currentSection = "";

function section(name, fn) {
  currentSection = name;
  fn();
}
function ok(condition, message) {
  assert(condition, `${currentSection}: ${message}`);
  checks += 1;
}
function tokens(text, wanted, prefix) {
  for (const token of wanted) {
    ok(text.includes(token), `${prefix}: ${token}`);
  }
}

section("day 7 regression criteria", () => {
  const day7 = manifest.day7_regression;
  ok(uat.includes(manifest.matrix.day7_heading), "UAT day-7 heading present");
  ok(
    uatFlat.includes(day7.defect_record_format),
    "UAT defect record format matches manifest"
  );
  for (const criterion of day7.criteria) {
    ok(
      uatFlat.includes(criterion.replace(/\s+/g, " ")),
      `UAT mirrors day-7 criterion: ${criterion}`
    );
  }
  for (const issue of ["#3031", "#3033", "#3037"]) {
    ok(uat.includes(issue), `UAT records live re-test of closed ${issue}`);
  }
  ok(
    uatFlat.includes("re-verify live Docs collaboration defects from the 2026-12-24 slice"),
    "UAT keeps live Docs collaboration defects tracked"
  );
  ok(
    day7.required_evidence.includes("per-criterion PASS/FAIL table"),
    "day-7 requires per-criterion table"
  );
  const day = manifest.day_checklists.find((entry) => entry.day === 7);
  ok(day.app === "regression", "day-7 maps to regression");
  for (const criterion of day.cases) {
    ok(day7.criteria.includes(criterion), `day-7 checklist criterion tracked: ${criterion}`);
  }
});

section("identity isolation contracts", () => {
  const isolation = manifest.identity_isolation;
  ok(
    isolation.required_checks.some((item) => item.includes("isolated browser profiles")),
    "isolated profiles required"
  );
  ok(
    isolation.required_checks.some((item) => item.includes("distinct /api/auth identities")),
    "distinct auth identities required"
  );
  ok(
    isolation.statement.includes("offline checks verify fixture/source isolation contracts only"),
    "isolation statement disclaims live evidence"
  );
  ok(uat.includes(manifest.matrix.isolation_heading), "UAT isolation heading present");
  const localUat = read("scripts/local-uat.sh");
  tokens(localUat, [
    "for name in alice bob; do",
    'profile="$run/$name"',
    "--storage-dir=\"$profile\"",
    "python3 -B scripts/uat_workspace.py \"$run\"",
    'cmp -s "$run/alice/identity" "$run/bob/identity"',
    "The two sessions resolved to the same General Bots user",
  ], "local-uat isolation");
  const browserStep = read("scripts/uat_browser_step.py");
  tokens(browserStep, [
    "if args.profile.name not in (\"alice\", \"bob\"):",
    "def save_cookies",
    "def restore_cookies",
    "expected = fixture(profile.name)[\"email\"]",
    "expected_org = (profile.parent / \"organization\").read_text()",
    "account or organization mismatch",
  ], "browser profile isolation");
  const workspace = read("scripts/uat_workspace.py");
  tokens(workspace, [
    "if len(set(members)) != 2:",
    "Expected distinct UAT accounts",
    "Never join a pre-existing customer workspace",
    "DELETE FROM user_organizations",
    "Local fixture identity or organization mismatch",
  ], "workspace isolation");
  const email = read("botserver/crates/botsampledata/src/email.rs");
  tokens(email, [
    "JOIN user_organizations uo ON uo.user_id = u.id AND uo.org_id = $1",
    ".bind::<SqlUuid, _>(SAMPLE_ORG_ID)",
  ], "mail sample-org isolation");
  const emailFixture = read("botserver/crates/botsampledata/src/email_fixture.rs");
  tokens(emailFixture, [
    "FIXTURE_NAMESPACE",
    'format!("{user_id}:{key}")',
    "fn fixture_ids_are_isolated_per_sample_user",
  ], "mail per-user fixture isolation");
  const driveScope = read("botserver/crates/botdrive/src/drive_handlers/read_scope_tests.rs");
  tokens(driveScope, [
    "fn stranger_without_a_grant_is_refused()",
    "fn grant_for_another_path_does_not_cover_the_requested_one()",
    "fn grant_for_another_bucket_does_not_cover_the_requested_one()",
    "fn two_identities_in_one_request_are_ambiguous()",
  ], "drive identity isolation");
  const goalsVisibility = read("botserver/crates/botanalytics/src/goals/mod.rs");
  tokens(goalsVisibility, [
    "fn goal_visible_to",
    'visibility.eq_ignore_ascii_case("private")',
    "viewer_ids.contains(&owner_id)",
  ], "goals identity visibility");
  const chatSocket = read("botui/ui/suite/chat/chat-websocket_b.js");
  ok(chatSocket.includes('ws.close(4008, "Session mismatch")'), "chat identity mismatch close");
});


console.log(`day 2996 two-user isolation/regression offline: PASS`);
console.log(`sections=2 checks=${checks} live_uat_claimed=${manifest.live_uat_claimed}`);
