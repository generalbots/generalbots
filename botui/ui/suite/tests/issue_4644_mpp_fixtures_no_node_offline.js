#!/usr/bin/env node
"use strict";

/*
 * #4644 — MPP fixtures are reviewed checked-in OLE artifacts with manifest
 * SHA-256 verification; no Node.js/npm cfb generator remains under botproject.
 * Run: node botui/ui/suite/tests/issue_4644_mpp_fixtures_no_node_offline.js
 */

const assert = require("assert");
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const dir = path.join(ROOT, "botserver/crates/botproject/tests/fixtures/mpp");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const files = fs.readdirSync(dir).sort();

for (const file of files) {
  assert.ok(!/\.(js|ts|cjs|mjs|cmd)$/i.test(file), `no Node/JS generator remains: ${file}`);
}
assert.ok(!files.includes("build_fixtures.js"));

const manifest = JSON.parse(fs.readFileSync(path.join(dir, "manifest.json"), "utf8"));
assert.match(manifest.generation_policy || "", /immutable checked-in/i);
assert.match(manifest.generation_policy || "", /no Node\.js\/npm fixture generator/i);
for (const [name, entry] of Object.entries(manifest.fixtures || {})) {
  const full = path.join(dir, name);
  assert.ok(fs.existsSync(full), `${name} exists`);
  const actual = crypto.createHash("sha256").update(fs.readFileSync(full)).digest("hex");
  assert.strictEqual(actual, entry.sha256, `${name} sha256 matches manifest`);
}

const notices = read("botserver/crates/botproject/THIRD-PARTY-NOTICES.md");
assert.ok(notices.includes("no Node.js/npm fixture generator"));
assert.ok(!notices.includes("build_fixtures.js"));
const helper = read("scripts/botcheck/tests/regressions/apps-ui/batch_21/mpp_fixtures.rs");
assert.ok(!helper.includes("build_fixtures.js"));
assert.ok(helper.includes("immutable"));
assert.ok(!read("scripts/botcheck/runtime-baseline.json").includes("mpp/build_fixtures.js"));

console.log("issue 4644 MPP fixtures Node-free checked-in policy: PASS");
