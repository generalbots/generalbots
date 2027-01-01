#!/usr/bin/env node
"use strict";
/*
 * #3060 — offline readiness guard for the two-user Office collaboration UAT
 * (UAT.md Part II: 41 acceptance scenarios + 9 out-of-scope audit items).
 *
 * This test does not run a server, browser or cargo and never claims live UAT.
 * It verifies the machine-readable manifest, deterministic UUIDv5 fixture
 * vectors, the sampledata collaboration fixture source/tests and module
 * wiring, planned module row counts, UAT.md/Part II counts and fixtures, the
 * BotBook fixture contract, and the existence of cited offline suites and
 * implementation files.
 *
 * Run: node scripts/tests/issue_3060_office_collab_readiness_offline.js
 */
const assert = require("assert");
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));
const nonEmpty = (rel) => exists(rel) && fs.statSync(path.join(ROOT, rel)).size > 0;

const manifest = JSON.parse(
  read("scripts/tests/fixtures/issue_3060_office_collab_uat.json")
);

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
assert.strictEqual(manifest.issue, 3060, "manifest issue");
assert.strictEqual(manifest.branch, "integrate-mpp", "manifest branch");
assert.strictEqual(manifest.live_uat_claimed, false, "manifest must not claim live UAT");
assert.strictEqual(manifest.counts.epic_child_cases, 50, "50 epic child cases");
assert.strictEqual(manifest.counts.part2_acceptance_scenarios, 41, "41 Part II scenarios");
assert.strictEqual(manifest.counts.part2_out_of_scope_items, 9, "9 out-of-scope items");
assert.strictEqual(manifest.counts.part2_documented_items, 50, "50 documented items");
assert.strictEqual(
  manifest.counts.part2_acceptance_scenarios + manifest.counts.part2_out_of_scope_items,
  manifest.counts.part2_documented_items,
  "41 + 9 = 50 documented checklist items"
);
const epicIssues = Object.values(manifest.epic_child_cases).flat();
assert.strictEqual(epicIssues.length, 50, "manifest maps 50 child issues");
assert.strictEqual(new Set(epicIssues).size, 50, "child issue numbers are unique");
for (let issue = 3010; issue <= 3059; issue += 1) {
  assert(epicIssues.includes(issue), `epic child case #${issue} tracked`);
}

/* ---- UAT.md Part II headings, counts and fixtures ---- */
const uat = read(manifest.matrix.uat_path);
const uatFlat = uat.replace(/\s+/g, " ");
assert(uat.includes(manifest.matrix.part_heading), "UAT Part II heading present");
assert(uat.includes(manifest.matrix.out_of_scope_heading), "UAT II.9 heading present");
assert(uat.includes(manifest.matrix.heading), "UAT #3060 cross-walk heading present");
assert(uat.includes(manifest.matrix.epic_heading), "UAT #3060 epic matrix heading present");
assert(uat.includes("does not claim live UAT"), "readiness section disclaims live UAT");
assert(uat.includes("marks no scenario PASS"), "readiness section forbids PASS claims");
assert(uat.includes(manifest.matrix.offline_command), "UAT cites the offline guard command");
assert(nonEmpty(manifest.matrix.epic_offline_test), "epic offline test exists");
assert(
  uat.includes(manifest.matrix.epic_offline_test),
  "UAT cites the epic offline test"
);

