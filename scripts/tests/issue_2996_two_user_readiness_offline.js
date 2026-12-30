#!/usr/bin/env node
"use strict";
/*
 * #2996 — offline readiness guard for the day-by-day, two-user UAT across
 * Chat, Drive, Goals, Email/Mail, Calendar and Meet.
 *
 * This test does not run a server, browser or cargo. It verifies the
 * machine-readable fixture manifest, the deterministic UUIDv5 fixture
 * vectors, the sample-data layer/isolation source contracts, the localized
 * catalogs, the BotBook/UAT readiness docs, the offline JS suites referenced
 * by the matrix, and the Alice/Bob workspace provisioner contract.
 *
 * Run: node scripts/tests/issue_2996_two_user_readiness_offline.js
 */
const assert = require("assert");
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));
const manifest = JSON.parse(
  read("scripts/tests/fixtures/issue_2996_two_user_uat.json")
);

const DNS_NAMESPACE = "6ba7b810-9dad-11d1-80b4-00c04fd430c8";
const OID_NAMESPACE = "6ba7b812-9dad-11d1-80b4-00c04fd430c8";

function uuidBytes(uuid) {
  return Buffer.from(uuid.replace(/-/g, ""), "hex");
}
function bytesUuid(bytes) {
  const hex = bytes.toString("hex");
  return [
    hex.slice(0, 8),
    hex.slice(8, 12),
    hex.slice(12, 16),
    hex.slice(16, 20),
    hex.slice(20, 32),
  ].join("-");
}
function uuidV5(namespace, name) {
  const digest = crypto
    .createHash("sha1")
    .update(uuidBytes(namespace))
    .update(Buffer.from(name, "utf8"))
    .digest();
  digest[6] = (digest[6] & 0x0f) | 0x50;
  digest[8] = (digest[8] & 0x3f) | 0x80;
  return bytesUuid(digest.subarray(0, 16));
}

/* ---- Manifest is honest offline readiness, never a live UAT claim ---- */
assert.strictEqual(manifest.issue, 2996, "manifest issue");
assert.strictEqual(manifest.branch, "integrate-mpp", "manifest branch");
assert.strictEqual(manifest.live_uat_claimed, false, "manifest must not claim live UAT");
assert.deepStrictEqual(
  manifest.apps.map((app) => app.app).sort(),
  ["calendar", "chat", "drive", "goals", "mail", "meet"],
  "manifest covers the six UAT apps"
);
assert.deepStrictEqual(
  manifest.apps.map((app) => app.day).sort((a, b) => a - b),
  [1, 2, 3, 4, 5, 6],
  "matrix assigns one day per app"
);

/* ---- Docs: readiness matrix + BotBook fixture contract ---- */
const uat = read(manifest.matrix.path);
assert(uat.includes(manifest.matrix.heading), "UAT matrix heading present");
assert(uat.includes(manifest.matrix.checklist_heading), "live UAT checklist heading present");
assert(uat.includes("is **not** live UAT evidence"), "matrix states it is not live evidence");
assert(uat.includes("Do not mark this matrix as a UAT PASS"), "matrix forbids false PASS");
assert(uat.includes("| 7 | Regression |"), "day-7 regression sweep scheduled");
for (const app of manifest.apps) {
  assert(uat.includes(`| **${app.label}** |`), `UAT matrix row for ${app.label}`);
  assert(uat.includes(`| ${app.day} | ${app.checklist_label} |`), `UAT checklist day ${app.day}`);
  for (const issue of app.known_open_issues) {
    assert(uat.includes(`#${issue}`), `known open issue #${issue} stays recorded`);
  }
}

const sampleDoc = read(manifest.matrix.botbook_path);
assert(sampleDoc.includes(manifest.matrix.botbook_heading), "BotBook #2996 section present");
assert(sampleDoc.includes("does not claim live UAT"), "BotBook disclaims live UAT");

