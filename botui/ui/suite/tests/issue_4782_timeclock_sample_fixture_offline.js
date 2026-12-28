"use strict";

// #4782 — the common sample-data boot path must use the app-owned fixture,
// not a second set of hand-written Time Clock rows.
const assert = require("node:assert/strict");
const fs = require("node:fs");

const read = (path) => fs.readFileSync(path, "utf8");
const cargo = read("botserver/crates/botsampledata/Cargo.toml");
const dispatch = read("botserver/crates/botsampledata/src/seed_all_apps/count.rs");
const seed = read("botserver/crates/botsampledata/src/seed_all_apps/seed_timeclock.rs");
const fixture = read("botserver/crates/bottimeclock/src/fixture/mod.rs");
const book = read("botbook/src/07-user-interface/apps/timeclock.md");

assert.match(cargo, /^bottimeclock = \{ workspace = true \}$/m, "sampledata depends on the Time Clock fixture owner");
assert.match(dispatch, /\("timeclock", seed_timeclock\)/, "sampledata dispatches Time Clock seeding");
assert.match(seed, /FixtureScope::new\(s\.branch_id, s\.bot_id, s\.user_id\)/, "fixture receives the sample tenant scope");
assert.match(seed, /seed_timeclock_fixture\(conn, &scope\)/, "sampledata calls the canonical fixture");
assert.match(fixture, /Uuid::new_v5\(/, "fixture ids are deterministic UUIDv5 values");
assert.match(fixture, /FIXTURE_MODULE: &str = "timeclock"/, "fixture has a stable module marker");
assert.match(book, /idempotent Time Clock fixture/, "BotBook documents the sample fixture contract");
assert.match(book, /Lightpanda/, "BotBook records the browser UAT requirement");

console.log("issue 4782 Timeclock sample fixture wiring: PASS");