const epicStart = uat.indexOf(manifest.matrix.epic_heading);
const afterEpic = uat.slice(epicStart + manifest.matrix.epic_heading.length);
const epicNext = afterEpic.search(/\n## /);
const epicMatrix = epicNext >= 0 ? afterEpic.slice(0, epicNext) : afterEpic;
assert(/not live UAT evidence/i.test(epicMatrix), "epic matrix labels itself offline-only");
for (const issue of epicIssues) {
  assert(epicMatrix.includes(`#${issue}`), `epic matrix names child issue #${issue}`);
}
for (const fixture of manifest.fixture_provider.fixture_ids) {
  assert(epicMatrix.includes(fixture), `epic matrix names fixture ${fixture}`);
}

const partStart = uat.indexOf(manifest.matrix.part_heading);
const partEnd = uat.indexOf(manifest.matrix.heading);
assert(partStart >= 0 && partEnd > partStart, "Part II ends at the #3060 section");
const part2 = uat.slice(partStart, partEnd);

const scenarioMatches = [...part2.matchAll(/^### (COL-[A-Z0-9]+-\d+) · /gm)].map(
  (match) => match[1]
);
assert.strictEqual(scenarioMatches.length, 41, "UAT Part II has 41 COL scenario headings");
assert.strictEqual(new Set(scenarioMatches).size, 41, "every COL scenario id is unique");

const oosStart = part2.indexOf(manifest.matrix.out_of_scope_heading);
assert(oosStart > 0, "out-of-scope section located inside Part II");
const oosBlock = part2.slice(oosStart);
const oosRows = oosBlock
  .split("\n")
  .filter((line) => line.startsWith("|") && !line.startsWith("|---") && !line.startsWith("| Audit item"));
assert.strictEqual(oosRows.length, 9, "UAT II.9 has 9 out-of-scope rows");
assert.strictEqual(scenarioMatches.length + oosRows.length, 50, "Part II documents 50 items");

const expectedScenarioIds = manifest.verticals.flatMap((vertical) => vertical.scenario_ids);
assert.strictEqual(expectedScenarioIds.length, 41, "manifest lists all 41 scenarios");
assert.strictEqual(new Set(expectedScenarioIds).size, 41, "manifest scenario ids are unique");
assert.deepStrictEqual(
  [...expectedScenarioIds].sort(),
  [...scenarioMatches].sort(),
  "manifest scenario ids exactly match UAT Part II"
);
for (const id of expectedScenarioIds) {
  assert(part2.includes(`### ${id} ·`), `UAT scenario heading for ${id}`);
}

const labMatch = part2.match(/Synthetic fixtures only, named ([^.]*)\./);
assert(labMatch, "Part II lab setup names synthetic fixtures");
const labFixtures = [...labMatch[1].matchAll(/`(GB-COLLAB-[A-Z0-9-]+)`/g)].map(
  (match) => match[1]
);
assert.strictEqual(labFixtures.length, 6, "lab setup names six shared fixture prefixes");
for (const fixture of labFixtures) {
  assert(
    manifest.fixture_provider.fixture_ids.includes(fixture),
    `lab fixture ${fixture} is provided by common/collab.rs`
  );
}
for (const fixture of manifest.fixture_provider.fixture_ids) {
  assert(uat.includes(fixture), `UAT mentions fixture ${fixture}`);
}

/* ---- BotBook fixture contract ---- */
if (exists(manifest.matrix.botbook_path)) {
  const sampleDoc = read(manifest.matrix.botbook_path);
  assert(sampleDoc.includes(manifest.matrix.botbook_heading), "BotBook #3060 heading present");
  assert(sampleDoc.includes("does not claim live two-user UAT"), "BotBook disclaims live UAT");
  for (const fixture of manifest.fixture_provider.fixture_ids) {
    assert(sampleDoc.includes(fixture), `BotBook mentions ${fixture}`);
  }
}

/* ---- Deterministic UUIDv5 fixture vectors ---- */
const provider = manifest.fixture_provider;
assert.strictEqual(provider.marker, "gb-sample", "sample marker");
assert.strictEqual(provider.namespace_oid, "6ba7b812-9dad-11d1-80b4-00c04fd430c8");
const vectorValues = new Set();
for (const [key, expected] of Object.entries(provider.deterministic_vectors)) {
  const split = key.indexOf(":");
  const module = key.slice(0, split);
  const fixtureKey = key.slice(split + 1);
  const actual = uuidV5(
    provider.namespace_oid,
    `${provider.marker}:${provider.branch_id}:${module}:${fixtureKey}`
  );
  assert.strictEqual(actual, expected, `branch fixture vector ${key}`);
  assert(!vectorValues.has(actual), `vector ${key} must not collide`);
  vectorValues.add(actual);
  assert.notStrictEqual(
    uuidV5(provider.namespace_oid, `${provider.marker}:${provider.other_branch_id}:${module}:${fixtureKey}`),
    expected,
    `vector ${key} must not leak across branches`
  );
}
for (const [key, expected] of Object.entries(provider.other_branch_vectors)) {
  const split = key.indexOf(":");
  const module = key.slice(0, split);
  const fixtureKey = key.slice(split + 1);
  assert.strictEqual(
    uuidV5(provider.namespace_oid, `${provider.marker}:${provider.other_branch_id}:${module}:${fixtureKey}`),
    expected,
    `other-branch fixture vector ${key}`
  );
}

/* ---- sampledata collaboration fixture provider + wiring ---- */
assert(nonEmpty(provider.source), "collab fixture source exists");
assert(nonEmpty(provider.tests), "collab fixture tests exist");
const collab = read(provider.source);
assert(collab.includes("use super::*;"), "collab module reuses common helpers");
for (const fixture of provider.fixture_ids) {
  assert(collab.includes(`"${fixture}"`), `collab source defines ${fixture}`);
}
for (const marker of [
  "pub(crate) fn collaborator_email",
  "format!(\"collab-{}@example.com\", branch.simple())",
  "pub(super) fn seed_office_fixtures",
  "pub(super) fn seed_calendar_fixture",
  "pub(super) fn seed_note_fixture",
  "pub(super) fn seed_goal_fixture",
  "pub(super) fn seed_meet_fixture",
  "ON CONFLICT (id) DO NOTHING",
  "row_id(branch",
  "scope.branch_id",
  "record(",
  "calendar_events",
  "calendar_event_attendees",
  "calendar_event_reminders",
  "calendar_shares",
  "app_notes",
  "okr_objectives",
  "meeting_rooms",
  "meet_minutes",
  "minutes_actions",
]) {
  assert(collab.includes(marker), `collab source contract: ${marker}`);
}
for (const forbidden of [
  "unwrap(",
  "expect(",
  "panic!(",
  "todo!(",
  "unimplemented!(",
  "reqwest",
  "smtp",
  "std::process",
  "Command::new",
]) {
  assert(!collab.includes(forbidden), `collab source must not contain ${forbidden}`);
}

const commonMod = read(provider.module_wiring);
assert(commonMod.includes("pub(super) mod collab;"), "common/mod.rs registers collab module");
const branchMod = read(provider.test_wiring);
assert(
  /#\[cfg\(test\)\]\s*\nmod collab_fixture_tests;/.test(branchMod),
  "branch/mod.rs compiles collab_fixture_tests under cfg(test)"
);
assert(
  branchMod.includes('pub fn row_id(branch_id: Uuid, module: &str, key: &str) -> Uuid') &&
    branchMod.includes('format!("{MARKER}:{branch_id}:{module}:{key}")'),
  "branch/mod.rs row_id matches the manifest UUIDv5 formula"
);
assert(
  branchMod.includes('pub fn branch_suffix(branch_id: Uuid) -> String') &&
    branchMod.includes("branch_id.simple().to_string()[..8]"),
  "branch/mod.rs retains the short branch suffix for fixture names"
);

for (const caller of [
  ["botserver/crates/botsampledata/src/branch/common/office.rs", "collab::seed_office_fixtures"],
  ["botserver/crates/botsampledata/src/branch/common/extras.rs", "collab::seed_calendar_fixture"],
  ["botserver/crates/botsampledata/src/branch/common/work.rs", "collab::TASKS_FIXTURE"],
  ["botserver/crates/botsampledata/src/branch/common/workplace.rs", "collab::seed_note_fixture"],
  ["botserver/crates/botsampledata/src/branch/common/workplace.rs", "collab::seed_goal_fixture"],
  ["botserver/crates/botsampledata/src/branch/common/platform.rs", "collab::seed_meet_fixture"],
]) {
  assert(nonEmpty(caller[0]), `caller module exists: ${caller[0]}`);
  assert(read(caller[0]).includes(caller[1]), `${caller[0]} calls ${caller[1]}`);
}

const fixtureTests = read(provider.tests);
for (const name of provider.rust_test_names) {
  assert(fixtureTests.includes(`fn ${name}(`), `Rust collab fixture test ${name}`);
}
assert(fixtureTests.includes('include_str!("common/collab.rs")'), "Rust test inspects collab source");
assert(fixtureTests.includes("ON CONFLICT (id) DO NOTHING"), "Rust test checks idempotency");
assert(fixtureTests.includes("MODULES"), "Rust test checks inventory planned rows");

/* ---- Planned module row counts and calendar table ownership ---- */
const inventory = read("botserver/crates/botsampledata/src/branch/inventory.rs");
const layers = read("botserver/crates/botsampledata/src/branch/layers.rs");
const moduleBlocks = inventory.split("ModuleSpec {").slice(1);
for (const [name, spec] of Object.entries(provider.seed_modules)) {
  const block = moduleBlocks.find((entry) => new RegExp(`name:\\s*"${name}"`).test(entry));
  assert(block, `inventory module ${name} exists`);
  const match = block.match(/planned_rows:\s*(\d+)/);
  assert(match, `inventory module ${name} declares planned_rows`);
  assert.strictEqual(
    Number(match[1]),
    spec.planned_rows,
    `inventory planned_rows for ${name}`
  );
  for (const table of spec.tables) {
    assert(block.includes(`"${table}"`), `inventory ${name} owns table ${table}`);
  }
}
for (const table of ["calendar_event_reminders", "calendar_shares"]) {
  assert(layers.includes(`"${table}"`), `layers CALENDAR_TABLES includes ${table}`);
}

/* ---- Vertical evidence paths exist and are non-empty ---- */
assert.strictEqual(manifest.verticals.length, 8, "manifest covers C1..C8");
const allFixtureIds = new Set(manifest.fixture_provider.fixture_ids);
const allScenarioIds = new Set();
for (const vertical of manifest.verticals) {
  assert(vertical.id && vertical.app, "vertical id/app present");
  assert(vertical.scenario_ids.length > 0, `${vertical.id} has scenarios`);
  for (const id of vertical.scenario_ids) {
    assert(!allScenarioIds.has(id), `scenario ${id} appears once`);
    allScenarioIds.add(id);
  }
  assert.strictEqual(vertical.live_uat_status, "pending", `${vertical.id} live status pending`);
  for (const fixture of vertical.fixture_ids) {
    assert(allFixtureIds.has(fixture), `${vertical.id} fixture ${fixture} declared`);
  }
  for (const file of vertical.implementation) {
    assert(nonEmpty(file), `${vertical.id} implementation file exists: ${file}`);
  }
  for (const file of vertical.offline_tests) {
    assert(nonEmpty(file), `${vertical.id} offline suite exists: ${file}`);
  }
  assert(Array.isArray(vertical.rust_guards), `${vertical.id} rust_guards array`);
  assert(Array.isArray(vertical.offline_gaps), `${vertical.id} offline_gaps array`);
}
assert.strictEqual(allScenarioIds.size, 41, "all 41 scenarios mapped to verticals");
assert.strictEqual(allFixtureIds.size, 12, "twelve deterministic collaboration fixtures");

assert(
  manifest.live_uat_requirements.some((entry) => entry.includes("Alice = User1, Bob = User2")) &&
    manifest.live_uat_requirements.some((entry) => entry.includes("PASS/FAIL")) &&
    manifest.live_uat_requirements.some((entry) => entry.includes("Screenshots")),
  "live UAT requirements name both identities, per-criterion table and screenshots"
);
assert(uatFlat.includes("Alice = User1, Bob = User2"), "UAT names both synthetic identities");
assert(uatFlat.includes("criterion | observed | PASS/FAIL"), "UAT requires per-criterion PASS/FAIL table");
assert(
  part2.replace(/\s+/g, " ").includes("Screenshot each client"),
  "UAT requires per-client screenshots"
);

console.log(
  JSON.stringify({
    issue: 3060,
    status: "offline-ready",
    live_uat_claimed: false,
    epic_child_cases: epicIssues.length,
    part2_scenarios: scenarioMatches.length,
    out_of_scope: oosRows.length,
    documented_items: scenarioMatches.length + oosRows.length,
    fixtures: allFixtureIds.size,
    verticals: manifest.verticals.length,
    offline_suites: manifest.verticals.reduce((sum, v) => sum + v.offline_tests.length, 0),
  })
);