/* ---- Deterministic UUIDv5 vectors match the Rust/Python formulas ---- */
const vectors = manifest.deterministic_vectors;
assert.strictEqual(vectors.marker, "gb-sample", "sample marker");
assert.strictEqual(vectors.namespace_oid, OID_NAMESPACE, "OID namespace");
assert.strictEqual(vectors.mail_namespace, "70002026-4752-0000-0000-000000000000");
const branch = vectors.branch_id;
const otherBranch = vectors.other_branch_id;
for (const [key, expected] of Object.entries(vectors.row_ids)) {
  const split = key.indexOf(":");
  const module = key.slice(0, split);
  const fixtureKey = key.slice(split + 1);
  const actual = uuidV5(OID_NAMESPACE, `${vectors.marker}:${branch}:${module}:${fixtureKey}`);
  assert.strictEqual(actual, expected, `branch row vector ${key}`);
}
for (const [key, expected] of Object.entries(vectors.other_branch_row_id)) {
  const split = key.indexOf(":");
  const module = key.slice(0, split);
  const fixtureKey = key.slice(split + 1);
  assert.strictEqual(
    uuidV5(OID_NAMESPACE, `${vectors.marker}:${otherBranch}:${module}:${fixtureKey}`),
    expected,
    `other-branch row vector ${key}`
  );
  assert.notStrictEqual(expected, vectors.row_ids[key], `${key} must not leak across branches`);
}
for (const [key, expected] of Object.entries(vectors.mail_ids)) {
  const split = key.indexOf(":");
  const owner = key.slice(0, split);
  const fixtureKey = key.slice(split + 1);
  const userId = vectors.mail_users[owner];
  assert(userId, `mail vector owner ${owner} has a synthetic user id`);
  assert.strictEqual(
    uuidV5(vectors.mail_namespace, `${userId}:${fixtureKey}`),
    expected,
    `mail fixture vector ${key}`
  );
}
for (const key of ["alice:message:welcome", "bob:message:welcome", "alice:message:invoice", "bob:message:invoice"]) {
  assert(vectors.mail_ids[key], `mail per-user vector ${key}`);
}
assert.notStrictEqual(
  vectors.mail_ids["alice:message:welcome"],
  vectors.mail_ids["bob:message:welcome"],
  "Alice and Bob mailboxes never share fixture row ids"
);

const workspace = manifest.workspace_provisioner;
const tenant = uuidV5(DNS_NAMESPACE, `uat:${workspace.fixture_subjects.join(",")}`);
assert.strictEqual(tenant, workspace.vectors.tenant_id, "workspace tenant vector");
assert.strictEqual(uuidV5(tenant, "organization"), workspace.vectors.organization_id, "workspace org vector");
assert.strictEqual(uuidV5(tenant, "branch"), workspace.vectors.branch_id, "workspace branch vector");

/* ---- Rust fixture formulas and committed regression tests ---- */
const branchMod = read("botserver/crates/botsampledata/src/branch/mod.rs");
assert(branchMod.includes('pub const MARKER: &str = "gb-sample";'), "Rust sample marker");
assert(branchMod.includes('format!("{MARKER}:{branch_id}:{module}:{key}")'), "Rust row_id formula");
assert(branchMod.includes("Uuid::new_v5("), "Rust row_id uses UUIDv5");
const emailFixture = read("botserver/crates/botsampledata/src/email_fixture.rs");
assert(emailFixture.includes("Uuid::new_v5("), "mail fixture uses UUIDv5");
assert(emailFixture.includes('format!("{user_id}:{key}")'), "mail fixture scopes key by user");
assert(emailFixture.includes("fn fixture_ids_are_isolated_per_sample_user"), "per-user mail fixture test");
const branchTests = read("botserver/crates/botsampledata/src/branch/tests.rs");
for (const name of [
  "two_user_uat_apps_have_explicit_layers_and_branch_scoped_ids",
  "two_user_uat_fixture_writers_are_branch_scoped_and_idempotent",
]) {
  assert(branchTests.includes(name), `Rust branch guard ${name}`);
}

/* ---- Workspace provisioner and local Alice/Bob launcher contract ---- */
const provisioner = read(workspace.path);
for (const token of [
  'uuid.uuid5(uuid.NAMESPACE_DNS, "zitadel:" + subject)',
  "Expected distinct UAT accounts",
  "Never join a pre-existing customer workspace",
  '"uat:" + ",".join',
  '"uat-" + key.hex[:16]',
  'uuid.uuid5(key, "organization")',
  'uuid.uuid5(key, "branch")',
  "INSERT INTO users (id, username, email, password_hash, is_active)",
  "split_part(email, '@', 1)",
  "ON CONFLICT (id) DO UPDATE SET email = EXCLUDED.email, is_active = true",
  "'member',true",
  "api_calls_per_day",
  "10000",
  "DELETE FROM user_organizations",
  "EXISTS (SELECT FROM user_organizations m JOIN fixtures f ON m.user_id=f.id WHERE m.org_id <> '{org}')",
  "RAISE EXCEPTION 'Local fixture identity or organization mismatch'",
]) {
  assert(provisioner.includes(token), `uat_workspace.py contract: ${token}`);
}
const usersInsert = provisioner.indexOf("INSERT INTO users (id, username, email, password_hash");
const membershipInsert = provisioner.indexOf("INSERT INTO user_organizations");
assert(usersInsert >= 0 && usersInsert < membershipInsert, "local users rows precede memberships");
assert(exists("scripts/local-uat.sh"), "local UAT launcher present");
assert(read("scripts/local-uat.sh").includes("--cdp"), "local UAT launcher exposes --cdp");
assert(exists("scripts/uat_browser_step.py"), "local UAT browser step helper present");

/* ---- Per-app layer, fixtures, locales, docs and offline suites ---- */
const layers = read("botserver/crates/botsampledata/src/branch/layers.rs");
const inventory = read("botserver/crates/botsampledata/src/branch/inventory.rs");
for (const app of manifest.apps) {
  const layerPattern = new RegExp(
    `layer!\\("${app.app}", ${app.layer}, "${app.module}",`
  );
  assert(layerPattern.test(layers), `${app.app} classified as ${app.layer}/${app.module || "none"}`);
  if (app.module) {
    assert(
      new RegExp(`name:\\s*"${app.module}"`).test(inventory),
      `${app.app} module ${app.module} exists in inventory`
    );
  }

  let fixtureText = "";
  for (const source of app.fixture_sources) {
    assert(exists(source), `${app.app} fixture source exists: ${source}`);
    fixtureText += "\n" + read(source);
  }
  for (const token of app.fixture_tokens) {
    assert(fixtureText.includes(token), `${app.app} fixture source token: ${token}`);
  }

  for (const testPath of app.offline_tests) {
    assert(exists(testPath), `${app.app} offline suite exists: ${testPath}`);
    assert(fs.statSync(path.join(ROOT, testPath)).size > 0, `${app.app} offline suite non-empty`);
    assert(
      uat.includes(path.basename(testPath)),
      `${app.app} offline suite is referenced by UAT.md: ${path.basename(testPath)}`
    );
  }

  for (const localeFile of app.locale_files) {
    for (const locale of manifest.locales) {
      const rel = `botlib/locales/${locale}/${localeFile}`;
      assert(exists(rel), `${app.app} locale missing ${rel}`);
    }
  }
  for (const extra of app.locale_extras) {
    for (const locale of extra.locales) {
      const rel = `botlib/locales/${locale}/${extra.file}`;
      assert(exists(rel), `${app.app} extra locale missing ${rel}`);
    }
  }

  for (const doc of app.botbook) {
    assert(exists(doc), `${app.app} BotBook doc exists: ${doc}`);
  }
  assert(app.live_cases.length > 0, `${app.app} lists live two-browser cases`);
  assert(
    app.live_cases.every((entry) => uat.includes(entry)),
    `${app.app} live cases are mirrored in UAT.md`
  );
}

/* ---- Layer-specific safety boundaries ---- */
assert(
  layers.includes('layer!("chat", ClientFixture, "", &[], "chat is user conversation")'),
  "chat seeds no conversation rows"
);
assert(
  layers.includes('layer!("mail", Blocked, "", &[], "sample data never sends or queues mail")'),
  "outbound mail stays blocked"
);
assert(
  layers.includes('layer!("drive", Common, "office", OFFICE_TABLES'),
  "Drive uses the common office pack"
);
const email = read("botserver/crates/botsampledata/src/email.rs");
assert(
  email.includes("JOIN user_organizations uo ON uo.user_id = u.id AND uo.org_id = $1"),
  "sample mailbox only attaches to sample-org users"
);
assert(email.includes(".bind::<SqlUuid, _>(SAMPLE_ORG_ID)"), "sample mailbox binds SAMPLE_ORG_ID");
const office = read("botserver/crates/botsampledata/src/branch/common/office.rs");
for (const token of [
  "'user', $6",
  "scope.branch_id",
  "sample-colleague@example.com",
  "drive_shares",
  "drive_starred",
]) {
  assert(office.includes(token), `Drive fixture boundary: ${token.trim()}`);
}
const calendar = read("botserver/crates/botsampledata/src/branch/seed.rs");
assert(calendar.includes("seed_calendar(conn, scope, run)"), "Calendar seed is wired");
assert(calendar.includes("seed_calendar_extra(conn, scope, run)"), "Calendar resource/attendee seed is wired");
const meet = read("botserver/crates/botsampledata/src/branch/common/platform.rs");
assert(meet.includes("'published', 1"), "Meet seed includes published minutes");
assert(meet.includes("'open', NOW()"), "Meet seed includes an open action");

console.log("issue 2996 two-user offline readiness: PASS");
console.log(
  `apps=${manifest.apps.length} offline_suites=${new Set(
    manifest.apps.flatMap((app) => app.offline_tests)
  ).size} locales=${manifest.locales.length} vectors=${
    Object.keys(vectors.row_ids).length + Object.keys(vectors.mail_ids).length + 1
  }`
);
